# Octo-Network Architecture

> **Version:** 1.1.0
> **Date:** 2026-11-26
> **Status:** Draft
> **Crate:** `octo-network`
> **Lines:** 65,763 across 181 source files (`crates/octo-network/src`, `.rs` files)
> **RFCs:** 0850-0860
>
> **v1.1.0 (2026-11-26)** — the **platform inventory** is completed and the **measured
> statistics** are refreshed. v1.0.0 listed **20** platform types and **19** adapter crates,
> while RFC-0850 defines **23** platform types, RFC-0863 states "**23** platform adapters", and
> the tree carries **23** adapter crates: **QUIC (0x0015)**, **TCP (0x0016)** and **UDP (0x0017)**
> were absent from §15.1, and **NativeP2P**, **QUIC**, **TCP** and **UDP** were absent from
> §16.1. RFC-0858 §2.7.7 names all three of the missing carriers — Webhook, NativeP2P, **QUIC**
> and **TCP** are the **Unlimited** carriers, and **UDP's 65535-byte** ceiling is one byte below
> Matrix's 65536 — so the omission removed carriers this stack reasons about. §16.1's **Lines**
> and **Tests** columns and §17's totals are recomputed under this document's own convention
> (total `.rs` lines under the crate's `src/`).
>
> The **version records** are refreshed at the same time, in all three places that keep them —
> §1.3's module graph, §2.2's table and the per-section headers — and the **§2.1 dependency
> graph** is rebuilt from the `Requires:` lists the RFCs themselves declare: five of its edges
> asserted dependencies that no RFC declares, eight required dependencies were missing, and PCE
> was absent from it. The **overview diagram** no longer places **MON** in the _Crypto Layer_:
> MON is mission-network governance — lifecycle, membership, topology, governance — and a
> cryptographic primitive it is not.

## Table of Contents

1. [System Overview](#1-system-overview)
2. [Module Architecture](#2-module-architecture)
3. [DOT — Deterministic Overlay Transport (RFC-0850)](#3-dot--deterministic-overlay-transport)
4. [GDP — Gateway Discovery Protocol (RFC-0851)](#4-gdp--gateway-discovery-protocol)
5. [DGP — Deterministic Gossip Protocol (RFC-0852)](#5-dgp--deterministic-gossip-protocol)
6. [OCrypt — Overlay Cryptography (RFC-0853)](#6-ocrypt--overlay-cryptography)
7. [DPS — Deterministic Proof Substrate (RFC-0854)](#7-dps--deterministic-proof-substrate)
8. [MON — Mission Overlay Networks (RFC-0855)](#8-mon--mission-overlay-networks)
9. [DRS — Deterministic Route Selection (RFC-0856)](#9-drs--deterministic-route-selection)
10. [DOM — Deterministic Overlay Mempool (RFC-0857)](#10-dom--deterministic-overlay-mempool)
11. [ORR — Onion Relay Routing (RFC-0858)](#11-orr--onion-relay-routing)
12. [PCE — Proof-Carrying Envelopes (RFC-0859)](#12-pce--proof-carrying-envelopes)
13. [PoRelay — Proof-of-Relay (RFC-0860)](#13-porelay--proof-of-relay)
14. [Cross-Module Dependencies](#14-cross-module-dependencies)
15. [Key Data Types](#15-key-data-types)
16. [Platform Adapter Ecosystem](#16-platform-adapter-ecosystem)
17. [Test Architecture](#17-test-architecture)

---

## 1. System Overview

`octo-network` is the deterministic overlay networking stack for CipherOcto. It transforms existing communication platforms (Telegram, Discord, WhatsApp, etc.) into interoperable overlay relay fabrics for decentralized consensus.

```mermaid
graph TB
    subgraph Platforms["Platform Adapters (23)"]
        P1[Telegram]
        P2[Discord]
        P3[Matrix]
        P4[WhatsApp]
        P5[Bluesky]
        P6[Twitter]
        P7[Reddit]
        P8[WeChat]
        P9[DingTalk]
        P10[Lark]
        P11[QQ]
        P12[Nostr]
        P13[Signal]
        P14[IRC]
        P15[Slack]
        P16[Webhook]
        P17[Bluetooth]
        P18[LoRa]
        P19[WebRTC]
        P20[NativeP2P]
        P21[QUIC]
        P22[TCP]
        P23[UDP]
    end

    subgraph DOT["DOT (RFC-0850)"]
        D1[Envelope]
        D2[Fragmentation]
        D3[Gateway]
        D4[Adapters]
        D5[PCE]
    end

    subgraph Network["Network Layer"]
        G1[GDP - Gateway Discovery]
        G2[DGP - Gossip Protocol]
        G3[DRS - Route Selection]
        G4[DOM - Overlay Mempool]
        G5[ORR - Onion Relay]
        G6[PoRelay - Proof of Relay]
        G7[MON - Mission Networks]
    end

    subgraph Crypto["Crypto Layer"]
        C1[OCrypt - Encryption]
        C2[DPS - Proof Substrate]
    end

    Platforms --> DOT
    DOT --> Network
    DOT --> Crypto
    Network --> Crypto

    style Platforms fill:#e3f2fd
    style DOT fill:#e8f5e9
    style Network fill:#fff3e0
    style Crypto fill:#fce4ec
```

---

## 2. Module Architecture

### 2.1 Module Dependency Graph

**An arrow `X --> Y` means X **requires** Y** — the `Requires:` list of X's own
`## Dependencies` section. The graph draws the **required** dependencies among the network
modules; the **optional** ones are listed in each RFC's `## Dependencies` section and are not
drawn. (Corrected in v1.1.0: the graph's edges did not match the RFCs' own dependency lists.
**Five edges asserted dependencies that no RFC declares** — `DOT --> OCrypt`, `DOT --> DPS`,
`GDP --> DGP`, `DGP --> DRS` and `PoRelay --> DGP`, none of which appears in the corresponding
RFC's `Requires:` or `Optional:` list — and **eight required dependencies were missing**,
including `ORR --> PoRelay`, which RFC-0858 states is "**REQUIRED, not optional**". The graph
also **omitted PCE (RFC-0859)** entirely, although the overview diagram above, the table of
contents and §12 all carry it. The RFCs govern; this graph is generated from them. The §14.1
matrix is aligned to the same `Requires:` lists, and `DRS --> PoRelay` — which RFC-0856
requires — was added when that alignment was checked.)

```mermaid
graph TD
    DOT[DOT<br/>RFC-0850<br/>v2.2.0]
    GDP[GDP<br/>RFC-0851<br/>v1.2.0]
    DGP[DGP<br/>RFC-0852<br/>v1.0.3]
    OCrypt[OCrypt<br/>RFC-0853<br/>v1.7.0]
    DPS[DPS<br/>RFC-0854<br/>v1.1.14]
    MON[MON<br/>RFC-0855<br/>v1.3.0]
    DRS[DRS<br/>RFC-0856<br/>v2.2.0]
    DOM[DOM<br/>RFC-0857<br/>v1.2.1]
    ORR[ORR<br/>RFC-0858<br/>v1.115.0]
    PCE[PCE<br/>RFC-0859<br/>v2.1.3]
    PoRelay[PoRelay<br/>RFC-0860<br/>v1.6.1]

    GDP --> DOT
    DGP --> DOT
    DGP --> GDP
    OCrypt --> DOT
    OCrypt --> GDP
    DPS --> DOT
    DPS --> OCrypt
    MON --> DOT
    MON --> GDP
    MON --> DGP
    MON --> OCrypt
    DRS --> DOT
    DRS --> GDP
    DRS --> DGP
    DRS --> OCrypt
    DRS --> MON
    DRS --> PoRelay
    DOM --> DOT
    DOM --> GDP
    DOM --> DGP
    DOM --> OCrypt
    DOM --> MON
    DOM --> DRS
    ORR --> DOT
    ORR --> OCrypt
    ORR --> DRS
    ORR --> PoRelay
    PCE --> DOT
    PCE --> OCrypt
    PCE --> DPS
    PoRelay --> DOT
    PoRelay --> GDP
    PoRelay --> OCrypt
    PoRelay --> DPS
```

### 2.2 Module Summary

| Module      | RFC  | Version  | Files | Purpose                                                                                                                                                                                    |
| ----------- | ---- | -------- | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **DOT**     | 0850 | v2.2.0   | 41    | Core transport: envelopes, fragmentation, adapters, gateway                                                                                                                                |
| **DGP**     | 0852 | v1.0.3   | 12    | Deterministic gossip: flood, incremental, directed, anti-entropy                                                                                                                           |
| **OCrypt**  | 0853 | v1.7.0   | 10    | Encryption: session handshake, onion layers, mission keys                                                                                                                                  |
| **GDP**     | 0851 | v1.2.0   | 11    | Gateway discovery: advertisements, heartbeat, anti-sybil                                                                                                                                   |
| **PoRelay** | 0860 | v1.6.1   | 13    | Proof-of-relay: bandwidth, uptime, availability, scoring                                                                                                                                   |
| **DPS**     | 0854 | v1.1.14  | 7     | Proof substrate: suite IDs, proof-carrying envelopes, verifier registry, recursive aggregation                                                                                             |
| **PCE**     | 0859 | v2.1.3   | 9     | Proof-carrying envelopes: proof attachment, verification pipeline, aggregation                                                                                                             |
| **MON**     | 0855 | v1.3.0   | 34    | Mission networks: lifecycle, membership, topology, governance                                                                                                                              |
| **DRS**     | 0856 | v2.2.0   | 11    | Route selection: committed trust verification, deterministic ordering, revocation, multi-path, domain routing                                                                              |
| **DOM**     | 0857 | v1.2.1   | 9     | Overlay mempool: intents, admission, ordering, eviction                                                                                                                                    |
| **ORR**     | 0858 | v1.115.0 | 7     | Onion relay: layered encryption over a fixed wire format; cover traffic is a rate, **off by default**, and does not resist traffic analysis; **no forward secrecy**; route rotation per §9 |

> **The Version column records the version each RFC stood at when this document was last
> reconciled against it, not a promise about its current version.** The RFCs move — most
> often because their own adversarial review rounds amend them — and a pin that is not
> re-checked rots silently. The RFC's own frontmatter `version:` is authoritative; this
> column is a convenience, and it is corrected whenever the sweep that found it stale runs
> again (corrected on 2026-11-22, when four of the seven pins were found stale: RFC-0858 at
> v1.10.0, seven revisions behind, and RFC-0850, RFC-0853 and RFC-0856 each one behind; and
> again on **2026-11-25**, when the round-75 sweep found **six** pins stale and the document
> **contradicting itself** about RFC-0858 — the module table said v1.18.0 while §11 said
> v1.10.0, and RFC-0858 stood at **v1.64.0**; and again on **2026-11-25**, when the round-83
> sweep found that round 75's correction had reached the Module Summary table and the
> per-section headings but **not** the Mermaid module table, so the document still
> contradicted itself about six RFCs — and that six of the Module Summary's ten rows had
> begun with the literal text `\g<1>` and did not render as table rows at all, because a
> markdown table ends at the first line that does not start with a pipe; and again on
> **2026-11-25**, when the round-84 sweep found that four of these RFCs had moved — RFC-0851
> to v1.1.1, RFC-0852 to v1.0.1, RFC-0854 to v1.1.1 and RFC-0857 to v1.2.1, each because its
> `§Related Use Cases` links were repaired after round 74 had repaired the same links in
> RFC-0850, RFC-0853, RFC-0855 and RFC-0856 and left these four standing).
>
> **The pins read**: RFC-0850 **v2.2.0**, RFC-0851 **v1.2.0**, RFC-0852 **v1.0.3**,
> RFC-0853 **v1.7.0**, RFC-0854 **v1.1.14**, RFC-0855 **v1.3.0**, RFC-0856 **v2.2.0**,
> RFC-0857 **v1.2.1**, RFC-0858 **v1.115.0**, RFC-0859 **v2.1.3** and RFC-0860 **v1.6.1**. **The three places that record them — the
> Mermaid module table, the Module Summary table and the per-section headings — now
> agree**, and `scripts/lint-version-record-consistency.py` is the check that keeps them
> agreeing.

---

## 3. DOT — Deterministic Overlay Transport

**RFC:** 0850 | **Version:** v2.2.0 | **Files:** 41

### 3.1 Core Components

| Component     | File                  | Purpose                                            |
| ------------- | --------------------- | -------------------------------------------------- |
| `envelope.rs` | DeterministicEnvelope | Canonical envelope format with BLAKE3 hashing      |
| `fragment.rs` | EnvelopeFragment      | Self-describing fragments for platform size limits |
| `gateway.rs`  | DotGateway            | Gateway federation and multi-homing                |
| `domain.rs`   | BroadcastDomainId     | Platform-agnostic domain identification            |
| `route.rs`    | RouteComputation      | Deterministic route selection                      |
| `sequence.rs` | OverlaySequence       | Logical timestamp model                            |
| `replay.rs`   | ReplayProtection      | Envelope replay detection                          |
| `config.rs`   | DotConfig             | DOT configuration                                  |

### 3.2 Adapter Architecture

```mermaid
graph LR
    subgraph Trait["PlatformAdapter trait"]
        T1[send_message]
        T2[receive_messages]
        T3[canonicalize]
        T4[capabilities]
        T5[domain_id]
        T6[platform_type]
        T7[self_handle]
        T8[health_check]
        T9[shutdown]
        T10[upload_media]
        T11[download_media]
        T12[replay_protection]
        T13[as_coordinator_admin]
    end

    subgraph Adapters["23 Adapters"]
        A1[Telegram]
        A2[Discord]
        A3[Matrix]
        A4[WhatsApp]
        A5[Bluesky]
        A6[Twitter]
        A7[Reddit]
        A8[WeChat]
        A9[DingTalk]
        A10[Lark]
        A11[QQ]
        A12[Nostr]
        A13[Signal]
        A14[IRC]
        A15[Slack]
        A16[Webhook]
        A17[Bluetooth]
        A18[LoRa]
        A19[WebRTC]
        A20[NativeP2P]
        A21[QUIC]
        A22[TCP]
        A23[UDP]
    end

    Trait --> Adapters
```

### 3.3 Envelope Structure

```rust
pub struct DeterministicEnvelope {
    pub version: u16,           // Protocol version
    pub network_id: u32,        // Network identifier
    pub message_type: u16,      // Message type discriminant
    pub envelope_id: [u8; 32],  // BLAKE3-256 of canonical fields
    pub mission_id: [u8; 32],   // Mission identifier (zero if not scoped)
    pub source_peer: [u8; 32],  // Source peer identifier
    pub origin_gateway: [u8; 32], // First gateway
    pub logical_timestamp: u64, // NOT wall-clock
    pub ttl_hops: u16,          // Max hop count
    pub payload_hash: [u8; 32], // BLAKE3-256 of payload
    pub route_trace_root: [u8; 32], // Merkle root of route
    pub flags: u64,             // Bitmask flags
    pub signature: [u8; 64],    // Ed25519 signature
}
```

### 3.4 Wire Formats

| Format           | Description                            |
| ---------------- | -------------------------------------- |
| `DOT/1/{base64}` | Base64url-encoded envelope (text mode) |
| `DOT/2/{msg_id}` | Native upload reference (media mode)   |
| `DOT/F/{base64}` | Fragment with header (fragment mode)   |

### 3.5 Platform Adapter Registry

The `AdapterRegistry` manages dynamic loading of platform adapters:

```rust
pub struct AdapterRegistry {
    adapters: BTreeMap<u16, RegistryEntry>,  // Platform type -> entry
    plugin_dirs: Vec<PathBuf>,               // Plugin directories
    plugins: Vec<AdapterPlugin>,             // Loaded plugins
}

pub struct RegistryEntry {
    pub adapter: Box<dyn PlatformAdapter>,
    pub health: AdapterHealth,
    pub capabilities: CapabilityReport,
    pub abi_version: u32,
}
```

---

## 4. GDP — Gateway Discovery Protocol

**RFC:** 0851 | **Version:** v1.2.0 | **Files:** 11

### 4.1 Components

| Component          | File                 | Purpose                                                           |
| ------------------ | -------------------- | ----------------------------------------------------------------- |
| `advertisement.rs` | GatewayAdvertisement | Gateway capability announcements                                  |
| `discovery.rs`     | DiscoveryEngine      | Multi-scope discovery (Local, Regional, Mission, Global, Private) |
| `heartbeat.rs`     | HeartbeatMonitor     | Liveness monitoring                                               |
| `anti_sybil.rs`    | AntiSybilGuard       | Stake-gated discovery scopes                                      |
| `identity.rs`      | GatewayIdentity      | Gateway cryptographic identity                                    |
| `cache.rs`         | DiscoveryCache       | Deterministic cache with TTL eviction                             |

### 4.2 Discovery Scopes

| Scope     | Value  | TTL     | Min Stake               |
| --------- | ------ | ------- | ----------------------- |
| Local     | 0x0001 | 30s     | 0                       |
| Regional  | 0x0002 | 60s     | 500                     |
| Mission   | 0x0003 | 5 hops  | 1000                    |
| Global    | 0x0004 | 300s    | 1000                    |
| Private   | 0x0005 | 60s     | Invite-only             |
| Consensus | 0x0006 | 10 hops | 1,000 OCTO + 200 OCTO-B |

---

## 5. DGP — Deterministic Gossip Protocol

**RFC:** 0852 | **Version:** v1.0.3 | **Files:** 12

### 5.1 Propagation Modes

| Mode             | Use Case         | Description                               |
| ---------------- | ---------------- | ----------------------------------------- |
| **Flood**        | Bootstrap        | Full propagation to all peers             |
| **Incremental**  | Normal operation | Delta-only propagation                    |
| **Anti-entropy** | State healing    | Periodic full state sync                  |
| **Directed**     | Mission overlays | Targeted propagation within mission scope |

### 5.2 Key Types

```rust
pub struct GossipObject {
    pub object_type: GossipObjectType,
    pub domain_id: GossipDomainId,
    pub payload: Vec<u8>,
    pub signature: [u8; 64],
    pub timestamp: u64,
    pub ttl: u16,
}

pub struct GossipDomainId {
    pub network_id: u32,
    pub mission_id: [u8; 32],
    pub scope: GossipScope,
}
```

---

## 6. OCrypt — Overlay Cryptography

**RFC:** 0853 | **Version:** v1.7.0 | **Files:** 10

### 6.1 Components

| Component        | File                | Purpose                              |
| ---------------- | ------------------- | ------------------------------------ |
| `session.rs`     | SessionHandshake    | X25519 + HKDF-BLAKE3 key exchange    |
| `envelope.rs`    | EncryptedEnvelope   | Envelope encryption with AAD         |
| `mission.rs`     | MissionKeyHierarchy | Mission-scoped key derivation        |
| `onion.rs`       | OnionLayer          | Per-hop encryption for relay routing |
| `identity.rs`    | SovereignIdentity   | Sovereign identity extension         |
| `attestation.rs` | GatewayAttestation  | Gateway attestation and key rotation |

### 6.2 Mission Key Hierarchy

```rust
pub struct MissionKeyHierarchy {
    pub mission_root_key: [u8; 32],
    pub transport_keys_root: [u8; 32],
    pub relay_keys_root: [u8; 32],
    pub execution_keys_root: [u8; 32],
}
```

---

## 7. DPS — Deterministic Proof Substrate

**RFC:** 0854 | **Version:** v1.1.14 | **Files:** 7

### 7.1 Proof System Identifiers

These are the allocated proof-system identifiers; none has a shipped DPS backend — no proof-system backend lives in `crates/octo-network/src/dps/`.

| Identifier | ID     | Status                       |
| ---------- | ------ | ---------------------------- |
| STWO       | 0x0001 | allocated, no verifier wired |
| RiscZero   | 0x0002 | allocated, no verifier wired |
| SP1        | 0x0003 | allocated, no verifier wired |
| Winterfell | 0x0004 | allocated, no verifier wired |
| Halo2      | 0x0005 | allocated, no verifier wired |
| Groth16    | 0x0006 | allocated, no verifier wired |
| PLONK      | 0x0007 | allocated, no verifier wired |
| Cairo      | 0x0008 | allocated, no verifier wired |

### 7.2 Proof Types

```rust
pub enum ProofType {
    InferenceProof = 0x0001,
    DatasetIntegrityProof = 0x0002,
    MissionExecutionProof = 0x0003,
    RelayProof = 0x0004,
    ValidatorAttestation = 0x0005,
    AggregatedProof = 0x0006,
    MembershipProof = 0x0007,
    StateTransitionProof = 0x0008,
}
```

---

## 8. MON — Mission Overlay Networks

**RFC:** 0855 | **Version:** v1.3.0 | **Files:** 34

### 8.1 Mission Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Created
    Created --> Discovering
    Discovering --> Forming
    Forming --> Active
    Active --> Degraded
    Degraded --> Recovering
    Recovering --> Active
    Active --> Terminated
    Degraded --> Terminated
    Terminated --> Archived
```

### 8.2 Mission Types

```rust
pub enum MissionType {
    AiSwarm = 0x0001,
    DataPipeline = 0x0002,
    ConsensusRound = 0x0003,
    StorageCluster = 0x0004,
    ComputeGrid = 0x0005,
    Custom = 0xFFFF,
}
```

### 8.3 Membership Roles

| Role        | Value | Description           |
| ----------- | ----- | --------------------- |
| Coordinator | 0x01  | Mission orchestrator  |
| Executor    | 0x02  | Task executor         |
| Validator   | 0x03  | Result validator      |
| Observer    | 0x04  | Read-only participant |
| Relay       | 0x05  | Message relay         |

---

## 9. DRS — Deterministic Route Selection

**RFC:** 0856 | **Version:** v2.2.0 | **Files:** 11

### 9.1 Trust State

DRS defines no parallel relay-trust formula. It normalizes RFC-0860's `RelayScore.composite` to 0..=1,000,000 and commits the epoch's entries in a labelled Merkle `TrustRoot` (`TrustEntry { gateway_id, composite }`). Route admission verifies `trust_score` against the committed composite for the route's `trust_epoch`; a self-declared score is refused.

### 9.2 Route Scoring and Ordering

Routes are scored with integer `u64` arithmetic over validated weights (each 0..=1,000,000; sum exactly 1,000,000) chosen by epoch from a schedule with genesis at activation epoch 0. Canonical ordering is best-first: `route_score` descending, `route_epoch` descending, `route_id` ascending, with `select_best_route` returning the first. Route identity binds the domain, ordered hops, trust score/epoch, classes, cost, expiry and signing algorithm; revocation is domain- and gateway-bound and travels in RFC-0852 `RouteUpdate`.

---

## 10. DOM — Deterministic Overlay Mempool

**RFC:** 0857 | **Version:** v1.2.1 | **Files:** 9

### 10.1 Intent Types

| Type            | Value  | Class           | Description         |
| --------------- | ------ | --------------- | ------------------- |
| StateUpdate     | 0x0001 | Standard        | State update intent |
| MissionCommand  | 0x0002 | MissionCritical | Mission command     |
| ConsensusVote   | 0x0003 | Consensus       | Consensus vote      |
| DataRequest     | 0x0004 | Standard        | Data request        |
| ProofSubmission | 0x0005 | MissionCritical | Proof submission    |

### 10.2 Admission Pipeline

```mermaid
graph LR
    A[Intent] --> B[Signature Check]
    B --> C[Replay Window]
    C --> D[Sequence Validity]
    D --> E[Mission Auth]
    E --> F[Resource Check]
    F --> G[Admitted]
```

---

## 11. ORR — Onion Relay Routing

**RFC:** 0858 | **Version:** v1.115.0 | **Files:** 7

### 11.1 Onion Layer Structure

**Corrected in 2026-11-22 against RFC-0858 v1.10.0, and re-checked in 2026-11-25 against
RFC-0858 v1.64.0.** The structure below was a pre-v1.3 snapshot: RFC-0858's hop record has
since become a **fixed wire structure** of **354 bytes**, and the hop index lives in it and
nowhere else. The rendering below was checked field for field against §2.7.2 at v1.64.0 and
still holds.

The **wire** layout is RFC-0858 §2.7.2's, and §2.7.2's field order is normative. This block
is a **readable rendering of that table**, not a Rust struct to be serialised: RFC-0858 §2.2's
`OnionHop` is the **logical** view, its declaration order is **not** the wire order, and it
**MUST NOT** be serialised field-by-field.

```text
offset  length  field                   (RFC-0858 §2.7.2)
     0       2  hop_index
     2      32  relay_gateway           gateway id of THIS hop
    34      32  transport_vector_root
    66      32  ephemeral_public_key
    98      96  inclusion_path          3 slots of 32 bytes
   194     128  encrypted_next_hop      96-byte ciphertext + 16-byte tag + 16 zero bytes
   322      32  hop_mac
            ---
            354 bytes total. The outer header (RFC-0858 §2.7.1) is 172 bytes.
```

### 11.2 Privacy Properties

**Corrected in 2026-11-22 against RFC-0858 v1.10.0.** The list below claimed three properties
RFC-0858 explicitly does **not** provide.

- **Per-relay knowledge isolation**: Each relay knows its own hop record and the next hop's
  record and gateway id — **not** the previous hop's gateway id, and the route **length** is
  public in the cleartext header (RFC-0858 §2.3, §2.7.2)
- **No forward secrecy**: the hop agreement is **ephemeral-static**, so a relay's static key
  compromise exposes that relay's past and future onion layers (RFC-0858 §3.3)
- **Cover traffic**: a **rate**, off by default, with no timing model and no volume equality —
  it does **not** resist traffic analysis (RFC-0858 §6.2, §6.3)
- **Route rotation**: Periodic route changes

---

## 12. PCE — Proof-Carrying Envelopes

**RFC:** 0859 | **Version:** v2.1.3 | **Files:** 9

### 12.1 Proof-Carrying Envelope

```rust
pub struct ProofCarryingEnvelope {
    pub envelope: DeterministicEnvelope,
    pub proof_system_id: u16,
    pub proof_commitment: [u8; 32],
    pub public_input_root: [u8; 32],
    pub proof_blob: Vec<u8>,
    pub execution_model: u16,
    pub parent_proof_commitment: Option<[u8; 32]>,
    pub proof_signature: [u8; 64],
}
```

### 12.2 Mission Proof Policy

```rust
pub struct MissionProofPolicy {
    pub network_id: u32,
    pub mission_id: [u8; 32],
    pub allowed_proof_systems: Vec<u16>,  // ProofSystemId identifiers
    pub require_aggregation: bool,
    pub max_proof_age: u64,               // logical timestamps
}
```

The shipped `MissionProofPolicy` has no `required_proof_types` field and no
`check_proof_type` method; RFC-0859 v2.1.3 specifies both as not shipped
(RFC-0859 §8.1).

---

## 13. PoRelay — Proof-of-Relay

**RFC:** 0860 | **Version:** v1.6.1 | **Files:** 13

### 13.1 Relay Metrics

| Metric       | Component         | Description                 |
| ------------ | ----------------- | --------------------------- |
| Bandwidth    | `bandwidth.rs`    | Data throughput measurement |
| Uptime       | `uptime.rs`       | Availability tracking       |
| Availability | `availability.rs` | Response rate               |
| Latency      | `score.rs`        | Response time               |
| Forwarding   | `forwarding.rs`   | Message forwarding rate     |

### 13.2 Trust Registry

```rust
pub struct RelayTrustEntry {
    pub relay_id: [u8; 32],
    pub trust_score: u64,
    pub bandwidth_class: BandwidthClass,
    pub uptime_pct: u8,
    pub last_attestation: u64,
    pub sybil_resistance: SybilResistance,
}
```

---

## 14. Cross-Module Dependencies

### 14.1 Dependency Matrix

| Module  | DOT | GDP | DGP | OCrypt | DPS | PCE | MON | DRS | DOM | ORR | PoRelay |
| ------- | --- | --- | --- | ------ | --- | --- | --- | --- | --- | --- | ------- |
| DOT     | —   |     |     |        |     |     |     |     |     |     |         |
| GDP     | ✓   | —   |     |        |     |     |     |     |     |     |         |
| DGP     | ✓   | ✓   | —   |        |     |     |     |     |     |     |         |
| OCrypt  | ✓   | ✓   |     | —      |     |     |     |     |     |     |         |
| DPS     | ✓   |     |     | ✓      | —   |     |     |     |     |     |         |
| PCE     | ✓   |     |     | ✓      | ✓   | —   |     |     |     |     |         |
| MON     | ✓   | ✓   | ✓   | ✓      |     |     | —   |     |     |     |         |
| DRS     | ✓   | ✓   | ✓   | ✓      |     |     | ✓   | —   |     |     | ✓       |
| DOM     | ✓   | ✓   | ✓   | ✓      |     |     | ✓   | ✓   | —   |     |         |
| ORR     | ✓   |     |     | ✓      |     |     |     | ✓   |     | —   | ✓       |
| PoRelay | ✓   | ✓   |     | ✓      | ✓   |     |     |     |     |     | —       |

### 14.2 Shared Types

All modules share these core types from `octo-core`:

- `[u8; 32]` — BLAKE3-256 hashes
- `[u8; 64]` — Ed25519 signatures
- `u64` — Logical timestamps (NOT wall-clock)
- `u16` — Platform type discriminants

---

## 15. Key Data Types

### 15.1 Platform Types (23 total)

**This table mirrors RFC-0850's Supported Platform Types table, and it is complete: RFC-0850
defines twenty-three platform types, `0x0001` (Telegram) to `0x0017` (UDP), and this table lists
all twenty-three.** (Corrected in v1.1.0: this table listed **twenty** and stopped at `0x0014`
(QQ), so **QUIC (`0x0015`)**, **TCP (`0x0016`)** and **UDP (`0x0017`)** were missing from it
altogether — a gap of three, and RFC-0858 §2.7.7 names all three: Webhook, NativeP2P, **QUIC**
and **TCP** are the four **Unlimited** carriers, and **UDP's 65535-byte** ceiling is one byte
below Matrix's 65536.)

| ID     | Platform  | Max Payload   | Fragment | Media |
| ------ | --------- | ------------- | -------- | ----- |
| 0x0001 | Telegram  | 4096B         | Yes      | Yes   |
| 0x0002 | Discord   | 2000B         | Yes      | Yes   |
| 0x0003 | Matrix    | 65536B        | Yes      | Yes   |
| 0x0004 | Nostr     | 65536B        | No       | No    |
| 0x0005 | Signal    | 65536B        | No       | No    |
| 0x0006 | IRC       | 512B          | Yes      | No    |
| 0x0007 | Slack     | 40000B        | Yes      | No    |
| 0x0008 | WhatsApp  | 65536B        | No       | No    |
| 0x0009 | Webhook   | Unlimited     | No       | No    |
| 0x000A | NativeP2P | Unlimited     | Yes      | No    |
| 0x000B | Bluetooth | 244B          | No       | No    |
| 0x000C | LoRa      | 242B          | Yes      | No    |
| 0x000D | WebRTC    | 65536B        | No       | No    |
| 0x000E | Bluesky   | 300 graphemes | Yes      | Yes   |
| 0x000F | Twitter   | 280 chars     | Yes      | Yes   |
| 0x0010 | Reddit    | 10000 chars   | No       | Yes   |
| 0x0011 | WeChat    | 2048 chars    | Yes      | Yes   |
| 0x0012 | DingTalk  | 20000 chars   | No       | No    |
| 0x0013 | Lark      | 30000 chars   | No       | Yes   |
| 0x0014 | QQ        | 2000 chars    | Yes      | Yes   |
| 0x0015 | QUIC      | Unlimited     | No       | No    |
| 0x0016 | TCP       | Unlimited     | No       | No    |
| 0x0017 | UDP       | 65535B        | Yes      | No    |

**Fragment** is DOT's carrier-level fragmentation (§9 of RFC-0850, and §8.5's
Carrier-Specific Fragmentation table): **QUIC** and **TCP** carry a DOT envelope in one
stream frame — QUIC's ceiling is Unlimited and RFC-0850 §8.5 says "Stream-level framing, no
fragmentation needed", and TCP's frame is length-prefixed with a 16 MB maximum — so neither
fragments; **UDP** does, because RFC-0850 §8.9.2 caps a datagram at 65535 bytes with a 1400-byte
practical limit and requires an envelope exceeding that to "be fragmented or sent via TCP".
**Media** is the platform's media capability, and none of the three has one.

---

## 16. Platform Adapter Ecosystem

### 16.1 Adapter Crates

**Twenty-three adapter crates, one per platform type in §15.1.** (Corrected in v1.1.0: this
table listed **nineteen** and omitted **NativeP2P**, **QUIC**, **TCP** and **UDP** — four
platform types the substrate implements and RFC-0850 defines, so the table and §15.1
disagreed with each other and with RFC-0863's "**23** platform adapters".)

**Lines** is the crate's total `.rs` lines under `src/`, and **Tests** is its count of
`#[test]` and `#[tokio::test]` functions — the same convention this document's header uses for
`octo-network`. (Corrected in v1.1.0: every one of the nineteen **Lines** figures and nine of
the nineteen **Tests** figures were the values of **2026-05-30** and had drifted; the header's
own totals were refreshed in RFC-0858's round 20 while these tables beside them were not.)

| Crate                    | Platform  | Lines  | Tests | Status         |
| ------------------------ | --------- | ------ | ----- | -------------- |
| `octo-adapter-telegram`  | Telegram  | 4,096  | 110   | Implemented    |
| `octo-adapter-discord`   | Discord   | 734    | 13    | Implemented    |
| `octo-adapter-matrix`    | Matrix    | 833    | 20    | Implemented    |
| `octo-adapter-whatsapp`  | WhatsApp  | 20,609 | 214   | Implemented    |
| `octo-adapter-bluesky`   | Bluesky   | 533    | 11    | Implemented    |
| `octo-adapter-twitter`   | Twitter   | 465    | 10    | Implemented    |
| `octo-adapter-reddit`    | Reddit    | 522    | 10    | Implemented    |
| `octo-adapter-wechat`    | WeChat    | 450    | 8     | Implemented    |
| `octo-adapter-dingtalk`  | DingTalk  | 426    | 11    | Implemented    |
| `octo-adapter-lark`      | Lark      | 459    | 9     | Implemented    |
| `octo-adapter-qq`        | QQ        | 444    | 9     | Implemented    |
| `octo-adapter-nostr`     | Nostr     | 788    | 18    | Implemented    |
| `octo-adapter-signal`    | Signal    | 452    | 8     | Implemented    |
| `octo-adapter-irc`       | IRC       | 3,377  | 57    | Implemented    |
| `octo-adapter-slack`     | Slack     | 455    | 13    | Implemented    |
| `octo-adapter-webhook`   | Webhook   | 659    | 18    | Implemented    |
| `octo-adapter-bluetooth` | Bluetooth | 581    | 15    | Stub — refuses |
| `octo-adapter-lora`      | LoRa      | 543    | 16    | Implemented    |
| `octo-adapter-webrtc`    | WebRTC    | 349    | 7     | Stub — refuses |
| `octo-adapter-p2p`       | NativeP2P | 527    | 15    | Stub — refuses |
| `octo-adapter-quic`      | QUIC      | 1,495  | 36    | Implemented    |
| `octo-adapter-tcp`       | TCP       | 441    | 12    | Implemented    |
| `octo-adapter-udp`       | UDP       | 296    | 5     | Implemented    |

### 16.2 Media Capability vs Implementation

| Platform  | Capability | upload_media | download_media | API                                  |
| --------- | ---------- | ------------ | -------------- | ------------------------------------ |
| Telegram  | ✅ Yes     | ✅ Done      | ✅ Done        | Bot API sendDocument/getFile         |
| Discord   | ✅ Yes     | ✅ Done      | ✅ Done        | Webhook multipart + attachment URLs  |
| Matrix    | ✅ Yes     | ✅ Done      | ✅ Done        | Matrix Media API                     |
| Bluesky   | ✅ Yes     | ✅ Done      | ✅ Done        | AT Protocol blob upload/sync.getBlob |
| Twitter   | ✅ Yes     | ✅ Done      | ✅ Done        | media/upload.json + pbs.twimg.com    |
| Lark      | ✅ Yes     | ✅ Done      | ✅ Done        | Lark image upload/download API       |
| Reddit    | ✅ Yes     | ✅ Done      | ✅ Done        | Reddit media/asset API               |
| WeChat    | ✅ Yes     | ✅ Done      | ✅ Done        | Official Account media API           |
| QQ        | ✅ Yes     | ✅ Done      | ✅ Done        | QQ Bot file upload                   |
| WhatsApp  | ❌ No      | Default      | Default        | Text only                            |
| Signal    | ❌ No      | Default      | Default        | Text only                            |
| IRC       | ❌ No      | Default      | Default        | Text only                            |
| Slack     | ❌ No      | Default      | Default        | Text only                            |
| Webhook   | ❌ No      | Default      | Default        | Stateless                            |
| Bluetooth | ❌ No      | Default      | Default        | BLE only                             |
| LoRa      | ❌ No      | Default      | Default        | Radio only                           |
| WebRTC    | ❌ No      | Default      | Default        | DataChannel only                     |
| NativeP2P | ❌ No      | Default      | Default        | libp2p gossipsub, text only          |
| QUIC      | ❌ No      | Default      | Default        | Raw stream, no media                 |
| TCP       | ❌ No      | Default      | Default        | Raw byte stream, no media            |
| UDP       | ❌ No      | Default      | Default        | Raw datagram, no media               |

---

## 17. Test Architecture

### 17.1 Test Layers

| Layer             | Description        | Coverage                                  |
| ----------------- | ------------------ | ----------------------------------------- |
| Unit tests        | Per-module tests   | 1,933+ tests                              |
| Integration tests | Cross-module tests | Envelope roundtrip, fragmentation, gossip |
| Platform tests    | Per-adapter tests  | Config, encode/decode, capabilities       |

### 17.2 Test Count by Module

| Module     | Tests    |
| ---------- | -------- |
| DOT (core) | 200+     |
| DGP        | 50+      |
| GDP        | 40+      |
| OCrypt     | 60+      |
| DPS        | 30+      |
| MON        | 40+      |
| DRS        | 30+      |
| DOM        | 20+      |
| ORR        | 25+      |
| PoRelay    | 30+      |
| Adapters   | 645      |
| **Total**  | **2578** |
