# RFC-0862 (Networking): Stoolap Data Sync Protocol

## Status

Accepted (2026-06-20) — **Updated v1.20.3 (2026-12-20): the status banner's bold markup is balanced.** **Updated v1.20.2 (2026-12-20): the trait convention no longer cites the removed `DeterministicProofSystem` trait, and the count of existing traits is corrected to four.** **Updated v1.20.1 (2026-12-06): the transport key's scope is stated against the implementation, and this RFC's two "per-peer" statements are contradicted by its own formula.** Updated v1.20.0 (2026-12-04): the trait states the node's own writer, and only the writer may advertise a watermark.** Updated v1.19.1 (2026-12-04): the trait's method count is corrected to 13 required of 20, and the block carries the refusing defaults.** Updated v1.19.0 (2026-12-04): the trait gains a contiguity read.** Updated v1.18.0 (2026-12-04): the apply carries the peer that sent the entry.** Updated v1.17.0 (2026-12-04): the error surface gains the unverifiable entry.** Updated v1.16.0 (2026-12-03): the error surface gains the inapplicable entry, and the trait's opening is recorded.** Updated v1.15.0 (2026-12-01): the node holds its own writer, and says so.** Updated v1.14.0 (2026-12-01): the request names the writer, and the peer states the writers it holds.** Updated v1.13.0 (2026-12-01): the reader's statement names the writer's cut, and says whether it holds the writer's state.** Updated v1.12.0 (2026-12-01): the writer's epoch travels with the entries, and the session binds the peer to the writer it serves.** Updated v1.11.0 (2026-12-01): the error surface gains the equivocation, and the equivocation has a wire code of its own.** Updated v1.10.0 (2026-11-30): the trait gains the integrity key, and the transport stops parsing the entry's bytes.** Updated v1.9.0 (2026-11-30): the trait gains a batch apply, so a partial apply is detectable and the watermark sits at the failure boundary.** Updated v1.8.1 (2026-11-30): the accessor's second claim is stated against the substrate's actual model — a hole sits above the cut, not below it.** Updated v1.8.0 (2026-11-30): the trait gains a writer-LSN accessor, so the reader can state which writer LSN it holds.** Updated v1.7.0 (2026-11-29): a row whose authority does not verify reaches the wire as an authentication failure.** Updated v1.6.0 (2026-11-29): the substrate's adapter now maps its refusals onto the wire codes that name them.** Updated v1.5.0 (2026-11-29): the trait gains `read_wal_range_with_gaps`, so the serving side can say where the holes in a range are.** Updated v1.4.0 (2026-11-29): the adapter's error surface gains the two refusals RFC-0862 §Error Handling names — `E_SYNC_WAL_APPEND_FAIL` and `E_SYNC_SCHEMA_DRIFT` — which §Error Model said originated outside the adapter and so could not be produced at all.** Updated v1.3.1 (2026-11-26): the amendment this RFC's v1.3.0 made — the envelope subtype allocation map brought up to date with RFC-0850's platform identifiers — is ratified**, together with the ORR review loop's amendments to the other Accepted RFCs it touched. Updated v1.3.0 (2026-11-26): the envelope subtype allocation map now reflects RFC-0850's platform identifiers as they stand, including `TCP=0x0016` and `UDP=0x0017`. Updated v1.2.0 (2026-06-25): clarified bootstrap integration path via RFC-0863 `BootstrapOrchestrator` (RFC-0863 Phase 4 mission 0851p-a-base). Updated v1.1.0 (2026-06-21): added the `DatabaseSyncAdapter` trait boundary and the `octo-sync` leaf-workspace architecture per the Phase 1 + Phase 2 dep-avoidance research.

## Authors

- @cipherocto (research)

## Maintainers

- @cipherocto

## Related RFCs

- RFC-0850 (Networking): Deterministic Overlay Transport
- RFC-0851 (Networking): Gateway Discovery Protocol
- RFC-0851p-a (Networking): Network Bootstrap Protocol
- RFC-0852 (Networking): Deterministic Gossip Protocol
- RFC-0853 (Networking): Overlay Cryptography
- RFC-0855 (Networking): Mission Overlay Networks
- RFC-0855p-b (Networking): Mission Coordinator Lifecycle
- RFC-0855p-c (Networking): Domain Coordinator Role
- RFC-0860 (Networking): Proof-of-Relay
- RFC-0861 (Networking): CoordinatorAdmin Adapter Contract Refinements
- RFC-0126 (Numeric): Deterministic Serialization
- RFC-0104 (Numeric): Deterministic Floating-Point
- RFC-0200 (Storage): Production Vector-SQL Storage Engine v2

## Summary

The Stoolap Data Sync Protocol defines a wire-level sub-protocol for synchronizing the application-level database state of two Stoolap fork instances (at `/home/mmacedoeu/_w/databases/stoolap`) over the CipherOcto overlay network. The protocol rides on DOT envelopes (RFC-0850) with new envelope payload discriminators `0xA0–0xC2`, uses OCrypt mission-key derivation (RFC-0853) for authentication and confidentiality, and reuses the Stoolap fork's V2 binary WAL (with LSN + CRC32) and snapshot files as the source of truth. v1 is single-leader (one writer node, N read-replicas) with deterministic LSN ordering; the protocol is designed to be extensible to N-node gossip via DGP anti-entropy in Phase 3.

## Review Trail

This RFC was extracted from `docs/research/stoolap-data-sync-via-cipherocto-network.md` (v2.0, post 11-round adversarial review) and `docs/use-cases/stoolap-data-sync-via-cipherocto-network.md` (v1.8, post 9-round adversarial review), then itself subjected to 12 rounds of adversarial review. The 60 findings (26 in R1, 6 in R2, 4 in R3, 5 in R4, 3 in R5, 1 in R6, 2 in R7, 1 in R8, 3 in R9, 4 in R10, 5 in R11, 0 in R12) are documented in `docs/reviews/rfc-0862-adversarial-review-r{1..12}.md`. R12 declared "VERDICT: ZERO ISSUES FOUND" and the loop terminated.

**Update v1.1.0** (2026-06-21): added §DatabaseSyncAdapter Trait below per the Phase 1 + Phase 2 dep-avoidance research. The update adds the `DatabaseSyncAdapter` trait (8 methods, sync, `Send + Sync + 'static`, with a 9-variant internal `SyncError` enum that maps to a subset of the 9 wire-level error codes in §Error Handling) and the `octo-sync` leaf-workspace architecture that prevents Cargo workspace cycles. See the trait's §Error Model for the many-to-one mapping rationale. Source research:

- [`docs/research/stoolap-dep-on-cipherocto-circular-avoidance.md`](../../docs/research/stoolap-dep-on-cipherocto-circular-avoidance.md) — Phase 1 (4-round review, R4 verdict: ZERO ISSUES FOUND).
- [`docs/research/octo-sync-database-adapter-trait.md`](../../docs/research/octo-sync-database-adapter-trait.md) — Phase 2 (4-round review, R4 verdict: ZERO ISSUES FOUND).

**Update invariants:** the wire protocol (envelope discriminators `0xA0–0xC2`, OCrypt contexts, LSN model, Merkle summary, state machine, error codes, security model, performance targets) is **unchanged**. The update is an _implementation-architecture_ refinement: where the original RFC described the cipherocto sync engine calling Stoolap DB functions directly, the update now describes the cipherocto sync engine consuming a `DatabaseSyncAdapter` trait, with a `StoolapAdapter` providing the Stoolap-side implementation. This is a strict refinement — the wire protocol, mission semantics, and security properties are preserved exactly.

## Dependencies

**Requires:**

- RFC-0850 (Networking): Deterministic Overlay Transport — envelope wire format, platform adapter framework, replay cache, fragmentation, multi-carrier propagation.
- RFC-0852 (Networking): Deterministic Gossip Protocol — anti-entropy Merkle summary pattern (§7) adapted for per-table segments; `GossipObject` with `object_type = 0x0008 SnapshotFragment` (to be specified in this RFC).
- RFC-0853 (Networking): Overlay Cryptography — `OverlayIdentity` (`public_key`, `identity_epoch`), `MissionKeyHierarchy` (per-mission `transport_keys_root`, `execution_keys_root`), HKDF-BLAKE3 derivation, ChaCha20-Poly1305 AEAD, Ed25519 signatures, AAD binding, replay protection (1h or 10K entries per `§7`), key rotation (24h grace per `§12`).
- RFC-0126 (Numeric): Deterministic Serialization — canonical encoding for all wire structs.
- RFC-0104 (Numeric): Deterministic Floating-Point — Stoolap's `octo_determin` dependency inherits DFP semantics; all sync code must use Stoolap's release profile (`Cargo.toml`: `codegen-units = 1`, `lto = true`, `overflow-checks = false`, `panic = "abort"`, `-C target-feature=-fma` via RUSTFLAGS).

**Optional:**

- RFC-0851 (Networking): Gateway Discovery Protocol — used for sync-capable peer discovery via the new `SyncCapable` bit in `capabilities_root` (proposed amendment to RFC-0851 §M-GDP-1 or a new section; bit position TBD by maintainer decision). [Not required for 0862-base (single-leader, NativeP2P); used by 0862f (multi-peer).]
- RFC-0851p-a (Networking): Network Bootstrap Protocol — bootstrap mechanism for the writer's `SyncNodeId`. [Not required for 0862-base (operator configures writer manually); used by 0862i (Raft overlay auto-failover).]
- RFC-0855 (Networking): Mission Overlay Networks — the `Replicator` role (proposed amendment to RFC-0855 §4.2 (Roles and Authorities)) and mission lifecycle; the writer is a `DomainCoordinator` (RFC-0855p-c) and the readers are `Observer`s. [Required for 0862-base (the mission is the Sync scope); the role amendment is a §10.3 change to RFC-0855.]
- RFC-0855p-b (Networking): Mission Coordinator Lifecycle — `CoordinatorLifecycle` (8 states) referenced for writer handover (out of scope for v1; see F8). [Not required for 0862-base; used by 0862i (F8 auto-failover).]
- RFC-0855p-c (Networking): Domain Coordinator Role — `DomainCoordinatorRecord`; basis for F8 auto-failover. [Not required for 0862-base; used by 0862i.]
- RFC-0860 (Networking): Proof-of-Relay — composite scoring (forwarding/availability/bandwidth/uptime/diversity with `WF=300, WA=250, WB=200, WU=150, WD=100`) used to score sync reliability; `SyncForwardingProof` variant proposed (amendment to RFC-0860 §9 Forwarding Proofs). [Not required for 0862-base; used by 0862f (multi-peer) and 0862g (multi-carrier).]
- RFC-0200 (Storage): Production Vector-SQL Storage Engine v2 — the body-section Raft sketch and the brief §A "Replication Model" table are superseded by this RFC for the two-node case. [Not required for 0862-base; used by 0862i (Raft overlay).]

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles). ✅ Verified: this RFC depends on the listed RFCs; the listed RFCs do not depend on this RFC.
> 2. All "Requires" RFCs MUST be listed as mission prerequisites. ✅ (See §Key Files to Modify and the 0862-base mission.)
> 3. Optional dependencies MUST be documented separately from required. ✅
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted. — N/A: all "Required" dependencies are Accepted (0850, 0126, 0104) or Draft (0852, 0853) with stable spec; all "Optional" dependencies are Accepted (0851, 0851p-a, 0855, 0855p-b, 0855p-c, 0861) or Draft (0856, 0857, 0858, 0859, 0860, 0200) with stable spec.; all "Optional" dependencies are Accepted or Draft with stable spec.

## Design Goals

| Goal                                                                                                                                    | Target                                                                                                   | Metric                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| **G1 — Determinism.** All wire bytes deterministic; replay-safe across implementations.                                                 | 100% byte-equal across two independent builds (Linux x86_64, macOS arm64) with `-C target-feature=-fma`. | CI gate: byte-equal output for identical input sequences.                         |
| **G2 — Replay safety.** Per-peer LSN watermark + RFC-0850 `ReplayCache` + OCrypt replay cache.                                          | 0 replay acceptance across all enums.                                                                    | Adversarial test: re-inject 10K captured envelopes; expect 0 to be re-accepted.   |
| **G3 — Idempotency.** All operations are LSN-keyed.                                                                                     | 100% duplicate detection by LSN.                                                                         | Test: deliver each WAL entry 10×; expect 1 apply, 9 no-ops.                       |
| **G4 — Catch-up cost (worst case).** Bounded by LSN range + segment count.                                                              | `O(unapplied_LSNs + log₂ segments)` Merkle descent.                                                      | Benchmark: 1M-row DB, sync in <60s; 10GB DB, sync in <10min.                      |
| **G5 — LSN model.** Per-node LSN counters; v1 single-leader.                                                                            | 100% LSN-monotonicity across the leader's lifetime.                                                      | Property test: `entry.lsn == previous_lsn + 1` for all entries.                   |
| **G6 — Schema coordination.** DDL applied in LSN order.                                                                                 | 100% DDL success when writer and reader have the same schema.                                            | Test: writer adds/drops column/table; reader applies; verify final state matches. |
| **G7 (operational) — Read-while-syncing.** Readers always read against their own committed view.                                        | 0 read-disruption during sync.                                                                           | Test: reader issues queries during 1M-row sync; verify monotonic view.            |
| **G8 (operational) — Mission-binding precondition.** A node MUST be bound to a mission with sync-capable role before any sync attempts. | 100% rejection of sync attempts on unbound missions.                                                     | Test: sync attempt on unbound mission returns `RoleNotSyncCapable`.               |

> **Note on G7 and G8:** these are operational behaviors rather than design goals in the strict sense. G1–G6 are _design_ goals (determinism, replay-safety, idempotency, catch-up cost, LSN model, schema coordination); G7 and G8 are _operational requirements_ that the design must satisfy. The implementation must split these into a "Design Goals" section and an "Operational Requirements" section.

## Motivation

The Stoolap fork (at `/home/mmacedoeu/_w/databases/stoolap`) is a complete embedded SQL database with MVCC transactions, HNSW vector search, AS OF time-travel, a binary WAL with LSN, snapshot persistence, and an event publisher trait. However, the fork has **zero networking code** (`stoolap/Cargo.toml`; the only network-adjacent code is `libc::flock` for cross-process file locking at `src/storage/mvcc/file_lock.rs`). The fork's own `ROADMAP.md` lists Phase 3 "Network Protocol & Gossip" as DRAFT; the corresponding network-protocol RFC is not yet written.

The CipherOcto network has a complete overlay transport stack — Deterministic Overlay Transport (RFC-0850), Deterministic Gossip Protocol (RFC-0852), Overlay Cryptography (RFC-0853), Mission Overlay Networks (RFC-0855) — but **no RFC specifies the wire-level protocol for synchronizing application-level database state between two nodes**. The closest sketches are: (a) a `catch_up` pseudocode fragment in `RFC-0200` body section with no wire format, no RFC number, and no mission; and (b) the DGP anti-entropy Merkle-descent sketch in `RFC-0852 §7` (scoped to _overlay_ state, not application storage).

This RFC bridges the gap by defining a wire-level sub-protocol that:

1. **Rides on existing CipherOcto infrastructure.** No new transport; no new crypto; no new identity model. Uses DOT envelopes, OCrypt mission keys, DGP anti-entropy pattern.
2. **Reuses existing Stoolap primitives.** No new WAL format; no new snapshot format; no new transaction model. Uses the V2 binary WAL (with LSN + CRC32) and per-table snapshot files as the source of truth.
3. **Preserves determinism.** All wire bytes hashed with BLAKE3-256; values canonicalized via DCS (RFC-0126); DFP arithmetic (RFC-0104) preserved.
4. **Targets v1 = two nodes**, with explicit Phase 3 (DGP gossip) and Phase 4 (Raft overlay) extension paths.

## Roles and Authorities

This RFC defines two roles:

| Role                                 | Identifier                                                                                            | Authority Scope                                                                                                                                                                 | Lifecycle                                                                                                                                                                                                                                                                           | Source/Ref                                                                                                                                                                                              |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Writer** (a.k.a. `Replicator`)     | `SyncNodeId` (BLAKE3-256 of `OverlayIdentity.public_key                                               |                                                                                                                                                                                 | mission_id`, 32 bytes)                                                                                                                                                                                                                                                              | Read: local DB only. Write: full (commits transactions, generates WAL entries, ships `WalTailChunk` / `SyncSegment` envelopes). Configuration: declares the canonical `writer_node_id` for the mission. | Per-mission binding; held for the duration of the mission. | RFC-0855 §4.2 (proposed `Replicator` role amendment). |
| **Reader** (a.k.a. `Observer`)       | `SyncNodeId` (same construction)                                                                      | Read: full (queries the local DB, applies received WAL entries / snapshot segments in LSN order). Write: NONE. Configuration: declares the writer's `SyncNodeId` it syncs from. | Per-mission binding; held for the duration of the mission.                                                                                                                                                                                                                          | RFC-0855 §4.2 (`Observer` role, already exists).                                                                                                                                                        |
| **Domain Coordinator** (writer-side) | `DomainCoordinatorRecord` extending `CoordinatorRecord` with mission/domain/group_jid/platform fields | Read/write: the writer's `DomainCoordinator` (RFC-0855p-c) is the entry point for Sync on the writer side.                                                                      | 8-state `CoordinatorLifecycle` (Designated → Elected → Active → Suspect → Handover → Demoting → Resigned → Inactive) per RFC-0855p-b. In v1, the writer is `Active` for the duration of the mission; `Handover` and `Demoting` are not exercised (v1 has no auto-failover; see F8). | RFC-0855p-c + RFC-0855p-b.                                                                                                                                                                              |
| **Per-peer state machine**           | Per-peer `SyncStateMachine`                                                                           | Local state for the connection to one peer: `Init → Connecting → Authenticating → Streaming → Suspect → Reconnecting → Terminated` (7 states; see §Lifecycle Requirements).     | Per-connection; 7 states.                                                                                                                                                                                                                                                           | This RFC.                                                                                                                                                                                               |

**Role transitions:**

- **Writer is bound** to a mission (RFC-0855 lifecycle `Created → ... → Active`); the binding is performed by the operator (no on-chain election in v1).
- **Reader is bound** to a mission with `writer_node_id` configured; if `writer_node_id` does not match the `SyncNodeId` derived from the writer's `OverlayIdentity.public_key`, the reader rejects all `AuthChallenge` responses.
- **Domain Coordinator handover** is NOT exercised in v1; F8 is the future mission for this.
- **Out-of-scope roles:**
  - **`Executor` (RFC-0855 §4.2)** — writers do not execute missions; Sync is a transport layer, not a mission executor.
  - **`Validator` (RFC-0855 §4.2)** — readers do not validate; Sync applies WAL entries deterministically without cryptographic consensus.
  - **`Relay` (RFC-0855 §4.2)** — used only at the transport layer (DOT's multi-carrier propagation may relay Sync envelopes as generic DOT envelopes); not a Sync-level role.
  - **`Platform operators`** — manage physical group membership per `RFC-0850p-a`'s `GroupConfig.operator_phone`. Out of scope for Sync; Sync is above the platform layer.
  - **`Archivist`, `Prover`, `Aggregator` (RFC-0855 §4.2)** — not used by Sync; these are mission-execution roles that Sync may emit events to (via `WalPubSub`) but does not synchronize.
  - **`Validator` (RFC-0855p-b slash tally)** — slash tally for `sync_peer_misbehavior` is a `DomainCoordinator` function per RFC-0855p-c, not a Sync-level role.

**ACCEPTED IMPLICIT ROLES**

- **Operator** (v1) — the operator is trusted to correctly configure `writer_node_id`, the Sync transport, and the mission key set. Operator compromise is the primary threat surface (see §Adversary Analysis Threat 6). This is an _accepted implicit role_ that must be made explicit at `Accept` status (per BLUEPRINT template v1.3). Deadline: F2 (trust-anchored storage checkpoint) will reduce operator trust to a single bootstrap verification.

## Specification

### System Architecture

```
┌────────────────────────────────────────────────────────────────────┐
│                  CipherOcto Sync Sub-Protocol (this RFC)           │
│  ┌────────────────────────────────────────────────────────────┐    │
│  │  SyncRequest / SyncResponse / SyncSegment / SyncSummary    │    │
│  │  (DCS-encoded, OCrypt-encrypted, RFC-0850 envelope subtypes │    │
│  │   DOT/1/SYNC_*)                                            │    │
│  └────────────────────┬───────────────────────────────────────┘    │
│                       │                                            │
│  ┌────────────────────┴───────────────────────────────────────┐    │
│  │  Sync Engine:                                              │    │
│  │   - LSN tracker (per-peer, per-table)                      │    │
│  │   - Merkle segment summary builder (per-table)            │    │
│  │   - Snapshot segment indexer (per mission 0862c)           │    │
│  │   - Dedup cache (BLAKE3-256 of (peer,lsn) → bool)         │    │
│  │   - Replay protection (RFC-0850 ReplayCache integration)  │    │
│  │   - Rate limiter (per-peer token bucket)                   │    │
│  └────────────────────┬───────────────────────────────────────┘    │
│                       │                                            │
│  ┌────────────────────┴───────────────────────────────────────┐    │
│  │  Transport adapters:                                       │    │
│  │   - NativeP2P (libp2p gossipsub, RFC-0850 §3.1 0x000A)    │    │
│  │   - QUIC (RFC-0850 §8.7) — alternative primary            │    │
│  │   - Webhook (HTTP) — fallback for air-gapped bridges      │    │
│  │   - Multi-carrier (Telegram/Discord/Matrix) — best-effort │    │
│  └────────────────────┬───────────────────────────────────────┘    │
│                       │                                            │
│  ┌────────────────────┴───────────────────────────────────────┐    │
│  │  OCrypt (RFC-0853)                                         │    │
│  │  MissionKeyHierarchy, HKDF-BLAKE3, ChaCha20-Poly1305,      │    │
│  │  MissionId-derived AAD, 24h revocation grace                │    │
│  └────────────────────┬───────────────────────────────────────┘    │
│                       │                                            │
│  ┌────────────────────┴───────────────────────────────────────┐    │
│  │  DOT (RFC-0850)                                            │    │
│  │  DeterministicEnvelope, 23 platform adapters,             │    │
│  │  fragmentation, replay cache, logical timestamps          │    │
│  └────────────────────────────────────────────────────────────┘    │
│                                                                    │
│  Above the new layer, the Sync protocol surfaces as:               │
│    octo-sync/ (leaf workspace at cipherocto/octo-sync/):             │
│      src/{summary,stream,segment,keyring,state,adapter,error,types}.rs │
│      src/test_util.rs (MockAdapter)                                 │
│    stoolap fork: crates/sync-adapter/src/sync_adapter.rs (StoolapAdapter) │
│    cipherocto workspace: crates/octo-network/src/sync_bridge/        │
│      (consumes octo_sync::DatabaseSyncAdapter via spawn_blocking)  │
└────────────────────────────────────────────────────────────────────┘
```

### Envelope Payload Discriminators

New envelope payload discriminators (the byte that follows the `DeterministicEnvelope` header per RFC-0850) are allocated from the 8-bit envelope payload discriminator space. The space has 256 values; the following are reserved for Sync:

| Code   | Name              | Direction       | Description                                                              |
| ------ | ----------------- | --------------- | ------------------------------------------------------------------------ |
| `0xA0` | `SummaryRequest`  | Reader → Writer | "Give me your per-table Merkle summaries"                                |
| `0xA1` | `SummaryResponse` | Writer → Reader | Per-table `(table_id, segment_root, count, lsn_watermark, hmac)`         |
| `0xA2` | `SegmentRequest`  | Reader → Writer | "Send me table T, segment S, expected root R"                            |
| `0xA3` | `SegmentResponse` | Writer → Reader | Per-table snapshot segment (snapshot-<ts>.bin bytes)                     |
| `0xA4` | `SegmentNotFound` | Writer → Reader | "I don't have that segment"                                              |
| `0xA5` | `NodeStatus`      | Writer ↔ Reader | Node-level LSN, mission_id, identity_epoch                               |
| `0xB0` | `WalTailRequest`  | Reader → Writer | "Send me writer W's entries from LSN X" (W = 0 means the writer you are) |
| `0xB1` | `WalTailResponse` | Writer → Reader | `WalTailChunk` (entries in `[from_lsn, to_lsn]` inclusive)               |
| `0xB2` | `WalTailEnd`      | Writer → Reader | "Stream ended" for writer W (defensive: receivers also use `is_last`)    |
| `0xB3` | `LsnAck`          | Reader → Writer | "I have applied up to LSN X, and I hold the writer's cut at LSN Y"       |
| `0xB4` | `HeldWriters`     | Writer ↔ Reader | "These are the writers I hold, and this is my cut of each"               |
| `0xC0` | `Heartbeat`       | Writer ↔ Reader | Liveness probe (5s interval, 10s Suspect)                                |
| `0xC1` | `AuthChallenge`   | Reader → Writer | Mission-key derivation challenge (RFC-0853 §6)                           |
| `0xC2` | `AuthResponse`    | Writer → Reader | Ed25519-signed `(peer_short_id                                           |     | ts  |     | public_key |     | mission_id)` |

Reserved for future: `0xC3-0xFF` (61 codes).

### Data Structures

```rust
// All structures are DCS-encoded (RFC-0126) before encryption (OCrypt ChaCha20-Poly1305).

/// Per-table Merkle summary in a SummaryResponse envelope.
pub struct SyncSummary {
    pub table_id: u32,                  // BLAKE3-256(table_name)
    pub segment_count: u32,
    pub segment_root: [u8; 32],         // BLAKE3-256 over 16-way Merkle tree of per-segment payload hashes
    pub lsn_watermark: u64,             // highest LSN applied to this table
    pub hmac: [u8; 32],                 // HMAC-BLAKE3(transport_key, summary_body)
}

/// Per-table snapshot segment in a SegmentResponse envelope.
pub struct SyncSegment {
    pub table_id: u32,
    pub segment_index: u32,
    pub segment_root: [u8; 32],         // matches the root in SyncSummary
    pub payload: Vec<u8>,               // a single <dsn-path>/snapshots/<table>/snapshot-<ts>.bin file
    pub compression: u8,                // 0=raw, 1=lz4 (matches stoolap Cargo.toml:74 lz4_flex)
    pub crc32: u32,                     // matches WAL V2 trailer convention
    pub lsn_watermark: u64,             // the LSN of the highest committed entry included in this
                                        // segment. After applying this segment, the reader advances
                                        // its LSN watermark to `max(reader.lsn_watermark, segment.lsn_watermark)`.
}

/// Stream of WAL entries in a WalTailResponse envelope.
pub struct WalTailChunk {
    pub from_lsn: u64,                   // inclusive
    pub to_lsn: u64,                     // inclusive
    pub writer_epoch: u64,               // the writer whose entries the chunk carries
    pub entries: Vec<Vec<u8>>,          // raw WALEntry::encode() output
    pub is_last: bool,                   // true if to_lsn == writer.current_lsn
                                        // (defensive: if WalTailEnd is lost, the reader uses
                                        //  this to know the stream is done; either signal is sufficient)
}

/// A served range of WAL entries, and the writer they belong to.
pub struct ServedRange {
    pub writer_epoch: u64,               // the writer the entries belong to
    pub entries: Vec<Vec<u8>>,
    // The point the writer's run for that epoch starts at, when the writer
    // published one. None means the writer named no starting point.
    pub published_start: Option<u64>,
}

/// A reader's request for a writer's entries (envelope 0xB0).
pub struct WalTailRequest {
    pub from_lsn: u64,                   // the first LSN wanted, in the writer's number space
    pub writer_epoch: u64,               // the writer asked for; 0 means "the writer you are"
}

/// The end of a writer's stream (envelope 0xB2).
pub struct WalTailEnd {
    pub final_lsn: u64,                  // the writer's final LSN in its own number space
    pub writer_epoch: u64,               // the writer the batch was about
}

/// The writers a node holds, and what it holds of each (envelope 0xB4).
pub struct HeldWriters {
    pub writers: Vec<WriterState>,       // one per writer: the epoch, the cut, and whether the hold is the state
}

/// Node-level status (separate envelope, not per-table).
pub struct NodeStatus {
    pub node_id: SyncNodeId,             // 32 bytes (see below)
    pub current_lsn: u64,                 // node-level LSN (max across tables)
    pub mission_id: [u8; 32],
    pub identity_epoch: u64,             // RFC-0853 §12 key rotation counter
}

/// Sync-specific node identity. Distinct from RFC-0850's PlatformIdentity and the
/// `PeerId` type in `octo-network/src/dot/adapters/coordinator_admin.rs:127` to avoid
/// a name collision (the existing `PeerId` is `pub struct PeerId(pub String)`).
pub struct SyncNodeId(pub [u8; 32]);
pub struct SyncPeerId(pub [u8; 32]);

// SyncNodeId = BLAKE3(OverlayIdentity.public_key || mission_id) per RFC-0853:163
// (NOT signing_key; not verifying_key; the actual field is public_key).
```

### Naming note

The `SyncNodeId` / `SyncPeerId` types are deliberately distinct from:

- `crates/octo-network/src/dot/adapters/coordinator_admin.rs` — `pub struct PeerId(pub String);` (used by `CoordinatorAdmin` trait for string-typed peer identifiers in the mission layer)
- RFC-0853's `OverlayIdentity.public_key` (the raw 32-byte Ed25519 public key, not a hash)

The Sync types are the BLAKE3-256 hash `BLAKE3(public_key || mission_id)` and are namespaced to the Sync protocol to avoid Rust compilation conflicts.

### Algorithms

#### 4.3.1 Identity, key hierarchy, and trust

- **Node identity** = `OverlayIdentity` per RFC-0853 §4 (Ed25519 keypair: `public_key: [u8; 32]` per RFC-0853:163, with the corresponding private key held by the node and never advertised; the `signature: [u8; 64]` field is the Ed25519 self-signature — the node signs its own `public_key` to prove possession of the corresponding private key). At Sync handshake time, the node advertises its `OverlayIdentity.public_key`.
- **SyncNodeId = BLAKE3(public_key || mission_id)** (32 bytes). First 16 bytes are the "short" id used in logs; full 32 bytes in envelopes.
- **SyncPeerId = BLAKE3(peer_public_key || mission_id)** — same construction for remote nodes, where `peer_public_key` is the remote node's `OverlayIdentity.public_key`.
- **Encryption keys** (transport_key and execution_key) derived from `MissionKeyHierarchy.mission_root_key` (RFC-0853) via `HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)`. The `transport_key` is used for `SyncSummary.hmac`; the `execution_key` is used for ChaCha20-Poly1305 AEAD on `SyncSegment` / `WalTailChunk` payloads. Per-mission, not per-message. To be documented in §6 (Mission Cryptography) of RFC-0853. See Appendix B for the full key hierarchy diagram.
- **AEAD AAD** for OCrypt: `(envelope_id || sender_ephemeral_public || mission_id || logical_timestamp || sequence)` per RFC-0853 §4 (Deterministic Envelope Encryption).
- **AuthChallenge/AuthResponse signature payload** (the Ed25519 signature, separate from AAD): `(peer_short_id || timestamp || public_key || mission_id)`. The receiver validates the signature against the mission's public key set distributed via `GatewayAdvertisement.trust_root` (RFC-0851 §10 Gateway Cache, M-GDP-2 cache-eviction formula).
- **Trust anchor**: a `DOT/1/SYNC_AUTH_RESPONSE` carries a signature over the tuple above. The peer validates with the mission's public key set. This reuses the RFC-0851p-a Mode A trust-anchored bootstrap pattern.
- **Rate limit**: per-peer token bucket (100 envelopes/s sustained, 500 burst; configurable per mission). Enforced at the Sync engine, not at the platform adapter.

#### 4.3.2 LSN model and ordering

- **WAL application order** is the writer's local LSN order. The Sync protocol never re-orders; it ships entries in the order the writer committed them.
- **Table application order** is canonical: `(table_id, lsn, row_id, op_type)`. A node receiving entries from multiple peers at once (future Phase 3 gossip) sorts by this key and applies in order.
- **Hashing**: BLAKE3-256 for all sync wire hashes (envelope_id, segment_root, summary HMAC, node_id). Matches RFC-0850 `envelope_id`, RFC-0852 `object_hash`, RFC-0853 primitives, and the Stoolap `octo_determin` dependency.
- **Merkle segment tree**: 16-way (matches `HexaryProof` convention in `stoolap/src/trie/proof.rs`; minimum size ~120 bytes for empty `levels` and `path` vectors). Root = BLAKE3-256 of the 16 child hashes (or itself if leaf). Tree depth ≤ 4 for ≤ 65 536 segments per table.
- **Uncommitted transactions** are NOT shipped. Sync streams only entries with a `Commit` marker; `Rollback` markers trigger entry discard on the reader (matches `WALManager::replay_two_phase` semantics at `stoolap/src/storage/mvcc/wal_manager.rs`).
- **v1 single-leader → total order via LSN.** Phase 3 multi-peer will need per-row HLC or vector clocks; deferred to F1.
- **Reader handling of `WalTailEnd` and `is_last`:** if `WalTailEnd` (envelope `0xB2`) is received, the reader stops waiting for more chunks immediately. If `is_last` is true in the most recent `WalTailChunk` and no `WalTailEnd` arrives within `wal_tail_end_timeout` (5s), the reader also stops. The reader treats either signal as sufficient — both are belt-and-suspenders. If a chunk arrives after `WalTailEnd` (out-of-order delivery), the reader dedupes by LSN and discards the late chunk.

#### 4.3.3 WAL-tail streaming (Approach B)

1. **Writer**: On every `TransactionEngineOperations::record_commit(txn_id)` (the Stoolap commit hook at `stoolap/src/storage/mvcc/transaction.rs`), capture the LSN range `[previous_lsn+1, current_lsn]`.
2. **Writer → Reader (live)**: Periodically (every `commit_batch_size` commits, default 100) or on demand (e.g., reader's `WalTailRequest`), wrap the captured entries in `WalTailChunk { from_lsn, to_lsn, writer_epoch, entries, is_last }` and ship as a `WalTailResponse` envelope. The chunk names the **writer** whose entries it carries, because the serving side may not be the writer: a relay serves another writer's entries under that writer's epoch, in that writer's number space.
3. **Reader**: For each received `WalTailChunk`, dedupe by LSN (using the per-peer LSN watermark), then apply each entry via `adapter.apply_wal_entry(entry)`. The adapter MUST persist the entry to its local WAL and advance `current_lsn()` (per §DatabaseSyncAdapter). This enables chain relay topologies where intermediate nodes forward entries to downstream peers.
4. **Reader → Writer (ack)**: After successful apply, send `LsnAck { applied_lsn: chunk.to_lsn, writer_epoch, held_writer_lsn, holds_state }`. The first field is the reader's own LSN, in the stream's order; the rest is the reader's statement of what it holds **of the writer** — the writer LSN it holds, and whether it holds the writer's state there or only a cut of it. The two claims are about two number spaces, and they travel together.
5. **Catch-up**: On `WalTailRequest { from_lsn: reader.lsn_watermark + 1, writer_epoch }`, the writer responds with the requested LSN range. The request names the **writer** whose entries are asked for, and the range is in that writer's number space. A `writer_epoch` of zero means "the writer you are": it is how a reader that does not know the writer's epoch yet asks for it, and the chunk that comes back names it. Zero is never a writer's epoch — it is reserved for "this entry carries no writer key".

#### 4.3.3.1 Chain Relay Topology

Chain relay extends WAL-tail streaming to multi-hop topologies where intermediate nodes forward entries to downstream peers.

```text
Writer (A) ──WAL──→ Relay (B) ──WAL──→ Leaf (C)
         star       chain hop 1        chain hop 2
```

**Requirements:**

1. Each intermediate node's `adapter.apply_wal_entry` MUST persist the entry to its local WAL (per §DatabaseSyncAdapter Durability).
2. Each intermediate node's `adapter.current_lsn()` MUST reflect applied entries (per §DatabaseSyncAdapter LSN Advancement).
3. Downstream peers connect to intermediate nodes using the same `WalTailRequest`/`WalTailChunk` protocol.
4. The intermediate node's `adapter.read_wal_range` MUST return the entries it received from upstream, under **the writer's** epoch: the range is read by writer, and the reader asks for a writer's range in that writer's number space. A writer the intermediate node does not hold is served as an empty range that **names** that writer, so the peer is told which writer it is about and that there is nothing of it.
5. The intermediate node MUST state which writers it holds, in the `HeldWriters` envelope (`0xB4`), so that a peer knows it can ask it for a writer's entries. The statement is per peer, and it lives in that peer's session.

**Failure mode if requirements not met:** If `apply_wal_entry` only applies to in-memory state without WAL persistence, the intermediate node's `current_lsn()` remains at 0, `read_wal_range` returns empty, and the downstream peer receives no entries. This is a silent failure — no error is raised.

**LSN namespacing:** The **writer's** number space is the writer's own, and the relay does not renumber what it receives: a received entry keeps the writer's epoch and the writer's LSN it came with, and the relay's own LSN is the relay's own. Node A's writer LSN 5 and node B's writer LSN 3 may refer to the same logical data, and the sync engine tracks per-peer watermarks in the writer's space to handle it correctly — each peer's watermark is independent. The **serving** side reads by writer for the same reason: the relay's local LSN space is the relay's own, so a request for a writer's range cannot be answered by reading the local range.

**v1 scope:** Chain relay is supported by the protocol but not required for v1 deployment. The default v1 topology is star (single-leader). Chain relay enables edge/gateway scenarios where direct writer connections are impractical.

#### 4.3.4 Anti-entropy Merkle summary (Approach D)

1. **Reader → Writer (initial sync)**: Send `SummaryRequest` (no payload).
2. **Writer → Reader**: Send `SummaryResponse { summaries: Vec<SyncSummary> }` for all tables.
3. **Reader**: For each table, compare its local `SyncSummary` with the writer's:
   - If `segment_root` matches and `lsn_watermark` matches: no-op (already in sync).
   - If `segment_root` matches but `lsn_watermark` is behind: request `WalTailRequest` for the missing LSN range.
   - If `segment_root` differs: descend the Merkle tree to find divergent segments, then send `SegmentRequest { table_id, segment_index, expected_root }` for each.
4. **Writer → Reader (per segment)**: Send `SegmentResponse { segment }` or `SegmentNotFound` (which forces a re-snapshot on the writer side; see §Error Handling).
5. **Reader** receives each segment, verify `BLAKE3-256(payload) == segment.segment_root` and `crc32(payload) == segment.crc32`. On mismatch, retry with exponential backoff (max 3 attempts, 1s/2s/4s). **The 3-attempt exponential backoff in this step is the soft-retry path within a single sync session** (i.e., before process restart). On persistent mismatch, mark peer `Suspect`, then `Terminated`. (See §Lifecycle Requirements for the post-restart recovery path.)

### Lifecycle Requirements

The per-peer `SyncStateMachine` has **7 states** (not 8 like RFC-0855's `CoordinatorLifecycle`):

```rust
#[repr(u8)]
enum SyncLifecycle {
    Init            = 0x00,  // local startup; not yet attempted connection
    Connecting      = 0x01,  // TCP/TLS handshake in progress
    Authenticating  = 0x02,  // AuthChallenge/AuthResponse in progress
    Streaming       = 0x03,  // WAL-tail streaming active; lsn_watermark advancing
    Suspect         = 0x04,  // no heartbeat for `2 × heartbeat_interval` (10s)
    Reconnecting    = 0x05,  // backoff in progress; will retry Connecting
    Terminated      = 0x06,  // peer rejected (auth fail) or mission ended; no retry
}
```

| From           | To             | Trigger                                                                                                                          | Deterministic? | Side Effects                                                          | Signing |
| -------------- | -------------- | -------------------------------------------------------------------------------------------------------------------------------- | -------------- | --------------------------------------------------------------------- | ------- |
| Init           | Connecting     | Local config: `writer_node_id` or `reader_node_id` matches; mission bound; sync feature enabled                                  | Yes            | TCP/TLS dial to peer's published endpoint                             | n/a     |
| Connecting     | Authenticating | TCP/TLS handshake complete; OCrypt mission key derived                                                                           | Yes            | Derive `transport_keys_root` for this peer; send `AuthChallenge`      | n/a     |
| Connecting     | Terminated     | TCP/TLS handshake fails after `3 × connect_timeout` (30s total)                                                                  | Yes            | Emit `ConnectFailed` event locally                                    | n/a     |
| Authenticating | Streaming      | `AuthResponse` signature verifies; `public_key` matches expected `writer_node_id` (for readers) or peer registered (for writers) | Yes            | Send initial `SummaryRequest`; begin heartbeat                        | n/a     |
| Authenticating | Terminated     | `AuthResponse` signature fails OR `public_key` mismatch OR `identity_epoch` rolled back                                          | Yes            | Emit `AuthFailed` event locally; log slash-tally candidate            | n/a     |
| Streaming      | Suspect        | No heartbeat or LSN progress for `2 × heartbeat_interval` (10s)                                                                  | Yes            | Emit `PeerUnreachable` event locally; start reconnect timer           | n/a     |
| Streaming      | Terminated     | LSN regression detected OR `identity_epoch` changed unexpectedly                                                                 | Yes            | Emit `LsnRegression` event locally; slash-tally candidate             | n/a     |
| Suspect        | Reconnecting   | `reconnect_interval` (5s) elapsed                                                                                                | Yes            | Start backoff timer                                                   | n/a     |
| Reconnecting   | Connecting     | Backoff timer fired (max 60s with jitter)                                                                                        | Yes            | Re-dial peer                                                          | n/a     |
| Reconnecting   | Terminated     | `reconnect_attempts` (max 5 attempts, ~5 min) exhausted                                                                          | Yes            | Emit `PeerUnreachablePersistent` event; require operator intervention | n/a     |
| Streaming      | Streaming      | Heartbeat every 5s; LSN advances; rate limit 100/s sustained                                                                     | Yes            | Update `lsn_watermark`; emit `LsnAck` periodically                    | n/a     |
| Streaming      | Terminated     | Mission `Active → Terminated` per RFC-0855 lifecycle                                                                             | Yes            | Close TCP/TLS; emit `SyncTerminated` event                            | n/a     |

**Liveness check:** Heartbeat (5s interval) + LSN-progress probe (at least 1 LSN-ack per 30s).

**Recovery semantics:** on missed heartbeat, transition to `Suspect` after `2 × heartbeat_interval` (10s); on persistent unreachability after 5 min, transition to `Terminated` (operator intervention required).

**Time bounds:** reconnect backoff `min(60s, 5 × 2^attempt)` with ±20% jitter; max 5 reconnect attempts before `Terminated`.

> **Justification for 7 states (not 8 like RFC-0855's CoordinatorLifecycle):** The Sync state machine does not transition through `Handover` (a coordinator-only state per RFC-0855p-b). v1 has no auto-failover; the writer is statically designated at mission start.

### Determinism Requirements

MUST specify deterministic behavior for all operations affecting consensus-relevant state.

- **Wire encoding**: DCS (RFC-0126) for all struct fields. BLAKE3-256 for all hashes. HMAC-BLAKE3 for authenticators. LZ4 for compression (LZ4 is byte-deterministic; see §RFC-0008 Execution Class Mapping).
- **LSN assignment**: Counter, no wall clock. `entry.lsn = self.current_lsn.fetch_add(1, Ordering::SeqCst) + 1` per `stoolap/src/storage/mvcc/wal_manager.rs`.
- **Merkle root computation**: BLAKE3-256 over the 16 child hashes (sorted by `segment_index`). Children are leaves (themselves BLAKE3-256 of `segment.payload`) or zero hashes for empty slots.
- **HMAC binding**: `hmac = HMAC-BLAKE3(transport_key, summary_body || node_id)`. The transport_key is derived per-peer per-mission; recomputing on the writer and reader sides must produce the same bytes.
- **No wall clock in wire protocol.** The `timestamp` field in `AuthResponse` is for replay-window enforcement (RFC-0853 §7), not for ordering.

### RFC-0008 Execution Class Mapping

| Operation                                              | Class | Rationale                                                                                                                                                                                                            |
| ------------------------------------------------------ | ----- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SyncSummary` encoding                                 | **A** | DCS-encoded, BLAKE3-256 hashed, HMAC-BLAKE3 — all deterministic                                                                                                                                                      |
| `SyncSegment` encoding                                 | **A** | DCS-encoded, BLAKE3-256 hashed, CRC32 trailer, LZ4 (LZ4 is byte-deterministic)                                                                                                                                       |
| `WalTailChunk` encoding                                | **A** | Raw `WALEntry::encode()` output (stoolap V2 binary is already canonical across implementations per RFC-0104)                                                                                                         |
| `NodeStatus` encoding                                  | **A** | Same as `SyncSummary`                                                                                                                                                                                                |
| `AuthChallenge` nonce                                  | **A** | Must be unique per session; HKDF-BLAKE3-derived                                                                                                                                                                      |
| Replay cache eviction                                  | **A** | RFC-0850 already specifies BTreeMap with deterministic tie-break                                                                                                                                                     |
| LSN monotonicity enforcement on receiver               | **A** | Per-entry `entry.lsn == previous_lsn + 1` check                                                                                                                                                                      |
| Merkle segment tree root                               | **A** | BLAKE3-256 over 16 child hashes                                                                                                                                                                                      |
| Compression selection (LZ4 vs raw)                     | **A** | LZ4 is byte-deterministic; selection is encoded in the segment                                                                                                                                                       |
| Snapshot segment generation (atomic-rename)            | **A** | The atomic-rename semantics of `MVCCEngine::create_snapshot` (`stoolap/src/storage/mvcc/engine.rs`, rename at `engine.rs`) are part of the protocol contract; a reader that observes a half-written segment is a bug |
| Dedup cache eviction (per-peer LSN)                    | **A** | BTreeMap by LSN                                                                                                                                                                                                      |
| Mission key derivation                                 | **A** | RFC-0853 already Class A                                                                                                                                                                                             |
| Logical timestamp assignment                           | **A** | Counter, no wall clock                                                                                                                                                                                               |
| Transport selection (NativeP2P vs Webhook vs Telegram) | **B** | Affects message arrival order and reliability, hence convergence; deterministic when configured with a fixed transport                                                                                               |
| Retry/backoff                                          | **B** | Affects convergence order; deterministic when retry interval is configured                                                                                                                                           |
| Diagnostic logging                                     | **C** | Does not affect state                                                                                                                                                                                                |
| Path selection in the DRS sense                        | **C** | Per RFC-0856 itself                                                                                                                                                                                                  |

### Error Handling

| Code                           | Name               | Cause                                                                                 | Recovery                                                                                                                                                                                            |
| ------------------------------ | ------------------ | ------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `E_SYNC_AUTH_FAIL`             | AuthFailure        | `AuthResponse` signature invalid, `public_key` mismatch, or `identity_epoch` rollback | Transition to `Terminated`; emit `AuthFailed` event; slash-tally candidate (subject to F8 maintainer decision on which slash code to allocate; see `RFC-0850p-c §6` reserved range `0x0013-0xFFFF`) |
| `E_SYNC_LSN_REGRESSION`        | LsnRegression      | Received entry with `entry.lsn < previous_lsn + 1`                                    | Transition to `Terminated`; emit `LsnRegression` event; slash-tally candidate                                                                                                                       |
| `E_SYNC_SEGMENT_CORRUPTION`    | SegmentCorruption  | `BLAKE3-256(payload) != segment.segment_root` or `crc32(payload) != segment.crc32`    | Retry with exponential backoff (3 attempts, 1s/2s/4s); on persistent failure, mark peer `Suspect`, then `Terminated`                                                                                |
| `E_SYNC_SEGMENT_NOT_FOUND`     | SegmentNotFound    | Writer replied with `0xA4` (writer's snapshot was deleted)                            | Reader re-sends `SummaryRequest`; **writer regenerates the snapshot per-table via `MVCCEngine::create_snapshot_for_table`** (per mission 0862c) and ships; reader retries                           |
| `E_SYNC_RATE_LIMIT`            | RateLimitExceeded  | Reader's token bucket exhausted (>100 envelopes/s sustained)                          | Writer backs off (drop or queue); reader increments per-peer rate-limit counter; on persistent rate-limit, mark peer `Suspect`                                                                      |
| `E_SYNC_WAL_APPEND_FAIL`       | WalAppendFail      | `MVCCEngine` rejected an applied WAL entry (schema mismatch, corruption, etc.)        | Transition to `Terminated`; emit `WalAppendFail` event; operator must investigate (likely schema-version mismatch, F9 future work)                                                                  |
| `E_SYNC_SCHEMA_DRIFT`          | SchemaDrift        | DDL applied out of order or referenced DDL missing                                    | Abort the apply with a clear error; emit `SchemaDrift` event; transition to `Terminated`; operator must investigate (F9 future work)                                                                |
| `E_SYNC_HEARTBEAT_TIMEOUT`     | HeartbeatTimeout   | No heartbeat for `2 × heartbeat_interval` (10s)                                       | Transition to `Suspect` → `Reconnecting`                                                                                                                                                            |
| `E_SYNC_ROLE_NOT_SYNC_CAPABLE` | RoleNotSyncCapable | Mission is bound but local role is not `Replicator` or `Observer`                     | Refuse to open with `sync=on`                                                                                                                                                                       |
| `E_SYNC_EQUIVOCATION`          | Equivocation       | The peer sent two different entries for the same writer and the same ordering key     | Transition to `Terminated`; emit `Equivocation` event; the peer is slashed (`SyncEquivocation`, `0x0024`) — an equivocation is misbehaviour and does not resolve by retrying                        |

## Performance Targets

| Metric                                        | Target                    | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                |
| --------------------------------------------- | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **End-to-end replication latency (one-way)**  | < 50 ms p50, < 200 ms p99 | LAN (≤ 10 ms RTT), 1 KB write, single envelope                                                                                                                                                                                                                                                                                                                                                                                       |
| End-to-end replication latency (one-way, WAN) | < 500 ms p99              | WAN (≤ 100 ms RTT), 1 KB write                                                                                                                                                                                                                                                                                                                                                                                                       |
| **Throughput (single writer)**                | > 5,000 commits/s         | WAL streaming, batched; assumes 200-byte avg entry, `SyncMode::Normal`                                                                                                                                                                                                                                                                                                                                                               |
| Throughput (10 writers via DOM Phase 3)       | > 50,000 commits/s        | Aggregated via DOM (RFC-0857) — Phase 3                                                                                                                                                                                                                                                                                                                                                                                              |
| **First-time snapshot sync (1 GB)**           | < 60 s                    | LZ4, single parallel stream, ≥ 17 MB/s available bandwidth (typical residential broadband)                                                                                                                                                                                                                                                                                                                                           |
| First-time snapshot sync (10 GB)              | < 10 min                  | 4 parallel streams, ≥ 17 MB/s                                                                                                                                                                                                                                                                                                                                                                                                        |
| Catch-up after 1 min partition                | < 5 s                     | Anti-entropy Merkle descent, no snapshot re-ship                                                                                                                                                                                                                                                                                                                                                                                     |
| Catch-up after 1 hr partition                 | < 10 min                  | Snapshot re-ship from oldest LSN on disk                                                                                                                                                                                                                                                                                                                                                                                             |
| Heartbeat payload                             | ~ 64 bytes per heartbeat  | Envelope overhead (~ 256 bytes) + Heartbeat (64 bytes) + LSN-watermark sample (8 bytes) = ~ 328 bytes per 5s                                                                                                                                                                                                                                                                                                                         |
| Control plane budget                          | < 1% of bandwidth         | At 5K commits/s, 200-byte avg entry, the data plane is 1 MB/s. Heartbeats at 5s/heartbeat = 328 B / 5s = 66 B/s ≈ 0.007% of data plane. (328 B = 256-byte envelope overhead from the **wire overhead** calculation above + 64-byte heartbeat payload + 8-byte LSN-watermark sample.)                                                                                                                                                 |
| **Memory overhead (Sync engine per peer)**    | ≤ 50 MB                   | ReplayCache (10K × ~5 KB = 50 MB max) + dedup cache (160 KB) + in-flight segment buffers (default 0, lazy) + Sync engine state (negligible). The `≤ 50 MB` target uses **decimal** MB (1 MB = 1,000,000 bytes); the 50 MB ReplayCache + 160 KB dedup cache sums to ~50.16 MB in steady state, which is **at the target limit, not below** — operators may need to reduce ReplayCache to 9,000 envelopes in tight-memory deployments. |
| Cross-implementation determinism              | 100% byte-exact           | CI gate: Linux x86_64 and macOS arm64 builds produce identical wire bytes (with `RUSTFLAGS="-C target-feature=-fma"`)                                                                                                                                                                                                                                                                                                                |

## Implicit Assumptions Audit

| #   | Category                     | Assumption                                                                                                                                                                                                                                               | Where Relied Upon                                                         | Blast Radius if False                                                                                                                          | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                    |
| --- | ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Data integrity               | Receiver computes **BLAKE3-256** over each applied segment and aborts on mismatch                                                                                                                                                                        | §Data Structures (SyncSegment.segment_root)                               | If false, a corrupted segment is installed silently; downstream ZK proofs reference false data                                                 | 0862c unit test "segment_root verification": `BLAKE3-256(raw_payload) == segment.segment_root`.                                                                                                                                                                                                                                                                                                                        |
| 2   | Transport framing            | DOT platform adapters honor byte-exact framing                                                                                                                                                                                                           | §System Architecture (wire format)                                        | Telegram/IRC adapters may lose bytes at the fragmentation boundary                                                                             | Use the RFC-0850 fragmentation `DOT/F/...` envelope subtype for segments > adapter MTU. Test: round-trip 256B / 512B / 4KB / 1MB through every adapter.                                                                                                                                                                                                                                                                |
| 3   | Network behavior             | Network has bounded partition duration                                                                                                                                                                                                                   | §4.3.2 LSN model and ordering, §Implementation Phases Phase 1 test        | A long partition could force a snapshot re-ship on every reconnect; if partition > writer's WAL retention, the reader must resync from scratch | DGP anti-entropy Merkle summary limits the reship to _missing_ segments; `SnapshotRequest` is the recovery path. **ACCEPTED RISK**: reader can lose data if partition > writer's WAL retention window.                                                                                                                                                                                                                 |
| 4   | Configuration                | Sync config is correctly set up (peer IDs, mission ID, transport adapter selection, `writer_node_id`)                                                                                                                                                    | §4.3.1 Identity, key hierarchy, and trust, §Implementation Phases Phase 1 | A misconfigured reader may sync from the wrong peer or refuse to sync entirely                                                                 | Operator runbook + `stoolap sync doctor` CLI that validates config before opening a `Database`. 0862-base integration test "role_mismatch.rs" covers one misconfiguration case (wrong role); a broader "config-error injection" test is tracked for a future mission update.                                                                                                                                           |
| 5   | Identity stability           | Node identity (`OverlayIdentity`) is stable for the duration of a sync session; the cipher suite (ChaCha20-Poly1305 + Ed25519 + HKDF-BLAKE3) is fixed for the session and does not downgrade mid-sync                                                    | §4.3.1 Identity, key hierarchy, and trust                                 | A key rotation mid-sync would invalidate the per-peer LSN watermark and the HMAC; a cipher-suite downgrade would weaken confidentiality.       | OCrypt mission key rotation triggers a fresh `AuthChallenge`; in-flight envelopes from the old key are dropped. Cipher suite is fixed in the Sync envelope header and cannot be changed mid-session. 0862d unit test "summary_hmac is deterministic" covers HMAC stability. A broader "rotation during sync" test is tracked for a future mission update.                                                              |
| 6   | Resource availability        | Writer's commit rate is bounded below `5,000 commits/s`                                                                                                                                                                                                  | §Performance Targets                                                      | If writer exceeds this, reader cannot keep up; WAL buffer grows unbounded                                                                      | Reader's per-peer backpressure: reader sends `PAUSE` if its apply queue > 10K entries. **ACCEPTED RISK**: above 5K commits/s sustained, reader falls behind.                                                                                                                                                                                                                                                           |
| 7   | Resource availability        | Reader has enough disk space for incoming WAL + segments                                                                                                                                                                                                 | §Error Handling (disk-space check)                                        | Reader crashes if `/` fills up                                                                                                                 | Disk-space check before applying each segment; reject segment if free space < 2× segment size. **Operational**: monitor `df` on reader.                                                                                                                                                                                                                                                                                |
| 8   | Resource availability        | System has enough memory for Sync engine + replay cache + dedup cache (≤ 50 MB total per peer)                                                                                                                                                           | §4.3.1 Identity, key hierarchy, and trust (rate limit + replay cache)     | OOM if peer sends many unique envelopes at high rate                                                                                           | Bounded caches with deterministic eviction; per-peer rate limit caps inbound rate.                                                                                                                                                                                                                                                                                                                                     |
| 9   | Time source                  | OS provides monotonic time for `get_fast_timestamp()` (the writer's LSN counter)                                                                                                                                                                         | §Motivation (background), §4.3.2 LSN model and ordering                   | Counter rollback (kernel bug, VM migration) could break LSN monotonicity                                                                       | Counter is per-process, persisted in WAL; `find_safe_truncation_lsn` (free function at `engine.rs`) ensures counter only advances. **ACCEPTED RISK**: host-level clock attack.                                                                                                                                                                                                                                         |
| 10  | Network partition            | The OS, network stack, and platform adapters all support ordered, reliable byte streams for the chosen transport (NativeP2P / QUIC)                                                                                                                      | §System Architecture (transport selection)                                | Loss / reordering at the transport layer is handled by DOT's `ReplayCache` and fragmentation, but not by Sync itself                           | Documented in §Security Considerations.                                                                                                                                                                                                                                                                                                                                                                                |
| 11  | Upgrade safety               | Writer and reader are on the same software version (no mixed-version operation)                                                                                                                                                                          | §Compatibility                                                            | A reader on v0.4 cannot read a writer on v0.5 if the wire format changes                                                                       | WAL has format-version byte since V2; Sync envelope header has version byte `0x01` (v1) and `0x02` (v2). A v1 reader rejects envelopes with unknown version (forward-incompatible); a v2 reader accepts v1 envelopes (backward-compatible). The version byte is part of the OCrypt AAD, so a v1 reader cannot be tricked into accepting a v2 envelope as v1. **ACCEPTED RISK**: rolling upgrades require coordination. |
| 12  | Configuration                | Mission is bound and authenticated before any sync attempts                                                                                                                                                                                              | §4.3.1 Identity, key hierarchy, and trust (trust anchor)                  | Sync attempts fail at the AuthChallenge step; no state divergence                                                                              | Reader checks mission state at startup; refuses to open if mission is not `Active` per RFC-0855 lifecycle.                                                                                                                                                                                                                                                                                                             |
| 13  | Resource availability        | The cipherocto node has sufficient stake to participate in the mission (per RFC-0855 dual-stake: ≥ 1,000 OCTO global + role-specific)                                                                                                                    | §Motivation (RFC-0855 mission)                                            | Sync rejected by mission governance                                                                                                            | Mission admission check before opening a `Database` with sync. 0862-base integration test "role_mismatch.rs" covers one case (wrong role → no sync); a broader "insufficient stake" test is tracked for a future mission update.                                                                                                                                                                                       |
| 14  | Configuration                | At least one sync-capable peer is online and reachable when sync is attempted                                                                                                                                                                            | §System Architecture (transport)                                          | Sync hangs; reader times out after `2 × heartbeat_interval` (10s)                                                                              | Heartbeat + `Suspect` transition + `WriterUnreachable` event emitted locally. **ACCEPTED RISK**: zero-peer dead-end requires operator intervention.                                                                                                                                                                                                                                                                    |
| 15  | Schema coordination          | Writer and reader agree on schema (table definitions, column types) at sync time                                                                                                                                                                         | §Design Goals G6, §Security Considerations                                | DDL applied out of order; reader rejects                                                                                                       | DDL entries applied in LSN order; missing dependency aborts the apply with a clear error. **Operational**: schema migrations must be coordinated.                                                                                                                                                                                                                                                                      |
| 16  | Mission-binding precondition | A node MUST be bound to a mission with sync-capable role (`Replicator` or `Observer`) before any sync attempts. If the mission is bound but the role is not sync-capable, the AuthChallenge fails with `RoleNotSyncCapable` (no fallback, no downgrade). | §Design Goals G8                                                          | Unbound mission during sync; AuthChallenge fails                                                                                               | Reader refuses to open with `sync=on` unless mission is bound and the local role is sync-capable. The error code is stable across implementations (DCS-encoded enum).                                                                                                                                                                                                                                                  |
| 17  | Snapshot atomicity           | The writer never serves a half-written snapshot segment; segments are written to a temp file and atomic-rename'd when complete                                                                                                                           | §Algorithms §4.3.4 step 4 (atomic-rename semantics)                       | Reader sees a partial segment; CRC32 + segment_root detect and reject                                                                          | Stoolap's `MVCCEngine::create_snapshot` already uses atomic-rename. **Verified**: `engine.rs` (function definition), `engine.rs` (the actual `std::fs::rename` call with rollback on partial failure).                                                                                                                                                                                                                 |
| 18  | Configuration                | Reader persists its last applied LSN to disk (`state/sync-watermarks.bin`) and uses it on restart                                                                                                                                                        | §4.3.3 WAL-tail streaming (catch-up step)                                 | If the persisted LSN is incorrect (e.g., corrupted file), the reader resumes from the wrong position                                           | The persisted LSN is also committed to the WAL via `LsnAck`; on restart, the reader re-sends `SummaryRequest` to re-establish the LSN. 0862a integration test "Writer and reader restart" and 0862e unit test "Crash recovery" cover the restart and crash-recovery paths; a combined "dual-crash recovery" test (both nodes crash simultaneously) is tracked for a future mission update.                             |
| 19  | Operator trust               | Operator correctly designates the `writer_node_id` at mission start (no election in v1)                                                                                                                                                                  | §Design Goals G6, §Implementation Phases Phase 1                          | Reader syncs from a wrong peer; data is exposed to an unauthorized party                                                                       | CLI requires explicit `--writer-node-id` flag; refuses to start without it. **Operational**: this is a hard requirement, not a configuration option.                                                                                                                                                                                                                                                                   |
| 20  | Platform trust               | DOT platform adapters (Telegram, Discord, Matrix, etc.) honor byte-exact framing across their respective SDK upgrades                                                                                                                                    | §System Architecture (wire format)                                        | Upstream SDK changes could lose bytes at the boundary                                                                                          | DOT's per-adapter MTU handling + `DOT/F/...` fragmentation makes this recoverable. **ACCEPTED RISK**: monitor upstream SDK changelogs.                                                                                                                                                                                                                                                                                 |
| 21  | Configuration                | TLS / Noise / DTLS is correctly configured for the chosen transport (NativeP2P uses libp2p Noise; QUIC uses TLS 1.3)                                                                                                                                     | §System Architecture (transport)                                          | MITM if transport-layer security is misconfigured                                                                                              | Documented in the operator runbook; not a Sync-protocol concern. **Operational**.                                                                                                                                                                                                                                                                                                                                      |

> **Coverage of BLUEPRINT §"Categories to Audit":** the 21 rows above cover all 8 categories:
>
> - Operator trust: row 19
> - Platform trust: row 20
> - Time source: row 9
> - Network partition: rows 3, 10
> - Upgrade safety: row 11
> - Configuration: rows 4, 12, 14, 18, 21
> - Identity stability: row 5
> - Resource availability: rows 6, 7, 8, 13

## Security Considerations

- **Consensus attacks:** N/A — Sync is not consensus-relevant; it carries application state over a network, not a shared ledger.
- **Economic exploits:** slash-tally candidate for `AuthFailed`, `LsnRegression`, `SegmentCorruption` events. Slash codes TBD by maintainer decision (see `RFC-0850p-c §6` reserved range `0x0013-0xFFFF`; `0x0010` is already allocated to `FalseWitness` per `RFC-0850p-c:463`; `0x0012` is allocated to `CrossPlatformWitnessCollusion` per `RFC-0855p-c §9b:507`).
- **Proof forgery:** the segment_root is a BLAKE3-256 Merkle commitment; the HMAC binds the root to the writer's `transport_key`. A reader that receives a segment with mismatched root aborts. See §Adversary Analysis Threat 10, 11, 16.
- **Replay attacks:** per-peer LSN watermark + RFC-0850 `ReplayCache` + OCrypt replay cache (1h or 10K entries per `RFC-0853 §7`); mission_id binding in AAD. See §Adversary Analysis Threat 4, 8, 12.
- **Determinism violations:** all wire bytes hashed with BLAKE3-256; values canonicalized via DCS (RFC-0126); DFP arithmetic (RFC-0104) preserved. See §Determinism Requirements and §RFC-0008 Execution Class Mapping.

## Adversarial Review

The 5-Question Adversary Test is applied per row in §Adversary Analysis. A summary of the threat landscape:

- **Threat 1 — Fake WAL entry injection** (defense: OCrypt signature + HMAC + LSN monotonicity + segment_root cross-check). Residual: zero under standard Sybil-resistance assumptions.
- **Threat 2 — WAL entry withholding** (defense: heartbeat + LSN-watermark probe + auto-mark `Suspect` + reroute). Residual: zero if ≥2 sync-capable peers.
- **Threat 3 — Eclipse attack on new node** (defense: RFC-0851p-a Mode A + cross-platform diversity + invite-link). Residual: zero if operator follows policy.
- **Threat 4 — Replay of old WAL entry** (defense: replay cache + per-peer LSN watermark + HMAC binding). Residual: zero for state correctness.
- **Threat 5 — MITM during AuthChallenge** (defense: Ed25519 signature + peer_short_id derived from `public_key` + double-verify via `trust_root`). Residual: zero if `trust_root` is correctly bootstrapped.
- **Threat 6 — Compromise of writer node (key exfiltration)** (defense: OS hardening + F2 trust-anchored checkpoints + key rotation per `RFC-0853 §12`). Residual: high impact — operational HSM recommended in a future Sync protocol release.
- **Threat 7 — DoS via `WalTailRequest` flood** (defense: per-peer token bucket, 100 req/s sustained, 500 burst). Residual: <1% CPU overhead from rate-limiting.
- **Threat 8 — Long-tail replay after mission key rotation** (defense: AAD binds to `mission_id` not `identity_epoch`; rotate `mission_id` on key compromise). Residual: ≤24h replay window.
- **Threat 9 — Sybil attack creating a fake "primary" peer** (defense: reader is configured with a static `writer_node_id`; rejects mismatches). Residual: zero if `writer_node_id` is correctly configured.
- **Threat 10 — Snapshot corruption in transit** (defense: CRC32 trailer + BLAKE3-256 segment_root cross-check + retry). Residual: requires two bit-flips to defeat both.
- **Threat 11 — Compromise of OCrypt primitives** (defense: standardized primitives). Residual: monitor NIST; have a primitive-rotation RFC ready.
- **Threat 12 — Replay of old envelope against new mission key** (defense: AAD binds to `mission_id`; property test). Residual: zero if OCrypt correctly implemented.
- **Threat 13 — Memory exhaustion via ReplayCache growth** (defense: bounded cache + per-peer rate limit). Residual: ~5MB per peer max.
- **Threat 14 — Bandwidth exhaustion via `SnapshotFragment` flood** (defense: per-peer rate limit + size cap). Residual: small overhead.
- **Threat 15 — Reader accepts a malicious "official" snapshot** (defense: receiver verifies `segment_root` against the writer's published `SyncSummary`; HMAC binds the root to the writer's `transport_keys_root`). Residual: zero if the receiver cross-checks the summary.
- **Threat 16 — Merkle tree collision in `segment_root`** (defense: BLAKE3-256 has 128-bit collision resistance). Residual: infeasible.
- **Threat 17 — Monotonic counter rollback attack on LSN** (defense: counter persisted in WAL; `find_safe_truncation_lsn` ensures counter only advances). Residual: requires host compromise.
- **Threat 18 — Slashing-misbehavior false positive** (defense: `2 × heartbeat_interval` tolerance + configurable jitter + retry before escalation). Residual: <1% false-positive rate.
- **Threat 19 — Natural partition** (NOT an adversary attack; out of threat model scope). Listed in §Security Considerations (operational risks).

## Adversary Analysis

The 5-Question Adversary Test is applied per row in the table below. Q1 = "Who benefits (by capability)?"; Q2 = "What does it cost them (quantified)?"; Q3 = "What do they gain if successful?"; Q4 = "What's our defense and its cost to legitimate operation?"; Q5 = "What's the residual risk and is it acceptable?"

| #   | Threat                                                             | Q1 Who benefits?                                                                | Q2 Cost to attacker                                                                           | Q3 Gain if successful                                                                               | Q4 Defense                                                                                                                                                                                                                                           | Q5 Residual risk                                                                                                                                                                                                                                                                                                                        |
| --- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **Malicious peer injects fake WAL entries**                        | A misbehaving peer wanting to corrupt the replica                               | Mission stake (≥ 1,000 OCTO global + role-specific per RFC-0855p-b)                           | Replica accepts bogus rows/tables; downstream ZK proofs reference false data                        | OCrypt signature per envelope + HMAC-BLAKE3 per SyncSummary + LSN monotonicity check on receiver + segment_root cross-check + duplicate-segment detection                                                                                            | Operator must run a Sybil-resistant peer set (RFC-0851 diversity constraints: ≥2 Regional, ≥3 Global). If all peers collude, residual = total corruption. **Acceptable** under standard Sybil-resistance assumptions.                                                                                                                   |
| 2   | **Malicious peer withholds WAL entries**                           | A misbehaving peer wanting to starve the replica or create a fork               | Mission stake; sustained withholding drops trust score (PoRelay RFC-0860)                     | Replica falls behind, then forks if another peer advances                                           | Heartbeat (5s interval) + LSN-watermark probe + `Suspect` after `2 × heartbeat_interval` (10s) + auto-mark peer unhealthy + reroute via DRS (RFC-0856)                                                                                               | If all peers withhold simultaneously, the replica stalls. Operator must configure ≥2 sync-capable peers. **Acceptable.**                                                                                                                                                                                                                |
| 3   | **Eclipse attack on new node**                                     | An attacker controlling many fake identities                                    | Many fake identities (cheap in many Sybil scenarios) + sustained mission stake if stake-gated | Surround the new node with attacker peers; control its view of the world                            | RFC-0851p-a Mode A (5 foundation nodes, 3-of-5 intersection, ≥80% peer-list overlap) + cross-platform diversity ≥2 Regional, ≥3 Global + invite-link Mode C for human anchor                                                                         | A motivated attacker could still eclipse a node that joins from a single platform. **Operator policy** required: do not join from a single transport.                                                                                                                                                                                   |
| 4   | **Replay of an old WAL entry**                                     | A passive eavesdropper or a peer that captured a stale envelope                 | Network cost to replay (bandwidth + latency); no new key material needed                      | Cause the replica to apply a stale entry (idempotency prevents incorrect state, but wastes compute) | Replay cache (RFC-0850 BTreeMap<envelope_id, first_seen>) + per-peer LSN watermark + HMAC binding `(envelope_id, lsn, sender_ephemeral_public)` via OCrypt AAD                                                                                       | None for state correctness (idempotency); bandwidth waste only. **Acceptable.**                                                                                                                                                                                                                                                         |
| 5   | **MITM during AuthChallenge**                                      | A network-positioned attacker                                                   | Mission stake to register a `public_key` + network position                                   | Impersonate a peer and receive Sync streams                                                         | Ed25519 signature in AuthResponse; peer_short_id derived from `public_key`; double-verify via `GatewayAdvertisement.trust_root` (RFC-0851)                                                                                                           | Conditional: if `trust_root` is correctly bootstrapped (RFC-0851p-a Mode A or C), residual is **none**; if bootstrapped from a single untrusted source, residual is full impersonation. **Operator must verify trust_root at mission start.**                                                                                           |
| 6   | **Compromise of writer node (key exfiltration)**                   | An attacker with physical/logical access to the writer's host                   | Engineering effort (root/credential access)                                                   | Read all data; write any data; impersonate the writer to all readers                                | OS-level hardening (out of scope); F2 trust-anchored storage checkpoints (deferred); operational key rotation                                                                                                                                        | High impact: writer key compromise equals full read/write on the entire fleet. **Operational**: rotate writer `identity_epoch` per RFC-0853 §12 (24h grace); consider HSM (Hardware Security Module) for writer key storage in a future Sync protocol release (post-v1; the exact version is deferred to a separate hardening roadmap). |
| 7   | **DoS via flood of `WalTailRequest` / `SegmentRequest`**           | A misbehaving peer or external attacker                                         | Bandwidth only                                                                                | Saturate writer's bandwidth or compute                                                              | Per-peer token bucket (100 req/s sustained, 500 burst; configurable) at Sync engine; platform-adapter-level rate limit at DOT                                                                                                                        | Adaptive rate-limiting adds 5-10% CPU. **Acceptable.**                                                                                                                                                                                                                                                                                  |
| 8   | **Long-tail replay after mission key rotation**                    | A peer that captured envelopes under the old `identity_epoch`                   | Storage of old envelopes; no new capability                                                   | Apply a stale envelope whose session keys happen to validate                                        | RFC-0853 §12 (rotation) does NOT reset the RFC-0853 §7 (replay protection) window; AAD binds to `mission_id` (not `identity_epoch`), so old envelopes validate against the new key only if `mission_id` is unchanged                                 | Residual: small replay window between rotation and observed rotation by all peers (24h grace). **Mitigation**: rotate `mission_id` (not just `identity_epoch`) on key compromise.                                                                                                                                                       |
| 9   | **Sybil attack creating a fake "primary" peer**                    | An attacker registering multiple "writer" identities                            | Mission stake per identity                                                                    | Trick readers into syncing from a malicious "writer"                                                | Reader is configured with a static `writer_node_id`; if a peer claims to be the writer but its `SyncNodeId` doesn't match, the reader rejects. Requires operator-supplied `writer_node_id` at mission start (see §Implicit Assumptions Audit row 19) | Residual: zero if `writer_node_id` is correctly configured. **Operator MUST supply the writer's `SyncNodeId` at mission init**, not rely on election.                                                                                                                                                                                   |
| 10  | **Snapshot corruption in transit**                                 | Bit-flip on the wire (natural or adversarial)                                   | Bandwidth to inject                                                                           | Force receiver to install a corrupted segment, breaking the database                                | CRC32 trailer (existing WAL convention) + segment_root hash cross-check (BLAKE3-256); on mismatch, receiver re-requests the segment and the writer re-sends                                                                                          | Residual: requires two consecutive bit-flips to defeat both CRC32 and BLAKE3-256. **Acceptable** (collision probability 2⁻²⁵⁶).                                                                                                                                                                                                         |
| 11  | **Compromise of OCrypt primitives**                                | An attacker with breakthrough cryptanalysis                                     | Years of research + compute                                                                   | Break ChaCha20-Poly1305 or BLAKE3                                                                   | Use only standardized, well-reviewed primitives (RFC-0853 §1 "Cryptographic Primitives"); BLAKE3-256 is finalist-equivalent                                                                                                                          | If a primitive breaks, all Sync traffic is exposed. **Accepted risk**: monitor NIST guidance; have a primitive-rotation RFC ready (to be added as F11 in the §Future Work list when needed).                                                                                                                                            |
| 12  | **Replay of old envelope against new mission key (key reuse bug)** | An attacker exploiting a derivation bug                                         | Discovery of a derivation bug                                                                 | Validate an old envelope under a new key                                                            | OCrypt's HKDF-BLAKE3 includes `mission_id` in AAD; if the implementation correctly includes `mission_id`, an old envelope will not validate. Code review + property tests (mission `0862h`)                                                          | Residual: zero if OCrypt is correctly implemented; high if a derivation bug exists. **Mitigation**: add a property test that any two `mission_id` values produce different AADs.                                                                                                                                                        |
| 13  | **Memory exhaustion via ReplayCache growth**                       | A peer that sends many unique envelopes                                         | Bandwidth                                                                                     | Force the receiver to fill memory                                                                   | Replay cache has a configurable max size (default 10K, evictable); `BTreeMap` eviction is deterministic and bounded                                                                                                                                  | Residual: per-peer OOM requires 10K unique envelopes, ~5MB. **Acceptable.**                                                                                                                                                                                                                                                             |
| 14  | **Bandwidth exhaustion via `SnapshotFragment` flood**              | A peer requesting many large segments                                           | Bandwidth                                                                                     | Saturate writer's outbound                                                                          | Per-peer rate limit + size cap per `SegmentResponse` (e.g., 100 MB) + total bandwidth cap per peer per minute                                                                                                                                        | Residual: small overhead. **Acceptable.**                                                                                                                                                                                                                                                                                               |
| 15  | **Reader accepts a malicious "official" snapshot**                 | A peer providing a snapshot that claims a higher `state_root` than the writer's | Engineering effort to craft a plausible fake                                                  | Reader installs a corrupted state                                                                   | Receiver verifies `segment_root` against the writer's published `SyncSummary`; `SyncSummary.hmac` binds the root to the writer's `transport_keys_root`                                                                                               | Residual: zero if the receiver cross-checks the summary. **Test required**: phase 2 sub-mission `0862c`.                                                                                                                                                                                                                                |
| 16  | **Merkle tree collision in `segment_root`**                        | Attacker who finds a BLAKE3 collision                                           | 2¹²⁸ compute (infeasible)                                                                     | Substitute a segment                                                                                | BLAKE3-256 has 128-bit security against collision                                                                                                                                                                                                    | Infeasible. **Acceptable.**                                                                                                                                                                                                                                                                                                             |
| 17  | **Monotonic counter rollback attack on LSN**                       | An attacker with kernel/VM access to the writer                                 | Root access to the writer host                                                                | Reset `current_lsn` to reuse a lower LSN, breaking monotonicity                                     | LSN counter is per-process; if the writer restarts, the WAL manager's `find_safe_truncation_lsn` ensures the counter only advances. Receivers track per-peer watermarks and reject LSN regression                                                    | Residual: requires host compromise. **Operational**: deploy the writer on an immutable infrastructure (e.g., containers with read-only root FS).                                                                                                                                                                                        |
| 18  | **Slashing-misbehavior false positive**                            | The protocol itself (not an attacker)                                           | N/A                                                                                           | Reader wrongly marks writer `Suspect` due to legitimate latency                                     | Heartbeat tolerance (`2 × heartbeat_interval` = 10s) + configurable jitter (0-2s) + retry before escalation                                                                                                                                          | Residual: false positive rate <1% under realistic network conditions. **Acceptable.**                                                                                                                                                                                                                                                   |
| 19  | **Natural partition (NOT an adversary attack)**                    | N/A — natural failure                                                           | N/A                                                                                           | Replica falls behind, then must reconcile on heal                                                   | Heartbeat detects partition; LSN-watermark probe; on heal, anti-entropy Merkle descent re-syncs missing segments                                                                                                                                     | Listed in §Security Considerations (operational risks), not §Adversary Analysis (out of threat model scope).                                                                                                                                                                                                                            |

**Trust model summary:**

- v1 single-leader: writer is **trusted by configuration**, not by election. Operator supplies `writer_node_id` at mission init.
- Readers are **untrusted by default** (they can lie about their LSN). The writer keeps no state about readers.
- Peers are **authenticated by mission key** (RFC-0853). They are not trusted to behave correctly — the protocol assumes Byzantine peers and detects misbehavior via heartbeat + LSN-watermark probes.
- The trust anchor is `GatewayAdvertisement.trust_root` from RFC-0851, bootstrapped via RFC-0851p-a Mode A or C. The `BootstrapOrchestrator` (RFC-0863 Phase 4, mission `0851p-a-base-bootstrap-orchestrator.md`) automates Mode A bootstrap: it loads the signed seed list, verifies `SeedListAuthority`, filters slashed seeds, sends `BOOTSTRAP_REQ` to bootstrap nodes, validates `BOOTSTRAP_RESP` signatures, computes peer-list intersection (80% Sybil defense), and populates `TransportDiscovery` with verified peers before sync begins.

## Compatibility

- **Backward compat with single-process `Database::open(dsn)`:** zero change. Sync is opt-in via a new constructor `Database::open_with_sync(dsn, SyncConfig)`.
- **Backward compat with the WAL format:** V2 is unchanged. New envelope payload discriminators (`0xA0–0xC2`) are within the 8-bit envelope payload discriminator space (256 values); they do not conflict with the RFC-0850 platform-type table (`0x0001`–`0x0015`) or the RFC-0852 GossipObjectType table (`0x0001`–`0x0008`).
- **Forward compat:** envelope version byte in the Sync header. v1 fixes `0x01`. A v1 reader rejects envelopes with version ≠ `0x01` (forward-incompatible); a v2 reader accepts v1 envelopes (backward-compatible). The version byte is part of the OCrypt AAD, so a v1 reader cannot be tricked into accepting a v2 envelope as v1.
- **Cross-implementation:** every operation maps to either a Stoolap WAL entry (already versioned) or a CipherOcto RFC-0850 envelope subtype (already versioned). Two independent implementations should produce the same wire bytes.
- **Build profile:** all Sync code MUST inherit Stoolap's release profile per `stoolap/Cargo.toml` (`codegen-units = 1`, `lto = true`, `overflow-checks = false`, `panic = "abort"`, `-C target-feature=-fma` via RUSTFLAGS). The DFP comment block at `Cargo.toml` documents this requirement (RFC-0104 §"Determinism Hazards").

## Test Vectors

Canonical test cases for verification:

- **Empty sync:** both nodes start with empty DB. Send/receive `SummaryRequest` → `SummaryResponse { summaries: [] }`. No segments. No WAL tail. Both nodes remain empty.
- **Single insert on writer:** writer commits 1 row. Reader receives `WalTailChunk { from_lsn: 1, to_lsn: 1, entries: [1 entry], is_last: true }`. Applies. Send `LsnAck { applied_lsn: 1 }`. Reader's BLAKE3-256 of `SELECT * FROM t` matches writer's.
- **Bulk insert:** writer commits 10K rows in one transaction. Reader receives one `WalTailChunk` with all 10K entries (assuming each entry is < MTU; otherwise fragmented by DOT). Applies in LSN order.
- **DDL:** writer creates a new table. Reader receives `CreateTable` WAL entry. Applies. Reader can now query the new table.
- **Snapshot catch-up:** writer's WAL retention window has passed (10K LSNs since last contact). Reader sends `SummaryRequest`. Writer returns `SummaryResponse` with all tables. Reader's segment_root matches but lsn_watermark is behind. Reader sends `WalTailRequest { from_lsn: reader.lsn_watermark + 1 }`. Writer returns the missing WAL entries.
- **Snapshot re-ship:** writer and reader diverged (e.g., writer's segment was deleted). Reader receives `SegmentNotFound`. Reader re-sends `SummaryRequest`. Writer regenerates the snapshot per-table via `MVCCEngine::create_snapshot_for_table` (per mission 0862c) and ships. Reader retries.
- **Auth failure:** reader sends `AuthChallenge` with wrong mission_id. Writer sends `AuthResponse` with `identity_epoch` from a different mission. Reader's signature verification fails. State machine transitions to `Terminated`.
- **Heartbeat timeout:** no `Heartbeat` from peer for 10s. State machine transitions `Streaming → Suspect`. After 5 reconnect attempts (~5 min), transitions `Reconnecting → Terminated`.
- **Rate limit exceeded:** peer sends >100 envelopes/s. Token bucket denies. Excess envelopes dropped. After 5s sustained, peer marked `Suspect`.
- **Cross-implementation determinism:** same input on Linux x86_64 and macOS arm64 with `RUSTFLAGS="-C target-feature=-fma"` produces byte-exact wire output.

## Alternatives Considered

| Approach                                                | Pros                                                                                                                                                                                       | Cons                                                                                                                                                                                    | Verdict                                                                                                    |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| **A. Event-driven (`DatabaseEvent` over DOT)**          | Smallest change; reuses `EventPublisher`                                                                                                                                                   | `TransactionCommited` event doesn't carry row data; reader can't reconstruct state                                                                                                      | **Rejected** — payload incomplete                                                                          |
| **B. WAL-tail streaming (`WALEntry` bytes over DOT)**   | Reuses existing V2 binary WAL; `replay_two_phase` is built-in recovery path; format is self-describing; idempotent (LSN-keyed); CRC32-verified                                             | Single-leader only (out of scope anyway); format-versioned (V2 stable)                                                                                                                  | **Recommended for v1**                                                                                     |
| **C. Approach C (`consensus::Operation` over DOT/DGP)** | Held in reserve for when the consensus/rollup layer is wired into the live engine (out of v1–v4 scope). Gossip-friendly (any node can hold an `Operation` and gossip it); format-versioned | Missing variants (no views/truncate/alter/vector ops); `consensus::Operation` not wired into the live `MVCCEngine`; `Operation::hash()` is a placeholder XOR; adds layer of indirection | **Held in reserve for when the consensus/rollup layer is wired into the live engine (out of v1–v4 scope)** |
| **D. Anti-entropy Merkle summary (per-table segments)** | Works for first-time sync; bounded by `O(log N)` Merkle descent; reuses DGP pattern; works with snapshot files                                                                             | Requires building a per-table segment Merkle tree that doesn't exist today; cross-references between tables (foreign keys, indexes) are not segment-local                               | **Recommended for v1 in combination with B** — for catch-up only                                           |
| **E. Native P2P (libp2p / Kademlia / gossipsub)**       | Battle-tested (Filecoin, IPFS, Ethereum devp2p)                                                                                                                                            | Bypasses the entire CipherOcto network stack; forces `tokio` as a dep on the fork; re-implements the multi-carrier abstraction that DOT already provides                                | **Rejected** by the user's "use the cipherocto network" requirement                                        |

**Recommended:** **B + D** in v1 (WAL-tail streaming for live replication; anti-entropy Merkle summary for first-time sync and partition healing). Extend to N nodes via DGP in Phase 3.

## Implementation Phases

### Phase 0 — Trait boundary (v1.1.0, must precede Phase 1)

- Create `octo-sync/` leaf workspace at `cipherocto/octo-sync/`, mirroring `octo-determin/` (excluded from the main cipherocto workspace via `workspace.exclude`)
- Define `DatabaseSyncAdapter` trait, `SyncError` enum, type aliases (8 methods, sync, `Send + Sync + 'static`; see §DatabaseSyncAdapter Trait)
- Define `MockAdapter` in `octo-sync/src/test_util.rs` for unit testing
- Define `WireError` and `From<SyncError> for WireError` mapping in `octo-sync/src/error.rs`
- Add `octo-sync` as a git dep in `crates/octo-network/Cargo.toml` and `stoolap/Cargo.toml` (both `branch = "next"`)
- Cipherocto sync engine (`0862-base`, `0862a–0862i`) consumes `A: DatabaseSyncAdapter` instead of calling Stoolap DB functions directly
- Stoolap fork adds `crates/sync-adapter/` with `StoolapAdapter` impl
- Verification: `cargo metadata --no-deps` on both projects shows no cycle; integration test runs against `MockAdapter`; 0862a WAL read uses `adapter.read_wal_range(from, to)` instead of `engine.wal_manager().replay_two_phase(...)` (per mission 0862a:101)

Phase 1–4 below are unchanged in scope; they are now implemented _on top of_ the trait boundary, not against Stoolap directly.

### Phase 1 — Core (MVE)

- Sync sub-protocol envelope types (`0xA0–0xC2`)
- Identity derivation (`SyncNodeId = BLAKE3(public_key || mission_id)`)
- OCrypt key derivation (`HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)`)
- WAL-tail streaming (Approach B) on NativeP2P
- Per-peer LSN watermark + `LsnAck`
- Heartbeat (5s) + `Suspect` after 10s
- Rate limit (100/s sustained, 500 burst)
- Mission-binding precondition (`RoleNotSyncCapable` if role ≠ `Replicator`/`Observer`)
- Two-node integration test (1h, no data drift). Verification: every table's `BLAKE3-256(SELECT * FROM table)` matches across both nodes (computed via `Database::query("SELECT BLAKE3_256(serialize_row(*)) FROM <each_table>")`). Tests also cover: dual restart, single restart, 30s/5min/1hr partition, schema add column, schema drop column, schema add table.

### Phase 2 — Catch-up via snapshot segments

- Anti-entropy Merkle summary exchange (Approach D)
- Anti-entropy Merkle summary (mission 0862b)
- `MVCCEngine::create_snapshot_for_table` integration for per-table segment generation (mission 0862c)
- `SegmentRequest` / `SegmentResponse` / `SegmentNotFound` envelopes
- LZ4 compression on segment payload
- Dual-crash recovery test
- 1M-row DB, sync in <60s

### Phase 3 — Multi-node gossip

- DGP `GossipObject` with `object_type = 0x0008 SnapshotFragment`
- N readers via gossip; any node can serve or receive
- DRS-based peer selection (RFC-0856)
- PoRelay trust scoring (RFC-0860)
- 5-node network, 1 writer, 4 readers, kill any node, verify convergence within 60s

### Phase 4 — Cross-carrier, N-node, mission-aware

- Multi-carrier propagation: same sync stream across NativeP2P + Webhook + one social adapter
- Per-mission key isolation (PRIVATE missions encrypted; PUBLIC missions in clear)
- Slashing for misbehaving sync peers (slash code TBD by maintainer decision — see the RFC-0860 entry in §Related RFCs for the conflict-flagging note)
- Interop test: two implementations (Rust + the eventual Cairo / Move ports) reach identical state
- F1 (multi-leader) and F8 (auto-failover) deferred to future missions; the `0862i` Raft-overlay mission is a Phase 4 future mission tied to F1

## Key Files to Modify

| File                                                                                                               | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `stoolap/Cargo.toml`                                                                                               | Add `tokio` as an **optional** dep behind a new feature `sync`. `blake3` and `lz4_flex` are already present (`:74, 111`).                                                                                                                                                                                                                                                                                                                                                                                          |
| `octo-sync/` (new standalone workspace)                                                                            | **NEW (v1.1.0):** A new leaf workspace at `cipherocto/octo-sync/`, modeled on the existing `octo-determin` pattern (`/home/mmacedoeu/_w/ai/cipherocto/determin/`). Contains the wire-protocol primitives (envelopes, Merkle tree, OCrypt sync context, ReplayCache, SegmentIndexer), the `DatabaseSyncAdapter` trait (see §DatabaseSyncAdapter Trait), the `SyncError` enum, and the `MockAdapter` test util. Excluded from the main cipherocto workspace via `workspace.exclude`.                                 |
| `crates/octo-network/Cargo.toml`                                                                                   | Depends on `octo-sync` via **git** (`octo-sync = { git = "https://github.com/CipherOcto/cipherocto", branch = "next" }`), NOT as a member crate. The `crates/octo-network/src/sync_bridge/` modules consume `octo_sync::DatabaseSyncAdapter` instead of calling Stoolap DB functions directly.                                                                                                                                                                                                                     |
| `stoolap/Cargo.toml`                                                                                               | Adds `octo-sync` as a git dep (same source as the cipherocto workspace). Adds a new `crates/sync-adapter/` sub-crate that implements `DatabaseSyncAdapter` for the Stoolap `MVCCEngine`.                                                                                                                                                                                                                                                                                                                           |
| `stoolap/src/api/database.rs`                                                                                      | New `Database::open_with_sync(dsn, SyncConfig)` constructor; re-export `SyncTransport` and `SyncConfig` when `sync` feature enabled.                                                                                                                                                                                                                                                                                                                                                                               |
| `stoolap/src/storage/mvcc/transaction.rs`                                                                          | Wrap `TransactionEngineOperations::record_commit(txn_id)` to capture LSN range and emit `WalTailChunk` to active readers.                                                                                                                                                                                                                                                                                                                                                                                          |
| `stoolap/src/storage/mvcc/engine.rs` (existing `create_snapshot` — whole-DB; used for diagnostic/manual snapshots) | No change (existing reference)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `stoolap/src/pubsub/event_bus.rs`                                                                                  | Add `DatabaseEvent::TransactionCommited` emission (currently defined but not emitted).                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `octo-sync/` (new standalone workspace at `cipherocto/octo-sync/`)                                                 | `src/{summary,stream,segment,keyring,state,adapter,error,types}.rs` + `src/test_util.rs` (MockAdapter). Wire-protocol primitives, `DatabaseSyncAdapter` trait (see §DatabaseSyncAdapter Trait), `SyncError` enum, type aliases. Excluded from the main cipherocto workspace via `workspace.exclude`.                                                                                                                                                                                                               |
| `rfcs/accepted/networking/0851-gateway-discovery-protocol.md`                                                      | Amend `GatewayAdvertisement.capabilities_root` to include a new `SyncCapable` bit. Bit position TBD by maintainer decision. The base 6 capability bits (Edge=0x0001, Relay=0x0002, Consensus=0x0004, Archive=0x0008, Stealth=0x0010, Translation=0x0020) per `RFC-0850:284-287` and `RFC-0851:210-213,558` are already allocated; the new bit must be at a higher position (e.g., 0x0040+ per the GDP extension pattern).                                                                                          |
| `rfcs/accepted/networking/0853-overlay-cryptography.md`                                                            | Add the new HKDF context `"sync:v1"` in §6 (Mission Cryptography), alongside the existing `ocrypt:mission:execution:v1` and related mission contexts.                                                                                                                                                                                                                                                                                                                                                              |
| `rfcs/accepted/networking/0855-mission-overlay-networks.md`                                                        | Add a new membership role `Replicator` to the 8-role list in §4.2 (Roles and Authorities). Requires updating the role constraints table, the dual-stake requirements table, and the role-flag bitmask.                                                                                                                                                                                                                                                                                                             |
| `rfcs/accepted/networking/0860-proof-of-relay.md`                                                                  | Add a new forwarding proof variant `SyncForwardingProof` and a slash reason code for `sync_peer_misbehavior`. Slash code TBD by maintainer decision. The code `0x0010` is already allocated to `FalseWitness` per `RFC-0850p-c:463`, `RFC-0850p-d:392`, `RFC-0850p-e:305`, and `RFC-0855p-b:963`. The code `0x0012` is allocated to `CrossPlatformWitnessCollusion` per `RFC-0855p-c §9b:507`. A new slash code (e.g., `0x0013` or higher per the `RFC-0850p-c §6` reserved range `0x0013-0xFFFF`) must be chosen. |
| `rfcs/draft/storage/0200-production-vector-sql-storage-v2.md`                                                      | Add a forward reference in §A "Replication Model" pointing at this RFC. Remove the "Recommendation: Start with Raft" sentence (replaced by a pointer to RFC-0862 for protocol details). **Also add the new method `MVCCEngine::create_snapshot_for_table(table_id, snapshot_dir) -> Result<()>` to the Stoolap fork API.** Atomic-rename semantics match `create_snapshot` (`engine.rs`, `engine.rs`). Update §Error Handling to specify that regeneration is per-table (not whole-DB).                            |

## Future Work

- **F1 — Multi-leader / active-active.** Investigate how to extend Sync with conflict resolution. Candidates: (a) per-row HLC + LWW, (b) move to a Raft/Paxos overlay (per `RFC-0200` body section,), (c) restricted to specific table groups. **Note**: `Replicator` is a v1 role (immediate change to RFC-0855 §4.2).
- **F2 — Trust-anchored storage checkpoint.** Mirror the RFC-0851p-a §6 Sybil-Eclipse Defense "genesis checkpoint from CipherOcto website" pattern (referenced in the §5 Mode C Invite Link / §6 Sybil-Eclipse Defense table) for _storage_ checkpoints. Without this, a brand-new node must trust the first peer it meets.
- **F3 — Proof-of-sync.** Use RFC-0859 (PCE) to attach a ZK proof of state equivalence to a `SnapshotResponse`. Useful for "I just received a snapshot, here is the proof it matches the published state root." Requires STWO integration.
- **F4 — ZK proof of state equivalence.** A zero-knowledge proof that two Stoolap states are equivalent. Composes with the existing `HexaryProof` and the L2 rollup module.
- **F5 — Cairo/Move port of the Sync protocol.** The Cairo programs in the **stoolap fork's `cairo/`** directory (`hexary_verify.cairo`, `merkle_batch.cairo`, `state_transition.cairo`) already exist; port the Sync protocol to a Cairo implementation and test interop. (Note: `cipherocto/cairo/` does **not** exist; F5 was originally misreferenced.)
- **F6 — Sync on a public network.** Investigate bandwidth, cost, and Sybil-resistance implications of running Sync over a high-cost public carrier (e.g., SMS, voice).
- **F7 — Cross-`Database` flavor sync.** Investigate whether Sync can be extended to other forks of Stoolap (e.g., a future PostgreSQL-compat mode).
- **F8 — Writer election / auto-failover.** v1 has no failover (operator must reconfigure `writer_node_id` on reader). F8 adds automatic failover via the `DomainCoordinator` handover protocol (RFC-0855p-c).
- **F9 — Schema migration protocol.** v1 aborts on schema-version mismatch. F9 specifies a coordinated migration protocol (e.g., reader rejects write that introduces a new column not in reader's schema; operator must run a separate migration tool first).
- **F10 — Reed-Solomon erasure coding for first-time sync.** RFC-0742 already specifies Reed-Solomon for data availability. F10 investigates whether RS chunks across multiple peers can speed up first-time snapshot sync (e.g., 10 peers each hold 1/10 of the encoded data, reader fetches 6-of-10 to reconstruct). **v1 uses per-segment download only.**
- **F11 — Bootstrap-orchestrated peer discovery for sync.** The `stoolap-node` currently accepts `--peer` CLI args for manual peer configuration. F11 wires the RFC-0863 `BootstrapOrchestrator` (mission `0851p-a-base-bootstrap-orchestrator.md`) into the sync startup path so that nodes discover peers via the RFC-0851p-a Mode A bootstrap protocol (seed list → BOOTSTRAP_REQ → peer-list intersection → `TransportDiscovery` cache). This eliminates the need for operators to manually specify peer addresses. The `--peer` path remains as a development/testing shortcut. Deadline: pre-public-launch (bootstrap is a prerequisite for production sync).

## Rationale

Why this approach over alternatives?

- **Why not "roll your own" replication (e.g., `raft-rs`)?** The user explicitly requested the CipherOcto network as the transport. Off-the-shelf Raft crates force async I/O on the entire fork user base; the fork is currently synchronous with no `tokio` dependency. The CipherOcto stack already provides multi-carrier propagation, mission-scoped key isolation, and proof-of-relay trust scoring that no off-the-shelf library provides.
- **Why Approach B (WAL-tail streaming)?** The WAL is already the source of truth. The V2 binary format is self-describing (magic "WALE", 32-byte header with magic/version/flags/header_size/LSN/previous_lsn/entry_size/reserved, CRC32 trailer). `WALManager::replay_two_phase` is the built-in recovery path. This is the same pattern as PostgreSQL logical replication, MySQL binlog replication, and SQLite session extension; the binary log is the source of truth. Idempotency comes for free (LSN-keyed). CRC32 verification is built-in. This is **the most robust extension of existing fork primitives**.
- **Why Approach D (anti-entropy Merkle summary) for catch-up?** The DGP `GossipStateSummary` pattern in `RFC-0852 §7` is the canonical mechanism for partition healing. Adapting it to per-table segments gives `O(log N)` descent to find divergent segments. This is **the most natural extension of the overlay protocol to application storage**.
- **Why v1 single-leader?** The user requested two-node sync. Quorum (Raft, Paxos) is for 3+ nodes where majority agreement matters. For two nodes, a single-writer + N-readers with deterministic LSN ordering is sufficient and simpler. F1 (multi-leader) and the `0862i` Raft-overlay mission are deferred to Phase 4.
- **Why per-peer state machine with 7 states (not 8 like `CoordinatorLifecycle`)?** Sync does not exercise the `Handover` state (a coordinator-only state per RFC-0855p-b). v1 has no auto-failover; the writer is statically designated. The 7-state machine is **the minimal state set that satisfies v1 requirements** without introducing RFC-0855p-b states that v1 doesn't use.

## Related Use Cases

- [Use Case: Two-Node Data Synchronization for the Stoolap Fork via the CipherOcto Network](../../docs/use-cases/stoolap-data-sync-via-cipherocto-network.md) (v1.8, post 9-round adversarial review)
- [Use Case: DOT Network Bootstrap](../../docs/use-cases/dot-network-bootstrap.md) — the closest existing "first network operation" use case
- [Use Case: Stoolap-Only Persistence for Quota Router](../../docs/use-cases/stoolap-only-persistence.md) — single-node Stoolap usage
- [Use Case: Verifiable Agent Memory Layer](../../docs/use-cases/verifiable-agent-memory-layer.md)
- [Use Case: Data Marketplace](../../docs/use-cases/data-marketplace.md)

## Related Research

- [Research: Two-Node Data Synchronization for the Stoolap Fork via the CipherOcto Network](../../docs/research/stoolap-data-sync-via-cipherocto-network.md) (v2.0, 968 lines, post 11-round adversarial review) — the underlying feasibility study
- [Research: Stoolap Integration with AI Quota Marketplace](../../docs/research/stoolap-integration-research.md) — the immediate downstream consumer
- [Research: Reversing the Stoolap → CipherOcto Dependency: Avoiding Circular Dependencies](../../docs/research/stoolap-dep-on-cipherocto-circular-avoidance.md) — Phase 1 of the dep-cycle-break research (extracts the `octo-sync` leaf workspace)
- [Research: `octo-sync` DatabaseSyncAdapter Trait](../../docs/research/octo-sync-database-adapter-trait.md) — Phase 2 of the dep-cycle-break research (the trait boundary)

## DatabaseSyncAdapter Trait (v1.1.0)

The cipherocto sync engine does not call Stoolap DB functions directly. Instead, it consumes a trait `DatabaseSyncAdapter` defined in the `octo-sync` leaf workspace. The Stoolap fork provides a `StoolapAdapter` impl; the cipherocto sync engine is generic over `A: DatabaseSyncAdapter`. This trait replaces the original §Key Files to Modify line for `crates/octo-network/Cargo.toml` (which previously described an `octo-sync` member crate) and prevents a Cargo workspace cycle.

### Architecture

```
                octo-sync (leaf workspace, excluded from main cipherocto workspace)
                ├── wire primitives (envelopes, Merkle tree, OCrypt sync context,
                │                    ReplayCache, SegmentIndexer)
                ├── DatabaseSyncAdapter trait
                ├── SyncError enum (15 variants)
                └── MockAdapter test util
                       ▲                  ▲
                       │ trait bound      │ impl
                       │                  │
              cipherocto workspace        stoolap fork
              crates/octo-network/        crates/sync-adapter/
              (consumer: bridge)          (provider: StoolapAdapter)
```

### Trait Surface

```rust
// octo-sync/src/types.rs

/// A hole in a served WAL range: the LSNs the writer cannot serve.
///
/// The extent is `None` when it is not known: the log stopped being readable,
/// and the reader has to find out where it starts again.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalGap {
    /// The first LSN of the hole.
    pub from_lsn: Lsn,
    /// The last LSN of the hole, when it is known.
    pub to_lsn: Option<Lsn>,
    /// Why the hole is there.
    pub reason: String,
}

/// The entries served for a WAL range, and the holes in it.
///
/// The entries and the gaps travel together: a peer that receives the entries
/// without the gaps cannot tell a short range from a whole one.
///
/// See RFC-0978 §The requirements, R10.
#[derive(Clone, Debug, Default)]
pub struct WalRange {
    /// The writer the entries belong to.
    ///
    /// The reading side does not parse the entries, so without the epoch
    /// beside them it cannot name the number space it is holding.
    pub writer_epoch: u64,
    /// The entries, in the writer's order.
    pub entries: Vec<Vec<u8>>,
    /// The holes in the range.
    pub gaps: Vec<WalGap>,
}

/// What a batch apply that applied every entry of the batch did.
///
/// See RFC-0978 §The requirements, R11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchApplyOutcome {
    /// How many entries of the batch were applied.
    pub applied: u32,
}

/// Why a batch apply stopped where it did.
///
/// A partial apply has to be detectable: a reader that applied two entries of
/// three and then said nothing is a reader whose state nobody can reason
/// about.
///
/// See RFC-0978 §The requirements, R11.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchApplyFailure {
    /// How many entries were applied before the failure.
    pub applied: u32,
    /// The index, within the batch, of the entry that failed.
    pub failed_at: u32,
    /// Why it failed.
    pub error: SyncError,
}
```

```rust
// octo-sync/src/adapter.rs
use crate::error::SyncError;
use crate::snapshot::SnapshotSegment;
use crate::types::{
    BatchApplyFailure, BatchApplyOutcome, Lsn, MissionId, NodeId, SegmentIndex, TableId,
    ServedRange,
    WalRange,
};

/// See §DatabaseSyncAdapter Trait (v1.1.0) above for the full design rationale.
pub trait DatabaseSyncAdapter: Send + Sync + 'static {
    // ── A. WAL-tail streaming (RFC-0862 §4.3.3) ──────────────────────
    /// Read the WAL entries of a **named writer**, and the writer they
    /// belong to.
    ///
    /// The reading side does not parse the entries, so without the epoch
    /// beside them it cannot name the number space it is holding.
    ///
    /// The writer is named by the caller, because the serving side is not
    /// always the writer: a node that holds another writer's entries serves
    /// them under that writer's epoch, in that writer's number space. A
    /// range that spans two writers has no single epoch, and it is refused
    /// rather than served under one of the two.
    ///
    /// An epoch of zero means "the writer you are" — the serving side's own
    /// writer. Zero is never a writer's epoch, so it is free to carry that
    /// meaning.
    ///
    /// See RFC-0978 §The requirements, R14, R17 and R19.
    fn read_wal_range(&self, writer_epoch: WriterEpoch, from_lsn: Lsn, to_lsn: Lsn)
        -> Result<ServedRange, SyncError>;

    /// Read the WAL entries of a **named writer** AND the holes in it.
    ///
    /// The serving side is half the contract: a reader that loses an entry on
    /// the way out is as lossy as one that loses it on the way in. A hole in
    /// the log MUST be reported as a hole, not skipped.
    ///
    /// The range is read by writer, and so are the holes: they are in the
    /// named writer's number space, because that is the space the range is
    /// in.
    ///
    /// See RFC-0978 §The requirements, R10, R12 and R14.
    fn read_wal_range_with_gaps(&self, writer_epoch: WriterEpoch, from_lsn: Lsn, to_lsn: Lsn)
        -> Result<WalRange, SyncError>;

    fn current_lsn(&self) -> Result<Lsn, SyncError>;

    /// Apply a single WAL entry to the database.
    ///
    /// # Durability (MUST)
    /// MUST persist the entry to the write-ahead log. After this call returns,
    /// the entry MUST be readable via `read_wal_range(entry.lsn, entry.lsn)`.
    /// Required for chain relay topologies (§Chain Relay).
    ///
    /// # LSN Advancement (MUST)
    /// MUST advance `current_lsn()` if the entry's LSN exceeds the current value.
    /// The LSN counter must remain monotonic (never decrease).
    ///
    /// # Idempotency (MUST)
    /// MUST be idempotent: replaying the same entry twice is a no-op.
    /// MUST NOT advance the LSN counter on replay of an already-applied entry.
    fn apply_wal_entry(&self, entry: &[u8]) -> Result<(), SyncError>;

    /// Apply a **batch** of WAL entries, in the order they are given.
    ///
    /// # Atomicity (MUST)
    /// A batch MUST be applied all-or-nothing, or the applied prefix MUST end
    /// exactly at the first failure and the reader's watermark MUST sit at
    /// that boundary. The watermark sits AT the boundary and not above it: the
    /// entry that failed was not applied, so the reader does not hold it.
    ///
    /// # Detectability (MUST)
    /// A partial apply MUST be detectable. `Ok` means every entry was
    /// applied; `Err` carries the count that was applied, the index of the
    /// entry that failed, and the failure itself.
    ///
    /// See RFC-0978 §The requirements, R11.
    fn apply_wal_entries(&self, entries: &[Vec<u8>])
        -> Result<BatchApplyOutcome, BatchApplyFailure>;

    /// Apply a WAL entry that arrived **from a peer**.
    ///
    /// The peer is part of the apply: the reader's window is keyed by the
    /// writer's epoch **and** the peer that established it. An entry for an
    /// epoch another peer established is refused, unless it carries the same
    /// content as one already applied for that epoch — which is a relay of
    /// the same writer's entries.
    ///
    /// The default implementation refuses. An adapter that cannot bind an
    /// epoch to a peer must say so.
    ///
    /// See RFC-0978 §The requirements, R24.
    fn apply_wal_entry_from(&self, _peer: &SyncPeerId, _entry: &[u8])
        -> Result<(), SyncError> {
        Err(SyncError::PeerBindingUnsupported {
            reason: "this adapter cannot bind a writer's epoch to the peer that established it"
                .to_string(),
        })
    }

    /// Apply a **batch** of WAL entries that arrived **from a peer**.
    ///
    /// It is the batch's counterpart of `apply_wal_entry_from`.
    ///
    /// See RFC-0978 §The requirements, R11 and R24.
    fn apply_wal_entries_from(&self, _peer: &SyncPeerId, _entries: &[Vec<u8>])
        -> Result<BatchApplyOutcome, BatchApplyFailure> {
        Err(BatchApplyFailure {
            applied: 0,
            failed_at: 0,
            error: SyncError::PeerBindingUnsupported {
                reason: "this adapter cannot bind a writer's epoch to the peer that established it"
                    .to_string(),
            },
        })
    }

    /// Set the key the adapter authenticates the entries it serves and the
    /// entries it applies with.
    ///
    /// The key is the **transport's session key** — this tree's mission
    /// `transport_key`, derived from the mission root key.
    ///
    /// # Coverage (MUST)
    /// The check covers the entry's **header** as well as its payload. The
    /// header holds the flags that select the parse and the LSN that orders
    /// the entry, so a check over the payload alone leaves both free to be
    /// changed without detection.
    ///
    /// # Cryptographic (MUST)
    /// The check is a keyed MAC, not a bare CRC: a CRC is a corruption
    /// detector, and a peer that wants to change the header computes a valid
    /// CRC over the changed bytes as easily as over the original ones.
    ///
    /// # No key means no apply (MUST)
    /// An adapter that holds no key **cannot verify** an entry, and an
    /// adapter that cannot verify must **refuse** rather than accept.
    ///
    /// See RFC-0978 §The requirements, R15.
    fn set_integrity_key(&self, key: [u8; 32]) -> Result<(), SyncError>;

    // ── B. Anti-entropy Merkle summary (RFC-0862 §4.3.4) ─────────────
    fn read_snapshot_segment(&self, table_id: TableId, segment_index: SegmentIndex)
        -> Result<Option<SnapshotSegment>, SyncError>;
    fn write_snapshot_segment(&self, table_id: TableId, segment_index: SegmentIndex, payload: &[u8])
        -> Result<(), SyncError>;
    fn regenerate_snapshot(&self, table_id: TableId) -> Result<u32, SyncError>;

    // ── C. LSN model and backpressure (RFC-0862 §4.3.2) ──────────────
    fn set_paused(&self, paused: bool) -> Result<(), SyncError> { Ok(()) }

    // ── E. The reader's statement of what it holds (RFC-0978 R17) ────
    fn held_writer_state(&self, writer_epoch: WriterEpoch)
        -> Result<Option<WriterState>, SyncError>;

    /// Whether the hold this reader keeps of a writer is **unbroken**.
    ///
    /// `held_writer_state` answers two things at once: whether the hold is
    /// contiguous, and whether the run's opening was attested. The second is
    /// not a statement about the reader's state, and nothing in the tree
    /// attests an opening, so a caught-up unbroken reader reports
    /// `holds_state == false` — and a caller that read it as a torn state
    /// would degrade every ordinary node. This method asks only the first
    /// question. `Ok(None)` means the reader holds nothing of that writer;
    /// the default **refuses**, so an adapter that cannot answer does not let
    /// a caller read an unanswered question as a clean hold.
    fn held_writer_is_contiguous(&self, writer_epoch: WriterEpoch)
        -> Result<Option<bool>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose the hold's contiguity".into(),
        })
    }

    /// The node's **own** writer: the epoch it writes under, and its watermark
    /// in its own number space.
    ///
    /// `Ok(None)` means this node is not a writer. The default **refuses**, so
    /// an unanswered question is never read as "not a writer".
    fn own_writer(&self) -> Result<Option<OwnWriter>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose its own writer".to_string(),
        })
    }

    /// The writers this node holds something of, and what it holds of each.
    ///
    /// A node that relays another writer's entries holds that writer as well
    /// as its own, and a peer that has to ask it for the other writer's
    /// entries needs to know that it is there.
    ///
    /// The node's **own** writer is in the claim: the node holds its own
    /// writer's entries by writing them, and a node that held nothing would
    /// say so by holding nothing — which is a reader's answer, and not a
    /// writer's.
    ///
    /// See RFC-0978 §The requirements, R14 and R17.
    fn held_writers(&self) -> Result<Vec<WriterState>, SyncError>;

    // ── D. Identity, key hierarchy, and trust (RFC-0862 §4.3.1) ──────
    fn mission_id(&self) -> Result<MissionId, SyncError>;
    fn node_id(&self) -> Result<NodeId, SyncError>;

    // ── E. The reader's own state, the snapshot install, and the run's
    //    opening (RFC-0978 R13, R17, R23) ────────────────────────────

    /// The row the reader holds under a key, and where it came from.
    fn reader_row(&self, _table_id: TableId, _key_values: &[RowValue])
        -> Result<Option<ReaderRow>, SyncError> {
        Err(SyncError::ReaderStateUnavailable {
            reason: "this adapter does not expose a reader-state read".to_string(),
        })
    }

    /// Install a snapshot into this reader, at the cut the segments share.
    fn install_snapshot(&self, _set: &SnapshotSet) -> Result<SnapshotInstallOutcome, SyncError> {
        Err(SyncError::SnapshotInstallUnsupported {
            reason: "this adapter does not install snapshots into a live reader".to_string(),
        })
    }

    /// Take the **attested opening** of a writer's run: the point the
    /// writer published for that epoch.
    fn note_writer_start(&self, _writer_epoch: WriterEpoch, _start: u64) -> Result<(), SyncError> {
        Err(SyncError::WriterStartUnsupported {
            reason: "this adapter does not take an attested opening for a run".to_string(),
        })
    }
}
```

**21 methods total: 13 required, 8 with defaults.** Seven RFC-0862 ops + 1 RFC-0978 writer-LSN accessor + 1 RFC-0978 batch apply + 1 RFC-0978 integrity key + 1 RFC-0978 held-writers claim + 1 RFC-0978 reader-state read + 1 RFC-0978 snapshot install + 1 RFC-0978 attested opening + 2 RFC-0978 peer-aware applies + 1 RFC-0977 contiguity read + 1 RFC-0978 own-writer statement + 1 backpressure + 2 auxiliary. Of those, eight carry a default: `set_paused` is a **no-op** (databases that don't support writer-side pause ignore the call; the cipherocto sync engine falls back to per-peer rate-limiting), and the other seven — `apply_wal_entry_from`, `apply_wal_entries_from`, `reader_row`, `install_snapshot`, `note_writer_start`, `held_writer_is_contiguous` and `own_writer` — **refuse**. A refusal is the point: an adapter that cannot answer must say so rather than let a caller read an unanswered question as a clean one, and an added method with a refusing default never breaks an adapter that has not caught up. **The other 13 are required.**

`reader_row` is the substrate's half of RFC-0978 R17. A reader that cannot say what it holds under a key cannot be told that it is complete, and the claim it makes is about the writer's state.

`install_snapshot` is the substrate's half of RFC-0978 R13. The segments arrive as bytes, and the cut they share is the watermark the reader holds afterwards.

`note_writer_start` is the substrate's half of RFC-0978 R23. A writer's log is truncated: it cannot serve the entries it no longer holds, and a reader that opened its run at the first key it received would then claim the writer's whole state at that key. The writer publishes where its run starts, and the reader opens its run there. The method has a default that **refuses**: an adapter that cannot be told where a run starts must say so rather than open the run somewhere of its own.

`read_wal_range_with_gaps` is the serving side's half of RFC-0978's contract. `read_wal_range` returns the entries of a range and says nothing about the range's completeness, so a peer that receives a short range cannot tell a short range from a whole one — and the entry the writer could not read is lost without anyone knowing it was lost. The two methods differ only in what they say about the holes: `read_wal_range` is the plain read, and it is kept because the range's bytes are what a peer applies.

`apply_wal_entries` is the substrate's half of RFC-0978 R11. The single-entry path cannot say what a **batch** did: a peer that sends three entries and gets an error back cannot tell whether the reader holds none of them, the first, or the first two. The reader's state is then a matter of interpretation, and the interpretation can be wrong in the reader's favour. The batch method answers it in the return type — `Ok` says every entry was applied, `Err` says how many were, which one failed, and why — and it fixes where the batch **stops**: the prefix ends exactly at the first failure, so the entry after the failure is not applied and the reader's watermark sits at the boundary rather than above it.

`set_integrity_key` is the substrate's half of RFC-0978 R15. The single-entry path cannot say whether an entry is **the entry the writer sent**: the transport's envelope protects the bytes in transit, but the entry's own header — the flags that select the parse and the LSN that orders it — is the sender's to choose, and the reader is the one that acts on it. The trait now carries the key the entries are authenticated with, and the substrate verifies the check before it applies the entry. A reader that holds no key cannot verify, and a reader that cannot verify must refuse rather than accept.

**The transport does not parse the entry's bytes.** It used to read the entry's CRC32 trailer itself and skip the entries whose checksum did not match. That check belonged to the substrate all along: the substrate is where the entry's format is known, and the substrate's own decode already checks the CRC over the header and the payload. A CRC the transport computed says less about a changed header than the substrate's keyed check does, and a corrupted entry is now **refused** — the applied prefix ends exactly at the failure — rather than skipped.

`held_writer_state` is the substrate's half of RFC-0978 R17. A reader that cannot say which writer LSN it holds cannot be told "you are behind" and cannot be told "you are complete" — and a peer that takes such a reader's silence for completeness believes a state the reader does not have. The answer says two things that are not the same thing: the last **contiguous** writer LSN applied (the cut the reader can honestly claim — it does not advance over a hole), and whether the reader holds the writer's **state** or only a **cut** of it (a reader that applied an entry past a hole holds a torn state — the cut below the hole, plus a fragment above it). `None` means the reader holds nothing of that writer at all, which is a different statement from holding a cut of it. See RFC-0978 §The requirements, R10 and R17.

### Why sync (not async)?

The cipherocto convention is `Send + Sync` on the trait itself (4 of 4 existing traits: `PlatformAdapter`, `CoordinatorAdmin`, `Witness`, `BINDHook`). Compute/state traits (`Witness`, `BINDHook`) are sync; transport traits (`PlatformAdapter`, `CoordinatorAdmin`) are async. Database operations are local disk I/O, not network I/O — they sit on the compute/state side. The cipherocto async runtime (`tokio`) wraps every trait call at the boundary via `tokio::task::spawn_blocking` (matching the existing pattern at mission 0862a:101 for the WAL read, which after v1.1.0.d will become `adapter.read_wal_range(from, to)` instead of `engine.wal_manager().replay_two_phase(...)`). Implementations stay `std`-only; the Stoolap fork does not need a `tokio` runtime.

The `+ 'static` bound allows the trait object to be stored in `Box<dyn DatabaseSyncAdapter + 'static>` and to satisfy `'static` requirements of the cipherocto async runtime. None of the 4 existing cipherocto adapter traits have this bound; it is a new addition justified by the trait-object storage pattern. The Stoolap implementer wraps `MVCCEngine` in `Arc<parking_lot::Mutex<MVCCEngine>>` to satisfy all three bounds.

### Type aliases

```rust
// octo-sync/src/types.rs
pub type Lsn = u64;                  // WAL Logical Sequence Number (monotonic per writer)
pub type MissionId = [u8; 32];       // per RFC-0853 MissionKeyHierarchy
pub type NodeId = [u8; 32];         // SyncNodeId = BLAKE3(public_key || mission_id)
pub type TableId = u32;              // Database table identifier
pub type SegmentIndex = u32;         // Ordinal position of a snapshot segment
pub type WriterEpoch = u64;          // the number space a writer's LSNs live in

/// What the reader holds of one writer.
pub struct WriterState {
    pub writer_epoch: WriterEpoch,
    pub held_lsn: Lsn,      // the last *contiguous* writer LSN applied
    pub holds_state: bool,  // whether the writer's *state* is held at that cut
}

/// A value of a key's column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
}

/// Who wrote the row the reader holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOrigin {
    Local,   // this node wrote it
    Peer,    // a peer wrote it
}

/// The row the reader holds under a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderRow {
    pub values: Vec<RowValue>,
    pub origin: RowOrigin,
    pub writer_epoch: WriterEpoch,
    pub ordering_key: u64,
    pub deleted: bool,
}

/// One segment of a snapshot set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotSetSegment {
    pub table_id: TableId,
    pub segment_index: SegmentIndex,
    pub payload: Vec<u8>,
}

/// The segments of a snapshot, and the cut they share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotSet {
    pub segments: Vec<SnapshotSetSegment>,
    pub cut: Lsn,
    pub writer_epoch: WriterEpoch,
}

/// What a snapshot installation did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotInstallOutcome {
    pub tables: Vec<TableId>,
    pub rows: u64,
    pub cut: Lsn,
}
```

### Error Model

The trait returns `Result<T, SyncError>`. `SyncError` is an **internal** error enum (23 variants) used by `DatabaseSyncAdapter` implementers. The cipherocto sync engine maps `SyncError` to the wire-level error codes defined in §Error Handling (10 codes) via `impl From<SyncError> for WireError` in `octo-sync/src/error.rs`. **Note:** the mapping is many-to-one: the internal variants collapse into a subset of the wire codes because the wire codes also cover errors that originate outside the database adapter (envelope validation, DDL, schema drift, heartbeat timeout, role checks, etc.).

| `SyncError` variant                                        | Wire code                  | Notes                                                                                                                 |
| ---------------------------------------------------------- | -------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `LsnRegression { expected, actual }`                       | `E_SYNC_LSN_REGRESSION`    |                                                                                                                       |
| `InvalidLsnRange { from, to }`                             | `E_SYNC_LSN_REGRESSION`    | adapter-side LSN range check (distinct from wire-side `LsnRegression` which fires when an out-of-order entry arrives) |
| `UnknownPeer(SyncPeerId)`                                  | `E_SYNC_AUTH_FAIL`         | adapter has no record of this peer                                                                                    |
| `AllCarriersFailed`                                        | `E_SYNC_RATE_LIMIT`        | all transport carriers failed                                                                                         |
| `UnknownEnvelopeSubtype(u8)`                               | `E_SYNC_AUTH_FAIL`         | unknown envelope subtype = corrupt/forged envelope                                                                    |
| `DecryptionFailed`                                         | `E_SYNC_AUTH_FAIL`         | AEAD failure                                                                                                          |
| `SegmentNotFound { table_id, segment_index, regenerated }` | `E_SYNC_SEGMENT_NOT_FOUND` |                                                                                                                       |
| `UnknownCarrier(String)`                                   | `E_SYNC_AUTH_FAIL`         | no such carrier in the adapter's config                                                                               |
| `BackendNotReady(String)`                                  | `E_SYNC_RATE_LIMIT`        | backpressure signal (DB shutting down, apply queue full)                                                              |
| `WalAppendFail { reason }`                                 | `E_SYNC_WAL_APPEND_FAIL`   | the adapter refused the entry — added in v1.4.0                                                                       |
| `SchemaDrift { table, reason }`                            | `E_SYNC_SCHEMA_DRIFT`      | the reader's schema does not match the entry's — added in v1.4.0                                                      |
| `AuthorityInvalid { table, reason }`                       | `E_SYNC_AUTH_FAIL`         | the row's authority did not verify — the revoker's signature or the row's content address — added in v1.7.0           |
| `Equivocation { writer_epoch, writer_lsn }`                | `E_SYNC_EQUIVOCATION`      | the peer contradicted itself about one place in its own log — added in v1.11.0                                        |
| `ReaderStateUnavailable { reason }`                        | `E_SYNC_RATE_LIMIT`        | the adapter cannot answer the reader-state read — added in v1.16.0                                                    |
| `SnapshotInstallUnsupported { reason }`                    | `E_SYNC_RATE_LIMIT`        | the adapter cannot install a snapshot — added in v1.16.0                                                              |
| `WriterStartUnsupported { reason }`                        | `E_SYNC_RATE_LIMIT`        | the adapter cannot take an attested opening of a run — added in v1.16.0                                               |
| `EntryInapplicable { reason }`                             | `E_SYNC_WAL_APPEND_FAIL`   | the entry can never be applied: it names a row the reader does not hold and may not hold — added in v1.16.0           |
| `EntryUnverifiable { reason }`                             | `E_SYNC_WAL_APPEND_FAIL`   | the entry cannot be verified: the reader no longer holds the identity of that position — added in v1.17.0             |
| `PeerBindingUnsupported { reason }`                        | `E_SYNC_RATE_LIMIT`        | the adapter cannot bind a writer's epoch to the peer that established it — added in v1.18.0                           |
| `EntryFromAnotherPeer { reason }`                          | `E_SYNC_AUTH_FAIL`         | the entry's epoch was established by another peer — added in v1.18.0                                                  |

Wire codes that originate **outside** the adapter (and thus have no `SyncError` variant): `E_SYNC_SEGMENT_CORRUPTION` (BLAKE3/CRC32 mismatch — fired by the envelope validator), `E_SYNC_HEARTBEAT_TIMEOUT` (liveness — fired by the heartbeat scheduler), `E_SYNC_ROLE_NOT_SYNC_CAPABLE` (mission role check — fired before adapter is even called).

> **Correction, v1.4.0.** This section used to say that `E_SYNC_WAL_APPEND_FAIL` and
> `E_SYNC_SCHEMA_DRIFT` originate outside the adapter and have no `SyncError`
> variant. That was wrong in a way that mattered: the **engine** is inside the
> adapter, and the engine's error has no route to the wire except through the
> adapter's error type. So those two codes — the two RFC-0862 §Error Handling
> names for exactly the failures this tree's replication guarantee rests on —
> **could not be produced at all**. The engine could reject a WAL entry and the
> peer would be told `E_SYNC_RATE_LIMIT`, i.e. "slow down and retry", for a
> failure that will never resolve.
>
> The adapter now has a variant for each, so the codes are reachable. The
> substrate's own refusal is what produces them — see RFC-0978 §The
> requirements, R9.
>
> **Correction, v1.6.0.** The v1.4.0 correction gave this tree the two variants,
> and it said the substrate's adapter would map onto them "once the dependency
> follows". The dependency now follows: the fork's pin on this repository moved to
> the current `next`, and the substrate's adapter maps its refusals onto these
> codes **exactly** — a schema drift reaches `E_SYNC_SCHEMA_DRIFT`, a failed WAL
> append reaches `E_SYNC_WAL_APPEND_FAIL`, and an ordering regression reaches
> `E_SYNC_LSN_REGRESSION`. Until now every refusal was reported as
> `E_SYNC_RATE_LIMIT`, i.e. "slow down and retry", for failures that do not resolve
> by retrying.
>
> The engine's **state** is still the backpressure signal, and deliberately so: a
> closed engine is not a refusal, and the retry can succeed once it is open again.

> **Correction, v1.7.0.** A relayed row carries an **authority**: the revoker's
> signature, and the row's content address. When that authority does not
> verify, the row is a forgery or a corruption, and the peer must be told so
> in the words the wire already has. `E_SYNC_AUTH_FAIL` names exactly that —
> a signature that does not hold — and its recovery (terminate the session,
> emit `AuthFailed`, slash-tally the peer) is the right one, because a retry
> of a forged row fails the same way. So `SyncError` gains
> `AuthorityInvalid { table, reason }` and maps onto it.
>
> **No new wire code was needed and no code value changed.** The cause was one
> the code already covered; what was missing was the route to it. The
> substrate's adapter produces it — see RFC-0978 §The requirements, R18.

### Cargo dep graph (v1.1.0)

```toml
# cipherocto/crates/octo-network/Cargo.toml
[dependencies]
octo-sync = { git = "https://github.com/CipherOcto/cipherocto", branch = "next" }

# stoolap fork/Cargo.toml
[dependencies]
octo-determin = { git = "https://github.com/CipherOcto/cipherocto", branch = "next" }
octo-sync     = { git = "https://github.com/CipherOcto/cipherocto", branch = "next" }
```

The trait is not a Cargo dep — it is a trait bound. The workspace graph becomes:

- `octo-sync` (leaf workspace, excluded from both projects)
- `cipherocto` (workspace) → `octo-network` (member) → `octo-sync` (git dep) → (no further cipherocto deps)
- `stoolap` fork (single-package) → `octo-sync` (git dep) → (no further cipherocto deps)

**No cycle.** The trait is the boundary.

### Forward compatibility

- **New optional methods** (e.g., Phase 3 richer backpressure API) follow the cipherocto `default = Unimplemented` pattern; existing implementers are not broken.
- **New error variants** use `#[non_exhaustive]` on `SyncError` (or a fallback `WireError::Other` mapping) so downstream `match` exhaustiveness is preserved.
- **New type aliases** in `octo-sync/src/types.rs` are additive and non-breaking.

### Migration path

| Step     | Change                                                                                                                     | Owner                          |
| -------- | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| v1.1.0.a | Add `DatabaseSyncAdapter` trait to `octo-sync/src/adapter.rs` (single ~80-line file)                                       | cipherocto `octo-network` team |
| v1.1.0.b | Update `octo-network` sync engine to consume `dyn DatabaseSyncAdapter`                                                     | cipherocto `octo-network` team |
| v1.1.0.c | Add `crates/sync-adapter/` to stoolap fork with `StoolapAdapter` impl                                                      | stoolap fork maintainers       |
| v1.1.0.d | Update missions 0862-base, 0862a–0862i to use the trait (replace direct DB calls with `adapter.read_wal_range(...)`, etc.) | cipherocto `octo-network` team |

Each step is a separate PR. The trait itself (step a) is the smallest possible change and can be merged independently of the consuming-side changes (step b).

---

## Appendices

### A. Envelope Subtype Allocation Map

The 8-bit envelope payload discriminator space (256 values) is allocated as follows:

| Range       | Owner                                           | Status                                                                                                              |
| ----------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `0x00-0x00` | Reserved (zero is "no payload")                 | —                                                                                                                   |
| `0x01-0x17` | RFC-0850 platform types                         | Allocated (Telegram=0x0001 … UDP=0x0017)                                                                            |
| `0x18-0x9F` | Reserved for future RFC-0850 platform types     | —                                                                                                                   |
| `0xA0-0xA5` | **This RFC (Sync envelope types)**              | Proposed: `SummaryRequest`, `SummaryResponse`, `SegmentRequest`, `SegmentResponse`, `SegmentNotFound`, `NodeStatus` |
| `0xA6-0xAF` | Reserved for this RFC                           | —                                                                                                                   |
| `0xB0-0xB4` | **This RFC (WAL streaming)**                    | Proposed: `WalTailRequest`, `WalTailResponse`, `WalTailEnd`, `LsnAck`, `HeldWriters`                                |
| `0xB4-0xBF` | Reserved for this RFC                           | —                                                                                                                   |
| `0xC0-0xC2` | **This RFC (liveness + auth)**                  | Proposed: `Heartbeat`, `AuthChallenge`, `AuthResponse`                                                              |
| `0xC3-0xFF` | Reserved for this RFC (61 codes for future use) | —                                                                                                                   |

### B. Mission Key Derivation

```
mission_root_key (from RFC-0853 MissionKeyHierarchy)
    │
    ├── HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)
    │       │
    │       ├── transport_key (for SyncSummary HMAC)
    │       │
    │       └── execution_key (for ChaCha20-Poly1305 AEAD on SyncSegment / WalTailChunk payloads)
    │
    └── (other mission contexts: "ocrypt:mission:transport:v1", "ocrypt:mission:execution:v1", etc.)
```

The HKDF context `"sync:v1"` is new in this RFC and is to be documented alongside the existing `ocrypt:mission:execution:v1` and related mission contexts in `RFC-0853 §6` (Mission Cryptography). The current `§10` (Onion Relay Extension) of RFC-0853 is not the right location.

### C. Sync State Machine (mermaid)

```mermaid
stateDiagram-v2
    [*] --> Init
    Init --> Connecting: local config matches
    Connecting --> Authenticating: TCP/TLS handshake
    Connecting --> Terminated: 3 × connect_timeout
    Authenticating --> Streaming: signature valid, public_key matches
    Authenticating --> Terminated: signature invalid / public_key mismatch
    Streaming --> Suspect: no heartbeat for 2 × heartbeat_interval
    Streaming --> Terminated: LSN regression
    Streaming --> Terminated: identity_epoch rollback
    Suspect --> Reconnecting: reconnect_interval
    Reconnecting --> Connecting: backoff fired
    Reconnecting --> Terminated: 5 × reconnect_attempts
    Streaming --> Terminated: mission Terminated
    Terminated --> [*]
```

## Version History

| Version | Date       | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-08-22 | Retroactive VH table addition (per long-horizon plan v1.3 Phase 1 + Option C per M37).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.2.0   | 2026-06-25 | Status block: v1.2.0 (2026-06-25) — BootstrapOrchestrator integration via RFC-0863.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.3.0   | 2026-11-26 | **Amendment — the envelope subtype allocation map is brought up to date with RFC-0850's platform identifiers.** The map allocated `0x01-0x15` to RFC-0850 platform types and reserved `0x16-0x9F` for "future RFC-0850 platform types", on the understanding that RFC-0850 then defined platforms up to `QUIC=0x0015`. RFC-0850 v1.2.0 added the **TCP** and **UDP** transport profiles in June 2026 and assigned `PlatformType::Tcp = 0x0016` and `PlatformType::Udp = 0x0017`, so the two identifiers this map showed as "reserved" had in fact been allocated for four months, and a peer implementing this map would treat two live platform identifiers as unassigned. The allocated range is now `0x01-0x17` and the reserved range starts at `0x18`. The map's ownership was never in conflict — the range was reserved **for** RFC-0850 — but its **status** was stale. The architecture diagram's "21 platform adapters" is corrected to **23**, which is RFC-0850's platform-type count, RFC-0863's count, and the number of adapter crates in the tree. **No envelope field, discriminator, framing or wire format changed** — this is a correction to a recorded allocation status. The table is also **re-ordered by version**: it read `1.2.0` before `1.0`, so the row a reader reached last was not the newest revision. **The rows themselves are unchanged.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.3.1   | 2026-11-26 | **Ratification — the amendment RFC-0858's adversarial review loop made to this RFC is ratified.** The ratified revision is **v1.3.0** (the envelope subtype allocation map brought up to date with RFC-0850's platform identifiers, including `TCP=0x0016` and `UDP=0x0017`, which RFC-0850 assigned in June 2026 — the map had still reserved that range for future platform types). **Ratified by @mmacedoeu on 2026-11-26**, on the same day RFC-0858 was Accepted. **Nothing changes in this revision**: no rule, field, size or wire format — v1.3.0 corrected a map that had fallen behind RFC-0850, and this revision records the ratification of that correction. The Status block's version list now names the **current** revision first, which is the drift the ratification surfaced                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.4.0   | 2026-11-29 | **The adapter's error surface gains the two refusals §Error Handling names.** §Error Handling specifies `E_SYNC_WAL_APPEND_FAIL` ("the `MVCCEngine` rejected an applied WAL entry") and `E_SYNC_SCHEMA_DRIFT` ("DDL applied out of order or referenced DDL missing"), and gives both the same recovery: "abort the apply with a clear error". §Error Model then said both originate outside the adapter and have no `SyncError` variant — which was wrong, because the **engine is inside the adapter** and the engine's error has no route to the wire except through the adapter's error type. So the two codes that name exactly the failures the replication guarantee rests on **could not be produced at all**: an engine that rejected an entry had its rejection mapped to `E_SYNC_RATE_LIMIT`, i.e. "slow down and retry", for a failure that will never resolve. `SyncError` gains `WalAppendFail { reason }` and `SchemaDrift { table, reason }`, each mapping to its own wire code, and the substrate's refusal is what produces them. **No envelope field, discriminator, framing or wire format changed** — two codes that already existed and had a stable code value (`0x06`, `0x07`) became reachable. See RFC-0978 §The requirements, R9.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.5.0   | 2026-11-29 | **The trait gains `read_wal_range_with_gaps`.** `read_wal_range` returns the entries of a range and says nothing about the range's completeness, so a peer that receives a short range cannot tell a short range from a whole one — and an entry the writer could not read is lost with nobody knowing it was lost. The serving side is half of RFC-0978's contract: a reader that loses an entry on the way out is as lossy as one that loses it on the way in. The new method returns the entries **and** the holes, as a `WalRange`. The substrate's rule for what is served follows: an entry of a transaction that **aborted** is not served, because the writer knows it will never commit, and an entry of a transaction with **no marker yet** is served, because the writer does not know that it will not commit and dropping it would lose a fact nobody can prove absent. The method count goes from eight to nine, and the other eight are unchanged. **No envelope field, discriminator, framing or wire format changed** — the holes travel beside the entries the peer already receives. See RFC-0978 §The requirements, R10 and R12.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.6.0   | 2026-11-29 | **The substrate's adapter maps its refusals onto the wire codes that name them.** The v1.4.0 correction gave this tree the two `SyncError` variants and said the substrate's adapter would map onto them once the dependency follows. The dependency now follows: the fork's pin on this repository moved to the current `next`, and the mapping is exact — a schema drift reaches `E_SYNC_SCHEMA_DRIFT`, a failed WAL append reaches `E_SYNC_WAL_APPEND_FAIL`, and an ordering regression reaches `E_SYNC_LSN_REGRESSION`. Until now every refusal was reported as `E_SYNC_RATE_LIMIT`, i.e. "slow down and retry", for failures that do not resolve by retrying. The engine's **state** is still the backpressure signal, deliberately: a closed engine is not a refusal, and the retry can succeed once it is open again. **No envelope field, discriminator, framing or wire format changed** — two codes that already existed and had a stable code value became reachable, and a third that already existed started being produced. See RFC-0978 §The requirements, R9.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 1.7.0   | 2026-11-29 | **A row whose authority does not verify reaches the wire as an authentication failure.** A relayed row carries the revoker's signature and the row's content address, and the substrate checks both before it installs the row. When the check fails, the peer must be told in words the wire already has — and `E_SYNC_AUTH_FAIL` names exactly that: a signature that does not hold. Its recovery (terminate the session, emit `AuthFailed`, slash-tally the peer) is the right one, because a retry of a forged row fails the same way. `SyncError` gains `AuthorityInvalid { table, reason }` and maps onto it. **No new wire code was needed and no code value changed** — the cause was one the code already covered; what was missing was the route to it. See RFC-0978 §The requirements, R18.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.8.0   | 2026-11-30 | **The trait gains a writer-LSN accessor, so the reader can state which writer LSN it holds.** A reader that cannot say which writer LSN it holds cannot be told "you are behind" and cannot be told "you are complete" — and a peer that takes such a reader's silence for completeness believes a state the reader does not have. The new method `held_writer_state(writer_epoch)` returns the substrate's own statement, and the statement says **two** things that are not the same thing: the last **contiguous** writer LSN applied (the cut the reader can honestly claim — it does not advance over a hole, so a reader with a hole states a cut _below_ it rather than a state it does not have), and whether the reader holds the writer's **state** at that cut (a reader with a hole below its cut holds a _cut_ of the state, not the state itself). `None` means the reader holds nothing of that writer at all, which is a different statement from holding a cut of it. Two types come with it, in `octo-sync/src/types.rs`: `WriterEpoch` (the number space a writer's LSNs live in — a writer rotation resets it) and `WriterState` (the statement itself). The **method count was wrong before this revision**: the trait surface block omitted `regenerate_snapshot`, so it read "9 methods total" while the trait declared ten. The count now reads **11 methods total: 7 RFC-0862 ops + 1 RFC-0978 writer-LSN accessor + 1 backpressure + 2 auxiliary**, of which the other 10 are required — `regenerate_snapshot` is one of the seven ops. **No envelope field, discriminator, framing or wire format changed** — the accessor is a read of state the substrate already holds, and it says nothing to a peer that the peer did not ask for. See RFC-0978 §The requirements, R10 and R17.                                                                    |
| 1.8.1   | 2026-11-30 | **The accessor's second claim is stated against the substrate's actual model, and v1.8.0's text had it backwards.** v1.8.0 said "a reader with a hole **below** its cut holds a cut of the state". The substrate's model is the other way round: the watermark is the last **contiguous** writer LSN applied, so a hole always sits **above** the cut — the cut is what the reader holds, and the hole is what it has not got. A reader that applied an entry past the hole therefore holds a **torn** state: the cut below the hole, plus a fragment above it, and not the writer's state. The corrected wording says so, and the trait's doc comment and `WriterState::holds_state`'s doc comment say so with it. The meaning of the flag is unchanged — it still says "not merely a cut" — but a reader that implemented v1.8.0's sentence literally would have built the check the wrong way round. **No signature, no wire format and no method count changed**: `held_writer_state` still returns `Option<WriterState>`, and `WriterState` still carries `writer_epoch`, `held_lsn` and `holds_state`. See RFC-0978 §The requirements, R10 and R17.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.9.0   | 2026-11-30 | **The trait gains a batch apply, so a partial apply is detectable.** The trait had a single-entry apply and no way to say what a **batch** did. A peer that sends three entries and gets an error back cannot tell whether the reader holds none of them, the first, or the first two — and the reader's state becomes a matter of interpretation, and the interpretation can be wrong in the reader's favour. The trait now carries `apply_wal_entries`: the entries are applied in the order they are given, the batch stops **exactly at the first failure**, the entries after the failure are not applied, and the failure carries the count that was applied, the index of the entry that failed, and the failure itself. The reader's watermark therefore sits **at** the boundary rather than above it: the entry that failed was not applied, so the reader does not hold it, and a watermark that claimed it would advertise a state the reader does not have — and would never ask for that entry again. This is the substrate's half of RFC-0978 R11. The method is **required**: a substrate that cannot state its batch semantics says so by not implementing it, rather than by implementing it in a way that leaves the boundary to the caller. See RFC-0978 §The requirements, R11.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.10.0  | 2026-11-30 | **The trait gains the integrity key, and the transport stops parsing the entry's bytes.** The transport used to read the entry's CRC32 trailer itself and skip the entries whose checksum did not match. Two things were wrong with that: the check belonged to the substrate, which is where the entry's format is known and which already checks the CRC over the header and the payload in its own decode, and a CRC is a corruption detector and not a forgery detector — a peer that wants to change an entry's flags or its ordering key computes a valid CRC over the changed bytes as easily as over the original ones. The trait now carries `set_integrity_key`: the key is the transport's session key — this tree's mission `transport_key` — and the session hands it to the substrate when the session is established, because the check that travels with an entry is verified by whoever applies it. The check is a keyed MAC that covers the entry's **header** as well as its payload, so the flags that select the parse and the LSN that orders the entry cannot be changed without detection, and an adapter that holds no key refuses the entries it applies rather than applying them unverified. A corrupted entry is now **refused** rather than skipped, and the applied prefix ends exactly at the failure. See RFC-0978 §The requirements, R15.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.11.0  | 2026-12-01 | **The error surface gains the equivocation, and the equivocation has a wire code of its own.** One writer has one entry at each position in its order, so two different entries for the same writer and the same ordering key are the peer contradicting itself about one place in its own log — and only one of them can be true. The reader refuses the second entry and keeps the first; it does not resolve the conflict by arrival order, because a reader that let the later entry win would hold a state that depends on the order the network happened to deliver the two entries in. Until now that refusal had no name of its own: it was reported as `E_SYNC_WAL_APPEND_FAIL`, which asks the peer to stop and send something different, and an equivocation is not that — it is the peer's misbehaviour, and it does not resolve by retrying. `SyncError` gains `Equivocation { writer_epoch, writer_lsn }`, mapping to the new wire code `E_SYNC_EQUIVOCATION` (`0x0C`), and the peer is slashed under `SyncEquivocation` (`0x0024`), which names the position the peer contradicted itself about. **No envelope field, discriminator, framing or wire format changed** — one code that had no way to be produced became reachable, and it was given a value of its own because a cause that does not resolve by retrying must not be reported as one that does. The counts in §Error Model follow the change: the error enum has fifteen variants, and §Error Handling names ten wire codes. See RFC-0978 §The requirements, R9 and R20.                                                                                                                                                                                                                                                                                                                             |
| 1.12.0  | 2026-12-01 | **The writer's epoch travels with the entries, and the session binds the peer to the writer it serves.** A reader that replicates two writers holds two cuts, and a statement that named neither of them — or named the wrong one for the peer it was made to — would tell a peer "you are behind" when it is not, or "you are caught up" when it is not. So the epoch travels with the entries. **The chunk's shape changes**: it names the writer whose entries it carries, and the trait's `read_wal_range` returns the entries **and** that writer, as a `ServedRange`; `WalRange` gains the same field. The reading side does not parse the entries — the substrate does that, and it is where the entry's format is known — so this is the only way the reading side can name the number space it is holding. The serving side names the epoch from the entries themselves, so the name is true: a range that spans **two** writers has no single epoch and is **refused** rather than served under one of the two, because a range that says "writer E" and carries another writer's entries says something false about what it holds. The session binds the peer to the writer the chunk names, and the reader's statement of what it holds is the substrate's own claim about that writer, read in that peer's session — the statement is per peer, and it is made for the peer whose session established it. **The chunk's old shape is deleted in the same change**: the tree is pre-production, so there is nothing to be compatible with, and a chunk that named no writer is refused as too short to read. **No envelope field, discriminator or framing changed** — one field was added to an existing payload, and the trait's return shape changed with it. See RFC-0978 §The requirements, R17 and R19.                                                          |
| 1.13.0  | 2026-12-01 | **The reader's statement names the writer's cut, and says whether it holds the writer's state.** The ack carried the reader's own LSN and nothing else, and that was not enough: the reader holds rows from several writers, and only the reader knows which of the writer's LSNs it has applied as a **contiguous** run. A writer that believed it had caught a reader up, when the reader holds a cut below a hole, would stop serving entries the reader still needs — so the reader states the writer's cut as well, and says whether that cut is the writer's **state** or only a piece of it. The two claims travel together: a reader that reported only the cut would let a peer read it as completeness, when a hole above the cut means the reader's state is torn. The ack carries the reader's epoch in the statement, so the cut is read in the writer's number space and not in the reader's. **No envelope field, discriminator, framing or wire format changed** — the ack is a payload that grows, and the shape it had is deleted with it: the tree is pre-production, so there is nothing to be compatible with. See RFC-0978 §The requirements, R10 and R17.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.14.0  | 2026-12-01 | **The request names the writer, and the peer states the writers it holds.** The serving side is not always the writer: a node that holds another writer's entries has to serve them under that writer's epoch, in that writer's number space, and the local LSN space is the node's own. So the **request** names the writer it asks for, and the range is read **by writer**. The trait's `read_wal_range` and `read_wal_range_with_gaps` take the writer's epoch as their first argument, and the holes are in the named writer's number space, because that is the space the range is in. A writer epoch of **zero** means "the writer you are": it is how a reader that does not know the writer's epoch yet asks for it, and the chunk that comes back names it. Zero is never a writer's epoch — it is reserved for "this entry carries no writer key" — so it is free to carry that meaning. A writer the serving side does not hold is served as an **empty range that names that writer**, so the peer is told which writer it is about and that there is nothing of it; an error would say less, and where the range is read with its holes, the range the serving side cannot serve is named as the hole it is, because a range the log does not reach is a gap and not a silent short read. The peer says which writers it holds in a **new envelope**, `HeldWriters` (`0xB4`), because a reader that does not know that a peer holds a writer would never ask it for that writer's entries. The statement is **per peer**, and it lives in that peer's session. The trait gains the **held-writers claim** (`held_writers`), so the method count goes from thirteen to fourteen. **The request's old shape is deleted in the same change** — the tree is pre-production, so there is nothing to be compatible with. See RFC-0978 §The requirements, R14, R17 and R19. |
| 1.15.0  | 2026-12-01 | **The node holds its own writer, and says so.** The claim a node makes about the writers it holds is the substrate's own, and it was missing the node's **own** writer: the applied window tracks the writers a node **replicated**, and the node's own entries are not a replication of anything. So a node that had written fifty rows said that it held nothing at all, and a peer that asked it for entries was told that there was nothing to ask for — and a reader that could not learn that the peer was a writer would never ask it for anything. The node holds its own writer's entries by writing them: they are in its own log, and it is the writer. So the own writer is answered alongside the replicated ones, with the cut this node's own LSN says. The claim is what a peer needs, and it is now complete.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.16.0  | 2026-12-03 | **The error surface gains the entry that can never be applied, and the trait's opening is recorded.** An entry that names a row the reader does not hold and may not hold can never be applied: the reader consumes the position, records it as permanently inapplicable, and does not hold the writer's run open over it. A peer that cannot tell that refusal from a missing entry keeps sending an entry the reader will never hold, and the run stays open. `SyncError` gains `EntryInapplicable { reason }`, and it maps to `E_SYNC_WAL_APPEND_FAIL` — the code the other refusals map to — so **no new wire code was needed and no code value changed**; the cause travels in the reason. **The trait's own surface was stale and is now recorded**: `reader_row` (R17), `install_snapshot` (R13) and `note_writer_start` (R23) were added to the trait in the rounds that closed those requirements, and the trait surface block did not carry them; the count now reads **17 methods total** and the block carries the three. `ServedRange` carries the point the writer's run starts at (`published_start`), which is what lets a reader open its run at a cut the writer attested rather than at the first key it received. See RFC-0978 §The requirements, R9, R13, R17, R23 and R27.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.17.0  | 2026-12-04 | **The error surface gains the entry that cannot be verified.** The reader keeps the identity of every position it applied for — the digest that tells a **replay** from an **equivocation** — for as long as the writer may serve that position. Below the reader's **retention floor** the writer will not serve the position again: the writer's log is truncated to that point and it publishes it, and a snapshot's cut truncates the reader's own log. The reader releases the identities below the floor, and an entry that arrives at one of those positions cannot be checked against anything: it is **unverifiable**, and it is refused rather than applied, because an entry the reader cannot verify is an entry it cannot honestly hold. The cause is a cause of its own — an entry that is missing may arrive later and is asked for again, an entry that can never be applied is not, and an entry that cannot be verified is not one the reader will ever hold. `SyncError` gains `EntryUnverifiable { reason }`, and it maps to `E_SYNC_WAL_APPEND_FAIL` — the code the other refusals map to — so **no new wire code was needed and no code value changed**; the cause travels in the reason. The error enum now has **21 variants**. See RFC-0978 §The requirements, R9 and R26.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.18.0  | 2026-12-04 | **The apply carries the peer that sent the entry.** The reader's window is keyed by the writer's epoch, and the epoch arrives from a peer: a peer that learned the epoch could send entries that install as the first writer's facts, and the reader's state would then depend on which peer spoke first. The binding of the epoch to the peer that established it is the fix, and it cannot live in the substrate alone — the substrate never sees the peer. So the **trait's apply carries it**: `apply_wal_entry_from` and `apply_wal_entries_from` take the peer the entry arrived from, and the adapter hands it to the substrate, which binds the epoch to that peer and refuses an entry for an epoch another peer established — unless the entry carries the same content as one already applied for that epoch, which is a **relay** of the same writer's entries, and a faithful relay is not a forgery. The peer-less apply stays as the **node's own** path: an entry the node applies to its own log is not a peer's entry, and nothing binds it to a peer. The default implementation of the peer-aware apply **refuses** (`PeerBindingUnsupported`), because an adapter that cannot make the binding must say so rather than apply the entry unbound. `SyncError` gains `PeerBindingUnsupported` and `EntryFromAnotherPeer`; the first maps to `E_SYNC_RATE_LIMIT` — the code the other "this adapter cannot do that" refusals map to — and the second to `E_SYNC_AUTH_FAIL`, because the peer is not the one the epoch was bound to and the binding is an authorization fact. **No new wire code was needed and no code value changed.** The trait now carries **19 methods**. See RFC-0978 §The requirements, R19 and R24.                                                                                                                                        |
| 1.19.0  | 2026-12-04 | **The trait gains a contiguity read, so a torn hold can be told from an ordinary one.** `held_writer_state` answers two things in one flag: whether the hold is contiguous, and whether the run's **opening was attested**. The second is not a statement about the reader's state, and nothing in the tree ever calls `note_writer_start`, so a caught-up, unbroken reader reports `holds_state == false` for the whole of its life. A caller that read that flag as a torn-state signal would degrade every ordinary node, which is what two independent reviews of the staleness gate found. So the trait gains `held_writer_is_contiguous(writer_epoch)`, which asks only the first question: `Ok(None)` means the reader holds nothing of that writer, `Ok(true)` that the hold is unbroken, and `Ok(false)` that it is **torn** — a cut below a hole plus a fragment above it. The default implementation **refuses** with `ReaderStateUnavailable`, the pattern the other additions use, so an adapter that cannot answer does not let a caller read an unanswered question as a clean hold, and an adapter that has not caught up still compiles. **No envelope field, discriminator, framing, error code or wire format changed** — the read is of state the substrate already holds, and it says nothing to a peer. The trait now carries **20 methods**, of which the other 13 are required. See RFC-0977's Rule F7 and mission `0977c`.                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.19.1  | 2026-12-04 | **The count was wrong, and the block did not match the trait.** v1.19.0 said the other 16 methods are required. The trait carries 20 methods of which 7 have defaults, so **13** are required — and the block rendered five of those defaults as bodyless signatures (`apply_wal_entry_from`, `apply_wal_entries_from`, `reader_row`, `install_snapshot` and `note_writer_start`), which made the block itself read as 18 required. An independent review of the landed first cut found it by counting the trait rather than trusting the prose. Both are corrected here: the block carries the refusing bodies, and the count is 13. **No method, signature, default, envelope field, discriminator or wire code changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.20.0  | 2026-12-04 | **The trait states the node's own writer, so an advertisement can be the writer's own.** A watermark is only a watermark when the node that says it is the writer it names, and only when the number is in that writer's own space — the space a reader's hold is stated in. The trait had no way to say either: a node's file LSN is a different counter, and a node that relays another writer's entries takes slots in it. So the trait gains `own_writer()`, which states the node's own writer epoch and its watermark in its own number space, with a **refusing** default — an adapter that cannot answer must not be read as "not a writer", which would silently strip every advertisement the node could legitimately make. `WalTailChunk.is_last` now means **the named writer's own tip**, and only the writer may set it: a relay serves another writer's entries with the flag false, and so does the empty range a node holding nothing answers, whose upper bound is the requester's own number. A summary's watermark is the node's own writer's position, and a node with no writer of its own carries none. **No envelope field, discriminator, framing, error code or wire format changed** — the fields were already on the wire; what changed is what they mean and who may set them. The trait now carries **21 methods**, of which the other 13 are required. See RFC-0978 R29 and mission `0977c`.                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.20.1  | 2026-12-06 | **The transport key's scope is stated against the implementation, and this RFC's two "per-peer" statements are contradicted by its own formula.** The key list in §4.3.1 and the Appendix B hierarchy both give `HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)` and call it per-mission; that formula has no peer input, and `MissionKeyRing::derive` implements exactly it. The adapter's `set_integrity_key(key)` takes one key for every peer, so the entry-integrity check is bound to a mission-wide key rather than a peer's, and the state machine's "Derive `transport_keys_root` for this peer" names a root no code derives. What is per-peer is the HMAC's **message** — the summary body followed by the node id — so a summary cannot be replayed as another node's while the key authenticates mission membership. **Which side is normative is deliberately not decided in this revision:** correcting the prose to per-mission would encode a security property, and that property decides whether RFC-0957-A2's R17 can be satisfied by anything this hierarchy defines. No field, discriminator, framing or wire format changed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.20.2  | 2026-12-20 | **The trait convention cites only traits that exist.** The inline comparison listed `DeterministicProofSystem` as one of the existing cipherocto traits; that trait and its stubs were removed from `crates/octo-network/src/dps/` (see RFC-0854), so the sentence now names `Witness` and `BINDHook` as the sync compute/state traits and states the existing-trait count as four of four rather than four of five. The separate `+ 'static` paragraph's count is corrected from five to four likewise. **No trait, signature, wire format or rule changed** — this is a documentation correction.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.20.3  | 2026-12-20 | **The status banner's bold markup is balanced.** v1.20.2's entry was prepended without restoring the opening bold marker of the v1.20.1 entry, leaving an odd number of delimiters so the emphasis spans shifted by one entry. The marker is restored and v1.20.3's own entry is bolded like the first entry. **No document rule, text correction or version count changed** — formatting only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

## Correction — the transport key's scope (v1.20.1)

**The §4.3.1 HMAC-binding bullet says the transport key "is derived per-peer
per-mission", and the state machine says "Derive `transport_keys_root` for this
peer". Neither is what the implementation does, and this RFC's own formula
contradicts both.**

The key list in §4.3.1 and the Appendix B hierarchy both give
`HKDF-BLAKE3(mission_root_key, "sync:v1", mission_id)` and call it **per-mission**.
That formula has **no peer input**, and `MissionKeyRing::derive` in
`octo-sync/src/keyring.rs` implements exactly it. The adapter's
`set_integrity_key(key)` takes **one** key for every peer, so the entry-integrity
check is bound to a mission-wide key and not to a peer's. The gate
`the_transport_key_is_per_mission_and_not_per_node` pins this in code: two nodes of
one mission derive the same transport key, and a different mission derives a
different one.

**What is per-peer is the HMAC's message, not its key.** `summary_hmac` computes
an HMAC over the summary body followed by the node id, so a summary cannot be
replayed as another node's while the key itself authenticates mission membership.

**Which side is normative is not decided in this revision.** Correcting the prose
to "per-mission" would encode a security property, and that property decides
whether RFC-0957-A2's R17 — an integrity check bound to the **writer's** key — can
be satisfied by anything this hierarchy defines. The contradiction is recorded so
that it is settled by an RFC decision rather than by whichever sentence a reader
happens to reach.
