---
title: "RFC-0850: Deterministic Overlay Transport (DOT)"
status: Accepted
version: 2.2.0
created: 2026-05-25
updated: 2026-12-09
authors:
  - CipherOcto Core Team
related:
  - RFC-0843 (Networking): OCTO-Network Protocol
  - RFC-0009 (Process): Identity Management
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0008 (Process): Deterministic AI Execution Boundary
  - RFC-0102 (Numeric): Wallet Cryptography
---

# RFC-0850: Deterministic Overlay Transport (DOT)

## Status

Accepted (v2.2.0)

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

The CipherOcto Deterministic Overlay Transport (DOT) defines a consensus-safe overlay networking layer that transforms existing communication platforms (Telegram, Discord, Matrix, Signal, IRC, Nostr, Slack, WhatsApp, etc.) into interoperable overlay relay fabrics.

DOT provides:

- Deterministic message propagation across heterogeneous carriers
- Platform-agnostic transport abstraction
- Gateway federation with sovereign identity
- Consensus-isolated transport semantics
- Replay-safe distributed coordination
- Blockchain-verifiable routing
- Cross-platform group synchronization
- Censorship-resistant multi-carrier propagation

The key innovation: **existing communication platforms become transport carriers, not trust anchors.** CipherOcto consensus and identity remain sovereign and platform-independent. Platforms merely carry encrypted deterministic envelopes.

DOT extends RFC-0843 (OCTO-Network Protocol) by adding an overlay transport abstraction layer above libp2p, enabling participation through social platforms, encrypted messengers, and opportunistic networks in addition to native P2P.

## Dependencies

**Requires:**

- RFC-0843 (Networking): OCTO-Network Protocol — base networking primitives
- RFC-0009 (Process): Identity Management — sovereign identity model
- RFC-0126 (Numeric): Deterministic Serialization — canonical encoding
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution classes

> **Note:** RFC-0009 and RFC-0126 are currently in "Planned" status. Dependencies on these RFCs assume they will be Accepted before DOT implementation begins. If they are not Accepted by implementation time, the relevant specifications (identity key format, canonical serialization) MUST be inlined in this RFC.

**Optional:**

- RFC-0102 (Numeric): Wallet Cryptography — key pair format
- RFC-0851 (Networking): Gateway Discovery Protocol — gateway discovery
- RFC-0852 (Networking): Deterministic Gossip Protocol — propagation

## Design Goals

| Goal                          | Target                        | Metric                                                           |
| ----------------------------- | ----------------------------- | ---------------------------------------------------------------- |
| G1: Transport Abstraction     | 8+ platform types             | Telegram, Discord, Matrix, Nostr, Signal, IRC, Slack, WhatsApp   |
| G2: Deterministic Ordering    | 100% replay consistency       | Identical output from identical input across all implementations |
| G3: Consensus Isolation       | Zero platform leakage         | Platform metadata never affects consensus state                  |
| G4: Multi-Carrier Propagation | 3+ simultaneous carriers      | Single envelope propagates via multiple platforms concurrently   |
| G5: Gateway Federation        | 1000+ gateways                | Sublinear overhead scaling                                       |
| G6: Latency                   | <500ms overlay hop            | Measured from envelope injection to next-gateway delivery        |
| G7: Censorship Resistance     | Survive single-platform block | Automatic failover to alternate carriers                         |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can we use existing communication platforms as deterministic transport substrates for decentralized consensus?**

Research confirms feasibility through:

- **OpenClaw** demonstrates multi-channel federation across social platforms with channel adapters (see `docs/research/openclaw-architecture.md`)
- **IronClaw** provides a channel manager + WASM gateway model with 10+ LLM providers (see `docs/research/ironclaw-architecture.md`)
- **Hermes** implements platform adapters + gateway runtime for heterogeneous transport (see `docs/research/hermes-agent-architecture.md`)
- **9Router** provides translation/routing abstraction for multi-platform messaging (see `docs/research/9router-architecture.md`)
- **RFC-0843** already defines libp2p-based networking — DOT extends this with overlay transport

Existing platforms are inherently non-deterministic (unordered, eventually consistent, delay-variable, censorship-prone, duplication-prone). DOT isolates this non-determinism from consensus by introducing a deterministic envelope layer.

### WHY? — Why This Matters

Without DOT:

- CipherOcto is limited to native P2P — excludes billions of users on social platforms
- No censorship resistance — blocking libp2p blocks the entire network
- No opportunistic networking — cannot exploit available bandwidth across carriers
- No platform-parasitic infrastructure — must compete with platforms instead of colonizing them
- Limited federation — cannot bridge heterogeneous communication systems

DOT enables CipherOcto to become **transport-agnostic, censorship-resilient, and platform-parasitic** — operating above existing infrastructure as an overlay civilization layer.

### Relationship to RFC-0843

RFC-0843 defines the native P2P networking layer using libp2p. DOT extends this by:

1. Adding platform-agnostic transport abstraction (Telegram, Discord, etc.)
2. Defining deterministic envelope format for cross-platform propagation
3. Introducing gateway federation model for platform bridging
4. Isolating platform non-determinism from consensus ordering

DOT does NOT replace RFC-0843 — it complements it. Native libp2p remains the preferred transport; DOT adds alternative carriers for resilience and reach.

## Specification

### 1. System Architecture

```mermaid
flowchart TB
    subgraph Application["Application / Agent Runtime"]
        APP[Mission Coordination]
    end

    subgraph DOT["DOT Overlay Layer"]
        ENV[Deterministic Envelope]
        RT[Overlay Routing]
        GW[Gateway Federation]
    end

    subgraph Carriers["Platform Broadcast Domains"]
        TG[Telegram Groups]
        DC[Discord Channels]
        MX[Matrix Rooms]
        NS[Nostr Relays]
        SG[Signal Groups]
        IRC[IRC Channels]
        SL[Slack Channels]
        P2P[Native P2P / libp2p]
    end

    subgraph Internet["Internet Infrastructure"]
        NET[TCP/UDP/QUIC]
    end

    APP --> ENV
    ENV --> RT
    RT --> GW
    GW --> TG
    GW --> DC
    GW --> MX
    GW --> NS
    GW --> SG
    GW --> IRC
    GW --> SL
    GW --> P2P
    TG --> NET
    DC --> NET
    MX --> NET
    NS --> NET
    SG --> NET
    IRC --> NET
    SL --> NET
    P2P --> NET
```

### 2. Protocol Stack

DOT introduces a layered protocol stack above traditional Internet:

```text
Layer 6: Application / Agent Runtime
Layer 5: Mission Coordination Layer
Layer 4: DOT Overlay Routing
Layer 3: Gateway Federation Layer
Layer 2: Platform Broadcast Domains
Layer 1: Internet (TCP/UDP/QUIC)
```

Each layer is deterministic at its boundary. Layer 2 (Platform Broadcast Domains) is explicitly non-deterministic — DOT isolates this from layers 4-6.

### 3. Fundamental Concepts

#### 3.1 Broadcast Domain

A broadcast domain is any shared communication surface that can carry DOT envelopes.

**Supported Platform Types:**

| Platform Type | Identifier | Transport Mechanism                   | Max Payload              | Media Support | Attachment Limit    |
| ------------- | ---------- | ------------------------------------- | ------------------------ | ------------- | ------------------- |
| Telegram      | `0x0001`   | Bot API / Group messages              | 4096 bytes               |               |                     |
| Discord       | `0x0002`   | Webhook / Channel messages            | 2000 bytes               |               |                     |
| Matrix        | `0x0003`   | Room events / Federation              | 65536 bytes              |               |                     |
| Nostr         | `0x0004`   | Relay events (NIP-01)                 | 65536 bytes              |               |                     |
| Signal        | `0x0005`   | Group messages                        | 65536 bytes              |               |                     |
| IRC           | `0x0006`   | Channel PRIVMSG                       | 512 bytes                |               |                     |
| Slack         | `0x0007`   | Webhook / Channel API                 | 40000 bytes              |               |                     |
| WhatsApp      | `0x0008`   | WhatsApp Web protocol (whatsapp-rust) | 65536 bytes              |               |                     |
| Webhook       | `0x0009`   | HTTP POST callback                    | Unlimited                |               |                     |
| NativeP2P     | `0x000A`   | libp2p gossipsub                      | Unlimited                |               |                     |
| Bluetooth     | `0x000B`   | BLE mesh                              | 244 bytes                |               |                     |
| LoRa          | `0x000C`   | LoRa radio                            | 242 bytes                |               |                     |
| WebRTC        | `0x000D`   | DataChannel                           | 65536 bytes (negotiated) |               |                     |
| Bluesky       | `0x000E`   | AT Protocol posts                     | 300 graphemes (~221B)    | Yes           | Images (1MB)        |
| Twitter       | `0x000F`   | Twitter API v2 tweets                 | 280 chars (~206B)        | Yes           | Images (5MB)        |
| Reddit        | `0x0010`   | Reddit API posts/comments             | 10000 chars              | No            | Images (20MB)       |
| WeChat        | `0x0011`   | WeChat Official Account API           | 2048 chars               | Yes           | Images (10MB)       |
| DingTalk      | `0x0012`   | DingTalk robot webhook                | 20000 chars              | No            | None                |
| Lark          | `0x0013`   | Lark/Feishu bot API                   | 30000 chars              | No            | Images/Files (50MB) |
| QQ            | `0x0014`   | QQ Official Bot API                   | 2000 chars               | Yes           | Images (10MB)       |
| QUIC          | `0x0015`   | QUIC streams (RFC 9000)               | Unlimited                | —             | See §8.7            |
| TCP           | `0x0016`   | Raw TCP streams                       | Unlimited                | —             | See §8.8            |
| UDP           | `0x0017`   | Raw UDP datagrams                     | 65535 bytes              | —             | See §8.9            |

**Canonical Domain Identifier:**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
struct BroadcastDomainId {
    /// Platform type identifier (see table above)
    platform_type: u16,
    /// BLAKE3-256 of platform-specific group/channel/room identifier
    domain_hash: [u8; 32],
}
```

**Determinism Requirement:** `domain_hash` MUST be computed from the canonical platform identifier string (e.g., `"telegram:-1001234567890"`, `"discord:channel:9876543210"`) using BLAKE3-256. Platform-specific ID formats MUST be normalized to lowercase, trimmed strings before hashing.

#### 3.2 Overlay Gateway Node (OGN)

A gateway node bridges one or more broadcast domains into CipherOcto DOT.

**Gateway Roles:**

| Role                | Function                             | Token Incentive        |
| ------------------- | ------------------------------------ | ---------------------- |
| Edge Gateway        | Connects to external platform        | OCTO-B (bandwidth)     |
| Relay Gateway       | Re-broadcasts envelopes              | OCTO-B (bandwidth)     |
| Consensus Gateway   | Participates in block production     | OCTO-N (node ops)      |
| Archive Gateway     | Historical retention                 | OCTO-S (storage)       |
| Stealth Gateway     | Privacy-preserving transport         | OCTO-B (bandwidth)     |
| Translation Gateway | Converts protocol/platform semantics | OCTO-O (orchestration) |

**Gateway Identity (extends RFC-0009):**

```rust
#[derive(Clone, Debug)]
struct GatewayIdentity {
    /// Unique gateway identifier (32 bytes, derived from public key)
    gateway_id: [u8; 32],
    /// Ed25519 public key (per RFC-0009)
    public_key: [u8; 32],
    /// Network identifier
    network_id: u32,
    /// Gateway class (Edge, Relay, Consensus, Archive, Stealth, Translation)
    gateway_class: GatewayClass,
    /// Epoch when gateway was created
    creation_epoch: u64,
    /// Supported platform types (bitmask)
    supported_platforms: u64,
    /// Gateway capabilities (bitmask)
    capabilities: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum GatewayClass {
    Edge = 0x0001,
    Relay = 0x0002,
    Consensus = 0x0003,
    Archive = 0x0004,
    Stealth = 0x0005,
    Translation = 0x0006,
}

/// Bitmask for gateway role capabilities (a gateway can serve multiple roles)
#[repr(u64)]
enum GatewayRoleFlags {
    Edge = 0x0001,
    Relay = 0x0002,
    Consensus = 0x0004,
    Archive = 0x0008,
    Stealth = 0x0010,
    Translation = 0x0020,
}
```

**Determinism Requirement:** `gateway_id` MUST be derived as `BLAKE3-256(public_key || network_id || creation_epoch)`. This ensures deterministic derivation from identity material.

#### 3.3 Deterministic Envelope (DEN)

All messages transported through DOT MUST use a canonical deterministic envelope.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct DeterministicEnvelope {
    /// Protocol version (current: 1)
    version: u16,
    /// Network identifier
    network_id: u32,
    /// Message type (see Section 3.4)
    message_type: u16,

    /// Globally unique envelope identifier
    envelope_id: [u8; 32],
    /// Mission identifier (zero if not mission-scoped)
    mission_id: [u8; 32],

    /// Source peer identifier (per RFC-0009)
    source_peer: [u8; 32],
    /// Gateway that first injected this envelope
    origin_gateway: [u8; 32],

    /// Logical timestamp (NOT wall-clock — see Section 5)
    logical_timestamp: u64,
    /// Maximum hop count before discard
    ttl_hops: u16,

    /// BLAKE3-256 of canonical payload bytes
    payload_hash: [u8; 32],

    /// Merkle root of route trace (for replay verification)
    /// Populated when E2E flag (0x0008) is set.
    /// Route trace = ordered list of (gateway_id, logical_timestamp) pairs the envelope has traversed.
    /// Merkle leaves = BLAKE3-256(gateway_id || logical_timestamp), sorted by hop order.
    /// If E2E flag is not set, this field MUST be [0x00; 32].
    route_trace_root: [u8; 32],

    /// Protocol flags (bitmask, see EnvelopeFlags)
    flags: u64,

    /// Ed25519 signature over canonical envelope bytes
    signature: [u8; 64],
}

/// Flag values for DeterministicEnvelope.flags
#[repr(u64)]
enum EnvelopeFlags {
    /// Payload is encrypted (RFC-0853 OCrypt)
    ENCRYPTED = 0x0001,
    /// Envelope is sealed (sender identity hidden from intermediaries)
    SEALED = 0x0002,
    /// Payload is obfuscated (anti-fingerprinting)
    OBFUSCATED = 0x0004,
    /// End-to-end encryption envelope (E2E key exchange)
    E2E = 0x0008,
    /// Stealth mode (minimal metadata, anti-traffic-analysis)
    STEALTH = 0x0010,
    /// All other flags are reserved and MUST be ignored on receipt
}
```

**Note:** Implementations MAY define additional flags above 0x0010 for platform-specific features.

**Envelope ID Derivation:**

```text
envelope_id = BLAKE3-256(
    network_id ||
    message_type ||
    source_peer ||
    origin_gateway ||
    logical_timestamp ||
    payload_hash
)
```

**Note:** `version` is excluded from `envelope_id` derivation to ensure envelope identity remains stable across protocol version upgrades. The version field is present in the envelope header for parsing purposes but does not affect the envelope's canonical identity.

**Canonical Serialization:** All envelope fields MUST be serialized using RFC-0126 Deterministic Canonical Serialization (DCS). Field order is fixed as declared in the struct. Multi-byte integers are big-endian. No padding, no alignment holes.

#### 3.4 Message Types

```rust
#[repr(u16)]
enum MessageType {
    /// Application message
    Message = 0x0001,
    /// Command/coordination
    Command = 0x0002,
    /// Mission signal
    MissionSignal = 0x0003,
    /// State update
    StateUpdate = 0x0004,
    /// Heartbeat/liveness
    Heartbeat = 0x0005,
    /// Consensus fragment (block, attestation)
    ConsensusFragment = 0x0006,
    /// Route announcement
    RouteAnnouncement = 0x0007,
    /// Gateway advertisement (GDP)
    GatewayAdvertisement = 0x0008,
    /// Gossip object (DGP)
    GossipObject = 0x0009,
    /// Proof submission
    ProofSubmission = 0x000A,
    /// Discovery request/response
    Discovery = 0x000B,
}
```

### 4. Deterministic Boundary Rules

This is the most critical section of DOT.

#### 4.1 Platforms Are Non-Deterministic

External platforms MUST be treated as:

- **Unordered** — message arrival order is not guaranteed
- **Eventually consistent** — state converges but timing is undefined
- **Delay-variable** — latency ranges from ms to minutes
- **Censorship-prone** — platforms may block, throttle, or filter
- **Duplication-prone** — messages may be delivered multiple times
- **Mutable** — platform may modify metadata, timestamps, formatting

**Invariant:** Platform ordering MUST NEVER define consensus ordering.

#### 4.2 Consensus Boundary

Consensus exists ONLY after the following deterministic pipeline:

```text
Envelope Validation
  → Signature Verification
  → Canonical Deserialization (RFC-0126)
  → Replay Window Check
  → Logical Timestamp Ordering
  → Block Inclusion Candidate
```

Each step MUST be deterministic across all implementations given identical inputs.

#### 4.3 Transport Isolation Rule

Platform-specific metadata MUST NEVER affect consensus.

**Forbidden in consensus state:**

- Discord message IDs
- Telegram timestamps
- Slack thread IDs
- Matrix event IDs
- Platform usernames or display names
- Platform-specific formatting or markup
- Transport-layer headers

**Allowed outside consensus:**

- Opaque transport metadata (for debugging, analytics)
- Platform-specific display formatting (UI layer only)
- Transport performance metrics (non-consensus)

#### 4.4 Execution Class Mapping (per RFC-0008)

| DOT Component              | Execution Class                   | Rationale                                 |
| -------------------------- | --------------------------------- | ----------------------------------------- |
| Envelope serialization     | Class A (Protocol Deterministic)  | Consensus-critical                        |
| Signature verification     | Class A                           | Consensus-critical                        |
| Logical timestamp ordering | Class A                           | Consensus-critical                        |
| Route scoring algorithm    | Class A                           | Deterministic scoring only (see RFC-0856) |
| Route discovery/selection  | Class B (Deterministic Off-Chain) | May use configurable timeouts             |
| Gateway discovery          | Class B                           | Configurable timeouts                     |
| Platform adapter I/O       | Class C (Probabilistic)           | Inherently non-deterministic              |
| Message delivery           | Class C                           | Platform-dependent timing                 |

**Clarification:** "Route scoring algorithm" (the deterministic computation of route scores from inputs) is Class A. "Route discovery/selection" (finding available routes, probing connectivity) is Class B because it may involve timeouts and retries. The scoring MUST be deterministic; the discovery process does not need to be.

#### 4.5 Error Types

DOT defines a unified error taxonomy for cross-RFC compatibility:

```rust
#[derive(Clone, Debug)]
enum DotError {
    // Envelope errors
    InvalidSignature { envelope_id: [u8; 32] },
    ReplayDetected { envelope_id: [u8; 32], first_seen: u64 },
    CanonicalizationFailed { reason: &'static str },
    EnvelopeTooLarge { size: usize, max: usize },
    InvalidEnvelopeId { expected: [u8; 32], computed: [u8; 32] },

    // Fragmentation errors
    FragmentTimeout { envelope_id: [u8; 32], received: u16, total: u16 },
    FragmentDuplicate { envelope_id: [u8; 32], index: u16 },
    FragmentIndexOutOfBounds { index: u16, total: u16 },

    // Gateway errors
    UnknownGateway { gateway_id: [u8; 32] },
    GatewayCapacityExceeded { gateway_id: [u8; 32] },
    UnsupportedPlatform { platform_type: u16 },

    // Routing errors
    RouteNotFound { destination: [u8; 32] },
    RouteExpired { route_id: [u8; 32] },
    TtlExceeded { envelope_id: [u8; 32], ttl: u16 },

    // Platform adapter errors
    PlatformAdapterError { platform: u16, detail: &'static str },
    RateLimitExceeded { platform: u16, retry_after: u64 },
    PlatformUnavailable { platform: u16 },
}
```

**Implementation Note:** The error taxonomy above is the normative specification. Implementations MAY consolidate variants into fewer types as long as the error semantics are preserved.

### 5. Logical Timestamp Model

DOT uses logical timestamps independent of wall-clock time.

#### 5.1 Overlay Sequence Numbers

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
struct OverlaySequence {
    /// Network epoch (consensus-derived)
    epoch: u64,
    /// Gateway that generated the sequence
    gateway: [u8; 32],
    /// Monotonically increasing counter per gateway per epoch
    monotonic_counter: u64,
}
```

**Ordering Rule:** Envelopes are ordered by `(epoch, monotonic_counter, gateway_id)` where `gateway_id` is the lexicographic byte ordering of the gateway identifier.

#### 5.2 Conflict Resolution

If multiple gateways inject the same payload (identical `payload_hash`):

```text
FIRST_VALID_HASH_WINS
```

Deterministically ordered by: `(payload_hash, gateway_id)` — lowest lexicographic `gateway_id` wins.

#### 5.3 Clock Drift Isolation

Physical timestamps are advisory only. Consensus ordering MUST remain independent of:

- NTP synchronization
- Platform-provided timestamps
- Local system clock
- Timezone differences

### 6. Gateway Federation Model

#### 6.1 Multi-Homing

A gateway MAY connect to multiple broadcast domains simultaneously.

```text
Example:
  Telegram Group A ──┐
  Discord Channel B ──┼── Gateway G1 ── DOT Mesh
  Matrix Room C ──────┘
```

All three domains carry identical overlay traffic. Loss of any single domain does not affect delivery.

#### 6.2 Overlay Route Graph

```text
Domain → Edge Gateway → DOT Mesh → Edge Gateway → Domain
```

This creates a platform-independent overlay topology. The DOT Mesh is the logical network formed by interconnected gateways.

#### 6.3 Gateway Capacity Declaration

Gateways MUST declare their capacity for deterministic routing:

```rust
#[repr(C)]
struct GatewayCapacity {
    /// Maximum envelopes per second
    max_throughput: u32,
    /// Number of connected broadcast domains
    domain_count: u16,
    /// Supported platform types (bitmask)
    platform_mask: u64,
    /// Storage capacity class (0-255)
    storage_class: u8,
    /// Bandwidth class (0-255)
    bandwidth_class: u8,
}
```

### 7. Routing Architecture

#### 7.1 Logical vs Physical Routing

DOT separates:

| Layer    | Responsibility             | Determinism       |
| -------- | -------------------------- | ----------------- |
| Physical | Actual transport platform  | Non-deterministic |
| Logical  | CipherOcto overlay routing | Deterministic     |

A logical route MUST remain stable even if physical carriers change.

#### 7.2 Deterministic Route Selection

Gateways MUST compute routes deterministically from:

- `mission_id`
- `destination_peer`
- `network_epoch`
- `gateway_weights` (trust scores, capabilities)
- `transport_capabilities`

Routes MUST NOT depend on:

- Latency measurements
- Local heuristics
- Nondeterministic timing
- CPU load or memory pressure

#### 7.3 Route Commitment

> **This is NOT RFC-0858's route commitment (noted in v1.4.0).** RFC-0858 §2.6 defines a
> `RouteCommitment` with a **different** structure, a **different** preimage and a
> **different** purpose: RFC-0850's commitment here is a **public, recomputable** replay
> check over the gateway sequence and the weights, while RFC-0858's is **source-local** — it
> binds source-local diversity scores, it travels nowhere, and **no peer recomputes it**
> (RFC-0858 §2.6). The two share a name and nothing
> else.

Each route produces a commitment:

```rust
#[repr(C)]
struct RouteCommitment {
    /// Hash of the gateway sequence
    gateway_sequence_hash: [u8; 32],
    /// Hash of deterministic weights used
    weights_hash: [u8; 32],
    /// Network epoch
    epoch: u64,
    /// Commitment = BLAKE3-256(gateway_sequence_hash || weights_hash || epoch)
    commitment: [u8; 32],
}
```

This allows replay verification — given the same inputs, all nodes derive identical routes.

### 8. Platform Translation Layer (PTL)

The PTL converts heterogeneous platform semantics into canonical DOT semantics.

#### 8.1 Canonical Event Types

All platforms normalize into:

```rust
#[repr(u16)]
enum CanonicalEvent {
    Message = 0x0001,
    Command = 0x0002,
    MissionSignal = 0x0003,
    StateUpdate = 0x0004,
    Heartbeat = 0x0005,
    ConsensusFragment = 0x0006,
    RouteAnnouncement = 0x0007,
}
```

#### 8.2 Platform Adapter Contract

Each adapter MUST implement the following trait:

```rust
#[async_trait]
trait PlatformAdapter: Send + Sync {
    /// Send a complete DOT message (envelope + payload) to the platform.
    ///
    /// The `envelope` carries routing metadata (envelope_id, mission_id, source_peer, etc.).
    /// The `payload` carries the actual data being transmitted.
    /// Adapters encode both for platform-specific transport (see §8.6).
    async fn send_message(
        &self,
        domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError>;

    /// Receive raw messages from the platform.
    async fn receive_messages(
        &self,
        domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError>;

    /// Convert platform-specific message to canonical envelope.
    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError>;

    /// Report platform capabilities.
    fn capabilities(&self) -> CapabilityReport;

    /// Compute deterministic domain identifier.
    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId;

    /// Platform type discriminant.
    fn platform_type(&self) -> PlatformType;

    /// Check replay protection (optional, default: no check).
    fn replay_protection(&self, _envelope_id: &[u8; 32]) -> bool { true }

    /// Health check (optional, default: healthy). Async for real liveness probes.
    async fn health_check(&self) -> Result<(), PlatformAdapterError> { Ok(()) }

    /// Graceful shutdown (optional, default: no-op). Async for flushing pending messages.
    async fn shutdown(&self) -> Result<(), PlatformAdapterError> { Ok(()) }

    /// Return the bot's own handle/identity on this platform.
    ///
    /// Used by the gateway to drop self-authored messages and prevent
    /// relay loops (ZeroClaw pattern: `self_handle()` + `drop_self_messages()`).
    ///
    /// Returns `None` by default (no self-loop protection).
    /// Adapters that handle inbound traffic MUST override this.
    fn self_handle(&self) -> Option<String> { None }
}
```

#### 8.3 Plugin ABI

Platform adapters MAY be loaded dynamically at runtime as shared libraries (`.so`/`.dylib`/`.dll`) or WASM modules.

**cdylib ABI** — First-party Rust adapters compile to `cdylib` and export:

```rust
/// ABI version for forward compatibility. Current: 1.
#[no_mangle]
pub extern "C" fn adapter_version() -> u32;

/// PlatformType discriminant this adapter handles.
#[no_mangle]
pub extern "C" fn platform_type() -> u16;

/// Create adapter instance. Returns opaque pointer.
/// Config is JSON bytes passed from gateway configuration.
/// Returns null if config is null/empty or creation fails.
#[no_mangle]
pub extern "C" fn create_adapter(config: *const u8, config_len: usize) -> *mut ();

/// Destroy adapter instance. Takes ownership and frees memory.
#[no_mangle]
pub extern "C" fn destroy_adapter(adapter: *mut ());
```

**WASM ABI** — Community adapters compile to WASM with equivalent exports:

```text
export "adapter" fn adapter_version() -> u32;
export "adapter" fn platform_type() -> u16;
export "adapter" fn create(config_ptr: *const u8, config_len: i32) -> i32;
export "adapter" fn destroy(instance_id: i32);
export "adapter" fn send(domain_ptr: *const u8, env_ptr: *const u8, env_len: i32) -> i32;
export "adapter" fn receive(domain_ptr: *const u8) -> i32;
```

WASM adapters are sandboxed — all I/O goes through host functions (`http_request`, `log`, `current_epoch`). WASM adapters cannot access filesystem, network, or environment directly.

**ABI Versioning** — If `adapter_version()` returns 0, the adapter is rejected. If the version is older than the host, the adapter loads with graceful degradation (newer methods return `UnsupportedOperation`). If the version is newer, the adapter loads but the host may not call newer methods.

#### 8.4 Adapter Lifecycle

Gateways manage adapter lifecycle:

1. **Discovery** — Scan configured directories for adapter plugins (`.so`/`.wasm` files)
2. **Loading** — Call `adapter_version()` and `platform_type()` to validate, then `create_adapter()` with JSON config
3. **Capabilities** — Call `capabilities()` to build carrier table (max payload, rate limits, fragmentation support)
4. **Health Check** — Periodic liveness probe (default: 60s). Failed adapters remain in registry but are removed from active carrier table
5. **Shutdown** — Graceful teardown, flush pending messages

#### 8.5 Carrier-Specific Fragmentation

When an envelope exceeds the adapter's `max_payload_bytes`, **the adapter** fragments it per Section 9, using the fragment frame codec (§9.5). The gateway cannot: `PlatformAdapter` exposes no fragment ingress — its only carrier method takes a complete `DeterministicEnvelope`, and every envelope is a fixed 282 bytes, so a gateway calling `send_message` repeatedly would produce duplicate delivery rather than fragmentation. (This sentence said "the gateway fragments it" until v1.13.0; see §R-Frag-6.)

Carrier-specific considerations:

**A carrier's only framing input is its frame budget, in characters.** An adapter calls `frame_message` (§9.5) with the message and that budget, and receives the frames to transmit. It does not select a mode, and it does not size a chunk itself. Base64 is ASCII, so a character budget and a byte budget coincide, and one budget type serves every carrier regardless of which unit its platform documents its limit in.

The budget is what the carrier accepts for one frame, after the carrier's own per-item overhead is subtracted — IRC's `PRIVMSG <channel> :` prefix and CRLF, a serial line terminator, a post's surrounding JSON. An adapter that ignores its own overhead will produce frames its carrier rejects.

The four carriers whose budget sits below the fixed 382-character `DOT/1/` frame, and therefore fragment a bare envelope:

| Carrier   | Frame budget | Frames for a bare envelope |
| --------- | ------------ | -------------------------- |
| Bluetooth | 244 chars    | 2                          |
| LoRa      | 242 chars    | 2                          |
| Twitter   | 280 chars    | 2                          |
| Bluesky   | 300 chars    | 2                          |

Every other carrier's budget exceeds 382 characters, so a bare envelope fits one frame and no fragmentation occurs. A carrier's budget is its adapter's declared ceiling; where that declaration and this RFC's former table disagreed, the divergence is tracked as an open mission rather than papered over here, because this RFC cannot verify a platform's published limit.

**The former per-carrier "Fragment Strategy" column is withdrawn.** It described five mechanisms — sequence markers, multi-advertisement reassembly, document attachment, DataChannel fragmentation, duty-cycle awareness — of which the tree implemented one, and it implied each carrier had a bespoke strategy to discover. §9.5's single codec replaces all of them. A carrier that also offers a native upload may use `DOT/2/` (§9.4) as an optimization, but MUST fall back to the universal frames.

#### 8.6 Payload Encoding

**What is framed.** A DOT message is `envelope_wire || payload`: the envelope's 282 canonical wire bytes followed by the mesh payload bytes, concatenated. `payload_hash` in the envelope commits to the payload, so a message that omits it carries a commitment no receiver can check. The concatenation is the unit that is framed, budgeted and reassembled.

**Two frame forms, one codec, one entry point.**

```text
DOT/1/{base64}       → the whole message in a single frame
DOT/F/{base64_frag}  → one fragment of a message that did not fit one frame
DOT/2/{msg_id}       → optional native upload reference (§9.4), with mandatory fallback
```

An adapter MUST obtain its frames from `frame_message` (§9.5) and MUST NOT construct a frame itself. It supplies the message bytes and **one number** — the carrier's frame budget in characters — and receives the frames to transmit. `frame_message` emits a single `DOT/1/` frame when the message fits the budget and `DOT/F/` fragments when it does not. The adapter does not choose between them and does not need to know which it received: a receiver accepts both.

**Mode selection is withdrawn.** Until v2.0.0 this section specified a four-rung ladder keyed on `capabilities.supports_raw_binary`, `payload.len() <= max_text_bytes`, `capabilities.supports_upload` and `capabilities.supports_fragmentation`. It was wrong in three ways, and the tree's implementation of it is the evidence:

- **It measured the wrong quantity.** It compared the _mesh payload_ length against a text ceiling, while the frame that must fit also carries a fixed 282-byte envelope. A 100-byte payload on a 512-byte carrier selected text mode, and the frame was 382 characters before the payload was even considered.
- **It was implemented once and called by one adapter.** `dot::transport::select_mode` had exactly one non-test caller across twenty-five adapters; the other twenty-four each made their own encoding decision, which is why the tree grew five distinct receive-side payload conventions.
- **Its capability predicates did not mean what it assumed.** `supports_fragmentation` was `true` in thirteen adapters of which five fragment; in the rest it meant "falls back to a file upload". A ladder keyed on it selected a mode the adapter could not perform.

A budget comparison cannot fail in any of those ways, which is why it replaces the ladder rather than extending it.

**`RAW/{binary}` is withdrawn.** No adapter ever emitted it, and `detect_mode` had no branch for it. Binary carriers — QUIC, WebRTC, TCP, UDP, webhook, gossipsub — carry the same message bytes under their own framing, which is a transport concern and not a DOT encoding mode. They are not ceiling-constrained, so they need no fragmentation; where one becomes constrained, §9.5's codec applies to it unchanged.

**Determinism guarantee**: The frame form does NOT affect envelope identity. A message reassembled from fragments is byte-identical to the same message carried whole, and `payload_hash` verification is what makes that checkable.

**Fallback**: If native upload fails, adapters MUST fall back to the universal frames.

### 9. Envelope Fragmentation

For platforms with payload size limits, envelopes MAY be fragmented.

#### 9.1 Fragment Structure

```rust
struct EnvelopeFragment {
    /// First 16 bytes of the message's envelope_id; groups its fragments
    set_id: [u8; 16],
    /// Fragment index (0-based)
    fragment_index: u16,
    /// Total fragment count
    fragment_total: u16,
    /// Fragment payload bytes
    payload: Vec<u8>,
}
```

`#[repr(C)]` is deliberately absent. It does not fix the layout of a type containing a `Vec`, so it never specified a wire format; §9.5 does.

**The header carries no hash of the message.** Until v2.0.0 it carried `envelope_hash`, a BLAKE3-256 over the complete envelope. That was redundant and expensive:

- **Redundant.** A reassembled message is verified by `DeterministicEnvelope::verify`, which recomputes `envelope_id` from the envelope's own canonical fields and checks the Ed25519 signature over them. An unkeyed hash over the same bytes is a strictly weaker check of the same property. Every adapter routes `canonicalize` through `verify`, which is the condition that makes the removal safe.
- **Expensive.** Thirty-two bytes of hash plus thirty-two of id made the header 68 bytes, which base64-encodes to 98 characters — 40% of a 244-character Bluetooth frame, and enough to force three frames where two suffice.

**Why the set id is 16 bytes.** `envelope_id` is a BLAKE3-256 over canonical envelope fields, so it is not attacker-chosen, only attacker-grindable. A collision would merge two messages' fragments into one partial set, whose bytes then fail `from_wire_bytes` and `verify` — the scheme fails closed, but a _reachable_ collision would turn that into a denial of service against an in-flight message. 128 bits puts a collision at roughly 2^128 evaluations, which is not reachable. An 8-byte id would have kept every carrier at the same frame count, so 16 bytes buys the margin at no cost and the smaller id was rejected.

#### 9.2 Fragmentation Rules

1. Fragments MUST be self-describing (include `set_id`, `fragment_index`, `fragment_total`)
2. Fragment payloads MUST NOT exceed platform maximum minus fragment header size
3. Reassembly MUST wait for all fragments within a configurable timeout (default: 30s, min: 5s, max: 300s)
4. Partial reassembly MUST be discarded on timeout
5. Reassembly order is deterministic: fragments are ordered by `fragment_index`

#### 9.3 Deterministic Reassembly

Given identical fragment sets, all nodes MUST reassemble to identical envelope bytes. Reassembly concatenates fragment payloads in `fragment_index` order.

#### 9.4 Dual-Mode Transport

For platforms supporting native file upload (Telegram, Discord, Matrix), envelopes MAY be sent via platform media API instead of base64 text. The `DOT/2/{msg_id}` format references an uploaded file by platform message ID.

**Determinism guarantee**: Transport mode does NOT affect envelope identity. `payload_hash` verification ensures reassembled bytes are identical regardless of transport mode.

**Fallback**: If native upload fails, adapters MUST fall back to base64 text mode (`DOT/1/`).

#### 9.5 Fragment Wire Layout and Frame Budget

**Added in v1.13.0.** §9.1 specifies a Rust `struct`, which is not a wire format: `#[repr(C)]` does not fix the layout of a type containing a `Vec`, and two implementations reading §9.1 alone could serialize the same fragment to different bytes and be unable to interoperate. This section fixes the layout.

A fragment's canonical serialization is §9.1's field order, with both `u16` fields big-endian:

```text
set_id           16 bytes
fragment_index   u16, big-endian
fragment_total   u16, big-endian
payload          remaining bytes
```

The header is therefore a fixed **20 bytes**, followed by the payload. The frame form is §8.6's `DOT/F/{base64_frag}`, where `{base64_frag}` is the **URL-safe, unpadded** base64 of the serialization above — the same engine `DOT/1/` uses.

**The frame budget is measured in encoded frame characters.** Base64 is ASCII, so one character is one byte, and a single budget type serves both the carriers whose ceiling is stated in bytes and those whose ceiling is stated in characters.

Sizing a fragment payload from a budget of `c` characters **available after the `DOT/F/` prefix** MUST use:

```text
n_max = 3 * floor(c / 4)
```

and the payload is `n_max - 20`. The tempting `floor(3 * c / 4)` is **wrong and overshoots**: unpadded base64 maps `n` bytes to `4 * ceil(n / 3)` characters, so at `c = 6` it yields `n = 4`, which encodes to 8 characters — two over the budget. `3 * floor(c / 4)` yields `n = 3`, which encodes to 4.

A budget too small to hold the prefix, the 20-byte header and one payload byte MUST be refused rather than clamped. That minimum is **34 characters**: the 6-character prefix plus `4 * ceil(21 / 3) = 28`.

**On a public platform, fragments MUST be posted as ordinary independent posts.** An adapter MUST NOT reply-chain them, MUST NOT rely on the platform's thread or ordering structure to convey `fragment_index`, and MUST NOT require a receiver to consult platform metadata to reassemble. §9.1's self-describing requirement is what makes this possible: each fragment carries its own `set_id`, `fragment_index` and `fragment_total`, so a receiver reassembles from the posts alone and needs nothing from the platform's own sequencing.

The consequence is deliberate. A carrier whose ceiling is below the fixed frame length turns one DOT message into several posts that are individually meaningless to a human reader, and only a DOT-aware receiver reassembles them. That is the trade this section chooses: no social semantics are invented, and reassembly does not become hostage to a platform that may reorder, delete or truncate posts.

An adapter MUST emit a reassembled message as a `DOT/1/` frame, so that `canonicalize` verifies it through the path that already exists rather than a second one.

#### 8.7 QUIC Transport Profile

QUIC (RFC 9000) is the preferred native transport for DOT gateways. It provides multiplexed streams, 0-RTT connection establishment, built-in encryption (TLS 1.3), and connection migration — all critical for overlay gateway federation.

##### 8.7.1 Platform Registration

QUIC uses `PlatformType::Quic = 0x0015`. Domain identifiers follow the standard `BroadcastDomainId` scheme:

```text
domain_hash = BLAKE3-256("quic:" || canonical_peer_id)
```

Where `canonical_peer_id` is the gateway's Ed25519 public key encoded as lowercase hex.

##### 8.7.2 Connection Establishment

QUIC connections between gateways follow a two-layer model:

```text
┌─────────────────────────────────────────────┐
│ Overlay Session (RFC-0853 §5) [OPTIONAL]    │
│ X25519 → HKDF-BLAKE3 → ChaCha20-Poly1305   │
│ Mission-scoped encryption only               │
├─────────────────────────────────────────────┤
│ QUIC Transport Session (TLS 1.3) [REQUIRED] │
│ Certificate-based or raw public key auth     │
│ 0-RTT resumption via session tickets         │
├─────────────────────────────────────────────┤
│ UDP                                          │
└─────────────────────────────────────────────┘
```

**Layer responsibilities:**

| Layer              | Handles                                                                                                       | Key Exchange                    | Forward Secrecy                                                                                                                                                                                                                                                                                                                                                   |
| ------------------ | ------------------------------------------------------------------------------------------------------------- | ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| QUIC (TLS 1.3)     | Transport session, connection migration, congestion control, mutual authentication                            | TLS 1.3 ECDHE (X25519 or P-256) | Per-connection key rotation                                                                                                                                                                                                                                                                                                                                       |
| Overlay (RFC-0853) | Mission-scoped encryption, onion hop keys, relay authentication (OPTIONAL — only when mission context exists) | X25519 ephemeral                | **Per-message** ephemeral keys for the onion path (RFC-0858 §3.1 step 2a: the source's per-hop ephemeral MUST be fresh for every message). The hop agreement is nevertheless **ephemeral-static**, so this row's forward-secrecy column is **not** the onion's: a relay's static key compromise exposes that relay's past and future onion layers (RFC-0858 §3.3) |

**Handshake sequence:**

1. **QUIC handshake** — Standard TLS 1.3 handshake. Server authenticates via one of:
   - **Raw public key** (RFC 7250): Ed25519 public key passed directly in TLS handshake. Preferred for gateways with Ed25519 identity keys — no X.509 infrastructure needed.
   - **Self-signed X.509 certificate**: Gateway generates an X.509 certificate signed by its own Ed25519 key. Client validates the certificate's public key against the GDP-registered gateway identity (RFC-0851).
   - **CA-signed certificate**: For public gateways with PKI infrastructure.

   Client validates the remote identity against the known gateway registry (GDP, RFC-0851). GDP provides the Ed25519 public key for each registered gateway; the client verifies the TLS handshake identity matches.

   **Unknown gateways:** If the connecting peer is NOT in the GDP registry, the gateway accepts the connection but marks the peer as `Unverified`. Unverified peers can exchange heartbeats and capability messages but MUST NOT receive mission traffic, route advertisements, or onion relay data. The gateway MAY promote an unverified peer to `Trusted` after GDP registration completes (see RFC-0851 §4.2).

2. **Overlay session establishment** (OPTIONAL — required only for mission-scoped operations) — After QUIC handshake completes, if the connection will carry mission traffic, both parties execute RFC-0853 §5 mutual authentication over the control stream:
   - Exchange ephemeral X25519 public keys
   - Compute shared secret: `X25519(ephemeral_secret, remote_ephemeral_public)`
   - Derive session key: `HKDF-BLAKE3(shared_secret, "ocrypt:session:v1", ephemeral_a || ephemeral_b)`
   - Sign transcript: `Ed25519_sign(long_term_secret, ephemeral_a || ephemeral_b || session_key)`
   - Verify remote signature against GDP-registered identity
   - **Timeout:** Overlay session establishment MUST complete within 10 seconds. If the handshake does not finish, the connection is closed with `HandshakeTimeout`.
3. **Session ready** — Both parties now have a mutually authenticated QUIC connection (and optionally a forward-secret overlay session for mission traffic).

For pure gateway-to-gateway forwarding (route advertisements, heartbeats, capability negotiation), the QUIC TLS 1.3 session alone is sufficient. The overlay session is only needed when mission-scoped keys are required (ORR onion hops, mission gossip, consensus fragments).

**0-RTT data:** Clients MAY send envelopes in 0-RTT data (QUIC early data). 0-RTT envelopes MUST go through replay protection (RFC-0853 §7) before processing. 0-RTT data is NOT forward-secret — this is acceptable for non-sensitive control messages only: heartbeats (`CanonicalEvent::Heartbeat`) and capability negotiation (`ControlMessage::Capabilities`). Route advertisements, mission signals, consensus fragments, and onion relay data MUST wait for the full handshake.

##### 8.7.3 Stream Multiplexing Strategy

QUIC provides independent, ordered byte streams. DOT uses streams as follows:

| Stream Type                       | Purpose                                                                                                                                            | Cardinality                                                                         | Lifetime            |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- | ------------------- |
| **Control** (stream 0)            | Session management, capability negotiation, keep-alive                                                                                             | 1 per connection                                                                    | Connection lifetime |
| **Envelope**                      | DOT envelope transport                                                                                                                             | 1 per envelope                                                                      | Envelope delivery   |
| **Onion** _(withdrawn in v1.5.0)_ | ORR onion relay forwarding — **no per-route onion stream exists** (see §8.7.3); the onion travels as a carrier envelope on the **Envelope** stream | **1 carrier envelope per ORR message** (the onion is the carrier payload, verbatim) | Per message         |

**Control stream (stream 0):**

The first client-initiated bidirectional stream is the control stream. It carries:

```rust
#[repr(u16)]
enum ControlMessage {
    /// Session capability negotiation (first message after handshake)
    Capabilities(CapabilityReport) = 0x0001,
    /// GDP gateway advertisement (periodic)
    GatewayAdvertisement(GatewayIdentity) = 0x0002,
    /// Keep-alive ping
    Ping(u64) = 0x0003,
    /// Keep-alive pong
    Pong(u64) = 0x0004,
    /// Graceful shutdown notice
    Shutdown(ShutdownReason) = 0x0005,
    /// Session key rotation trigger (only valid when overlay session is active)
    KeyRotation(u64) = 0x0006,
}
```

Control messages are framed: `[u32 frame_len][u16 type][payload]`. `frame_len` is big-endian, value = 2 + `payload.len()`. Consistent framing with envelope streams.

**Envelope streams:**

Each envelope is sent on its own unidirectional stream (client-initiated). Frame format:

```text
┌──────────────────┬──────────────────┬───────────────────────┐
│ frame_len (u32)  │ type (u16=0x0001)│ envelope_bytes        │
└──────────────────┴──────────────────┴───────────────────────┘
```

- `frame_len`: Big-endian. Number of bytes in the frame AFTER the `frame_len` field. Value = 2 + `envelope_bytes.len()`.
- `type`: `0x0001` for envelope, `0x0002` for fragment. Consistent u16 width with control stream.
- `envelope_bytes`: Raw `DeterministicEnvelope::to_wire_bytes()` — NO base64 encoding.

After writing, the stream is finished (`FIN`). The receiver reads until `EOF`, deserializes, and closes the stream. This gives per-envelope flow control and prevents head-of-line blocking between envelopes.

**Onion transport:**

For ORR relay forwarding (RFC-0858), the **onion envelope is carried verbatim as the
carrier envelope's payload** — one carrier envelope per ORR message, addressed to the **next
hop's** gateway id. The carrier MUST NOT parse or alter the onion's bytes: the onion occupies
the **whole** payload, and the onion's own structure (RFC-0858 §2.7.1's 172-byte outer
header, §2.7.2's 354-byte hop record and the payload blob) is the only thing the next hop
reads.

**The v1.3.0 onion-hop frame is withdrawn (corrected in v1.4.0).** v1.3.0 described a
dedicated bidirectional stream per active route carrying frames of
`frame_len ‖ type ‖ hop_index ‖ encrypted_layer`. **That frame is structurally incompatible
with RFC-0858**: it carries only an encrypted layer, with no outer header and no hop record,
so a relay built to it could not read the `route_id`, the `hop_count` or the
`protocol_version`, and could not verify the hop MAC — and its cleartext `hop_index` field
duplicates a value RFC-0858 says lives in the hop record **and nowhere else** (§2.7.2). The
per-route-stream model is wrong for ORR as well: **every hop of an ORR route is a different
peer**, and each relay forwards to the next hop's peer, so an onion is a per-message,
per-peer object rather than a per-route stream frame. The onion envelope is carried as a
**carrier envelope** like any other payload, and the transport framing (RFC-0850 §8.7.2's
`frame_len`) delimits it.

There is **no per-route onion stream**: each hop of an ORR route is a different peer, so
each hop's carrier envelope is written to that hop's own carrier stream, addressed to the
next hop's gateway id. The stream is opened, used and closed per carrier envelope; it is
not held open for a route's lifetime.

##### 8.7.4 Connection Management

**Connection pooling:** Gateways maintain persistent QUIC connections to known peers. GDP (RFC-0851) provides the peer registry. Connections are lazily established on first envelope to a peer and kept alive via control stream pings.

**Keep-alive:** Control stream sends `Ping(nonce)` every 30 seconds. Peer MUST respond with `Pong(nonce)` within 10 seconds. Peer is marked `Suspect` after 2 consecutive missed pongs (60s with no successful pong). Peer is marked `Offline` after 3 consecutive missed pongs (90s). GDP liveness state follows these transitions.

**Connection migration:** QUIC supports connection migration (RFC 9000 §9) — when a gateway's IP address changes (WiFi → cellular, NAT rebinding), the QUIC connection survives using connection IDs. The overlay session is unaffected. Gateways MUST support at least 2 concurrent connection IDs.

**Congestion control:** QUIC's built-in congestion control (NewReno or CUBIC) is sufficient for DOT. Gateways SHOULD NOT send faster than the congestion window allows. If the congestion window is full, envelopes are queued in the adapter's outbound buffer (bounded by `max_pending_envelopes`, default: 1024).

**Idle timeout:** Default 120 seconds, configurable per-gateway via `max_idle_timeout_secs`. This is handled at the QUIC transport layer (RFC 9000 §10.1) — if no packets are exchanged for the idle timeout, the connection is closed automatically by QUIC. For intentional shutdown (e.g., maintenance, key rotation), the control stream sends `Shutdown(reason)` before the gateway closes the connection with a graceful `CONNECTION_CLOSE`.

##### 8.7.5 Integration with CipherOcto Primitives

| CipherOcto Primitive           | QUIC Integration Point                                                                                                                                                  |
| ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| GDP discovery (RFC-0851)       | QUIC gateways register as `PlatformType::Quic` in GDP. `BootstrapMethod::SeedList` provides initial QUIC peer multiaddrs.                                               |
| OCrypt sessions (RFC-0853)     | Optional overlay session inside QUIC for mission-scoped encryption. QUIC TLS 1.3 provides transport-layer auth.                                                         |
| ORR onion routing (RFC-0858)   | QUIC can serve as any hop position in an onion route. The onion travels as a **carrier envelope** on the **Envelope** stream, as the carrier payload verbatim (§8.7.3). |
| DRS route selection (RFC-0856) | QUIC gateways advertise `bandwidth_class: High` and `censorship_score: Low` (QUIC can be firewalled but is harder to block than TCP).                                   |
| DGP gossip (RFC-0852)          | QUIC carries native binary gossip objects. Multi-transport amplification includes QUIC as carrier.                                                                      |
| MON missions (RFC-0855)        | Mission key hierarchy derives QUIC-specific transport keys from `transport_keys_root`.                                                                                  |
| PoRelay (RFC-0860)             | QUIC relay attestations include stream-level delivery proofs.                                                                                                           |

##### 8.7.6 Gateway Configuration

```json
{
  "quic": {
    "listen_addr": "0.0.0.0:47400",
    "auth_mode": "raw_public_key",
    "tls_cert_path": "/etc/cipherocto/gateway.pem",
    "tls_key_path": "/etc/cipherocto/gateway.key",
    "max_concurrent_streams": 1000,
    "max_idle_timeout_secs": 120,
    "enable_0rtt": true,
    "max_0rtt_bytes": 16384,
    "max_pending_envelopes": 1024,
    "congestion_control": "cubic"
  }
}
```

`auth_mode` selects the TLS authentication model (see §8.7.2):

- `"raw_public_key"`: Ed25519 key used directly via RFC 7250. `tls_cert_path`/`tls_key_path` are ignored; the gateway's Ed25519 identity key is used.
- `"self_signed"`: Gateway generates a self-signed X.509 certificate from its Ed25519 key. `tls_cert_path`/`tls_key_path` point to the generated cert/key.
- `"ca_signed"`: Standard PKI. `tls_cert_path`/`tls_key_path` point to CA-issued certificate and private key.

##### 8.7.7 Performance Targets

| Metric                           | Target        | Notes                             |
| -------------------------------- | ------------- | --------------------------------- |
| Connection establishment (1-RTT) | <50ms         | LAN, <200ms WAN                   |
| 0-RTT resumption                 | <10ms         | Envelope delivery in first flight |
| Stream open latency              | <1ms          | After connection established      |
| Envelope throughput              | >10,000 env/s | Per connection, 1KB envelopes     |
| Connection migration             | <100ms        | Seamless IP change recovery       |
| Onion hop latency (QUIC leg)     | <20ms         | Single QUIC relay hop             |

##### 8.7.8 Security Considerations

- **0-RTT replay:** 0-RTT data is replayable. Gateways MUST enforce replay protection (RFC-0853 §7) on all 0-RTT envelopes. Nonces MUST be unique per session.
- **Amplification attack:** QUIC limits amplification (RFC 9000 §8.1). Gateways MUST validate client address before sending large responses.
- **Connection ID privacy:** Connection IDs MUST be randomized to prevent traffic correlation across network paths. Gateways SHOULD rotate connection IDs on every new path.
- **Certificate pinning:** Gateways SHOULD pin peer certificates (or raw public keys) from GDP registry to prevent MITM by compromised CAs.
- **Stream exhaustion:** Gateways MUST enforce `max_concurrent_streams` (default: 1000). Peers exceeding the limit are rejected with `STREAM_LIMIT_ERROR`. Unidirectional streams (envelope receive) and bidirectional streams (control, onion) have separate limits.
- **Flow control attacks:** A malicious peer can open streams but never send data, consuming server resources. Gateways MUST enforce per-stream idle timeouts (default: 30s). Streams with no progress for the idle timeout are reset.
- **Version downgrade:** Gateways MUST negotiate QUIC v1 (RFC 9000) or later. Version negotiation is handled by the QUIC handshake; gateways MUST NOT fall back to QUIC draft versions. Clients MUST abort if the server selects an unknown version.

#### 8.8 TCP Transport Profile

TCP provides reliable, ordered, byte-stream transport for DOT envelopes between gateways. Unlike higher-level platform adapters (Telegram, Discord), TCP is a direct peer-to-peer transport suitable for infrastructure nodes, quota router meshes, and internal service communication.

##### 8.8.1 Platform Registration

```rust
PlatformType::Tcp = 0x0016
```

Domain identifiers follow the standard `BroadcastDomainId` scheme:

```
domain_id = BroadcastDomainId::new(PlatformType::Tcp, "192.168.1.10:4001")
```

For TCP, the `platform_id` is the socket address (`ip:port`) of the remote gateway.

##### 8.8.2 Connection Management

- **Framing:** Length-prefixed: `frame_len (u32 big-endian) || payload`. Maximum frame size: 16MB.
- **Keepalive:** TCP keepalive probes every 30s. Idle connections timeout after 120s.
- **Reconnection:** Exponential backoff starting at 1s, capped at 30s. Maximum 5 retry attempts before marking peer unhealthy.
- **TLS:** Optional. When enabled, uses rustls with TLS 1.3. Gateways in the same trust domain MAY operate without TLS (e.g., localhost, private networks).

##### 8.8.3 Encoding Mode

TCP uses `RAW/{binary}` encoding — DOT envelopes are sent as raw bytes with length-prefix framing. No base64 encoding or platform-specific escaping is needed.

##### 8.8.4 Security Considerations

- **No built-in encryption:** TCP provides no encryption. Gateways MUST use TLS or OCrypt (RFC-0853) for confidentiality.
- **No authentication:** TCP has no peer identity. Gateways MUST verify peer identity via HMAC on payloads or TLS client certificates.
- **Replay protection:** Standard DOT replay cache applies (§11.2).
- **Use cases:** Quota router mesh, internal service communication, development/testing, private network deployments.

#### 8.9 UDP Transport Profile

UDP provides lightweight, connectionless transport for DOT envelopes where low latency is prioritized over reliability. Suitable for gossip, capacity broadcasts, and time-sensitive notifications.

##### 8.9.1 Platform Registration

```rust
PlatformType::Udp = 0x0017
```

Domain identifiers follow the standard `BroadcastDomainId` scheme:

```
domain_id = BroadcastDomainId::new(PlatformType::Udp, "192.168.1.10:4002")
```

##### 8.9.2 Datagram Framing

- **Maximum datagram size:** 65535 bytes (theoretical UDP limit). Practical limit: 1400 bytes (MTU-safe). Envelopes exceeding this MUST be fragmented or sent via TCP.
- **Framing:** Each datagram is a self-contained DOT envelope: `discriminator (1 byte) || payload`.
- **No ordering guarantee:** Envelopes may arrive out of order. Consumers MUST handle reordering or use sequence numbers.
- **No delivery guarantee:** Envelopes may be lost. Critical messages MUST use TCP or QUIC.

##### 8.9.3 Use Cases

- **Capacity gossip broadcast:** Quota router nodes broadcast capacity updates via UDP for low-latency propagation.
- **Heartbeat/ping:** Lightweight peer liveness checks.
- **Discovery announcements:** Nodes announce presence to nearby peers.
- **Best-effort notifications:** Non-critical alerts that tolerate loss.

##### 8.9.4 Security Considerations

- **Spoofing:** UDP has no connection establishment. Gateways MUST verify HMAC on all received datagrams.
- **Amplification:** A single forged datagram can cause a response to a spoofed address. Gateways MUST validate sender identity before responding.
- **Fragmentation attacks:** Malicious fragmentation can cause resource exhaustion. Gateways MUST reject fragmented datagrams smaller than the minimum envelope size.
- **Replay protection:** Standard DOT replay cache applies (§11.2).

### 10. Privacy and Encryption

#### 10.1 End-to-End Encryption

Platforms MUST NOT access plaintext mission data. Envelope payloads MAY be encrypted using RFC-0853 (OCrypt) session keys.

#### 10.2 Metadata Minimization

Gateways SHOULD minimize leakage of:

- Overlay topology
- Routing intent
- Mission structure
- Peer graph relationships

#### 10.3 Transport Obfuscation

Payloads SHOULD appear opaque to carrier platforms. Platforms SHOULD observe only ciphertext and relay metadata.

### 11. Reliability Model

#### 11.1 Byzantine Transport Assumption

DOT assumes external platforms are Byzantine-capable. Therefore:

- Duplication MUST be tolerated
- Reordering MUST be tolerated
- Censorship MUST be tolerated
- Mutation MUST be detectable (signature verification)

#### 11.2 Canonical Replay Protection

Each envelope `(envelope_id, payload_hash)` MUST be globally unique within the replay window.

Gateways maintain a replay cache:

```rust
struct ReplayCache {
    /// Map of envelope_id → first_seen_timestamp (BTreeMap for deterministic iteration order)
    by_id: BTreeMap<[u8; 32], u64>,
    /// Map of (first_seen_timestamp, envelope_id) → () for efficient time-ordered eviction
    by_time: BTreeMap<(u64, [u8; 32]), ()>,
    /// Replay window duration (network-configured)
    window_duration: u64,
    /// Maximum cache entries before eviction
    max_entries: u32,
}
```

**Determinism Requirement:** `BTreeMap` is used instead of `HashMap` because BTreeMap provides deterministic iteration order (sorted by key). When the cache is full, eviction removes the entry with the smallest `first_seen` timestamp. If timestamps are equal, the entry with the lexicographically smallest `envelope_id` is evicted.

**Note:** If multiple entries have the same `first_seen` timestamp, eviction MUST use lexicographic ordering of `envelope_id` as a deterministic tiebreaker.

### 12. Failure Domains

#### 12.1 Platform Partition

If a platform becomes unavailable:

```text
DOT automatically reroutes through remaining carriers
```

Example: If Telegram is blocked, traffic flows through Discord + Matrix + Native P2P.

#### 12.2 Gateway Failure

Gateways are replaceable. Consensus identity is independent of gateway availability. If a gateway fails:

1. Its broadcast domains become temporarily unreachable
2. Other gateways with overlapping domains absorb traffic
3. GDP (RFC-0851) handles gateway replacement discovery

### 13. Token Economics Integration

DOT integrates with CipherOcto's multi-token economy (see `docs/04-tokenomics/token-design.md`):

| Activity                | Token  | Rationale                                  |
| ----------------------- | ------ | ------------------------------------------ |
| Relay bandwidth         | OCTO-B | Bandwidth is the primary resource consumed |
| Gateway coordination    | OCTO-O | Orchestration of multi-platform routing    |
| Gateway uptime          | OCTO-N | Node operation and availability            |
| Archive storage         | OCTO-S | Historical envelope retention              |
| Consensus participation | OCTO-N | Block production gateway rewards           |

**Earning Mechanisms:**

- Validated relay: per-envelope reward proportional to payload size
- Uptime: continuous availability bonus
- Deterministic delivery: proof of correct forwarding
- Anti-censorship routing: premium for censorship-resistant carriers

## Performance Targets

| Metric                        | Target        | Measurement                            |
| ----------------------------- | ------------- | -------------------------------------- |
| Envelope serialization        | <1ms          | DCS encode of 1KB payload              |
| Envelope deserialization      | <1ms          | DCS decode of 1KB payload              |
| Signature verification        | <5ms          | Ed25519 verify                         |
| Overlay hop latency           | <500ms        | Gateway-to-gateway via single carrier  |
| Multi-carrier propagation     | <2s           | Delivery to 3+ carriers simultaneously |
| Gateway discovery             | <5s           | New gateway found via GDP              |
| Fragment reassembly           | <10s          | 10-fragment envelope                   |
| QUIC connection establishment | <50ms         | 1-RTT handshake (LAN)                  |
| QUIC 0-RTT resumption         | <10ms         | Envelope delivery in first flight      |
| QUIC envelope throughput      | >10,000 env/s | Per connection, 1KB envelopes          |
| Replay cache lookup           | <1µs          | BTreeMap lookup                        |
| Throughput per gateway        | >1000 env/s   | Sustained envelope processing          |

## Security Considerations

### Consensus Attacks

| Attack                        | Impact   | Mitigation                                                      |
| ----------------------------- | -------- | --------------------------------------------------------------- |
| Envelope forgery              | High     | Ed25519 signature verification                                  |
| Replay attack                 | High     | Replay cache + logical timestamp validation                     |
| Ordering manipulation         | High     | Deterministic ordering by (epoch, counter, gateway_id)          |
| Consensus isolation violation | Critical | Transport isolation rule — platform metadata never in consensus |

### Economic Exploits

| Attack               | Impact | Mitigation                               |
| -------------------- | ------ | ---------------------------------------- |
| Bandwidth exhaustion | Medium | OCTO-B staking requirements for gateways |
| Spam flooding        | Medium | Economic friction via relay stake        |
| Free-riding          | Low    | Proof-of-relay verification (RFC-0860)   |

### Proof Forgery

| Attack                     | Impact | Mitigation                            |
| -------------------------- | ------ | ------------------------------------- |
| Invalid envelope signature | High   | Ed25519 verification at every gateway |
| Tampered payload           | High   | payload_hash verification             |
| Route commitment forgery   | Medium | Deterministic recomputation           |

### Replay Attacks

| Attack                | Impact | Mitigation                            |
| --------------------- | ------ | ------------------------------------- |
| Stale envelope replay | High   | Replay cache with configurable window |
| Cross-mission replay  | Medium | mission_id scoping                    |
| Cross-network replay  | Medium | network_id scoping                    |

### Determinism Violations

| Attack                          | Impact   | Mitigation                                      |
| ------------------------------- | -------- | ----------------------------------------------- |
| Platform metadata leakage       | Critical | Transport isolation rule enforced at code level |
| Non-deterministic serialization | Critical | RFC-0126 DCS mandatory                          |
| Clock-dependent ordering        | Critical | Logical timestamps only                         |

## Adversarial Review

| Threat                      | Impact   | Mitigation                | Verification                     |
| --------------------------- | -------- | ------------------------- | -------------------------------- |
| Platform censorship         | High     | Multi-carrier propagation | Test with blocked carrier        |
| Gateway Sybil attack        | High     | Stake + PoR (RFC-0860)    | Stake verification test          |
| Envelope mutation           | Critical | Signature at every hop    | Signature verification test      |
| Replay storm                | High     | Replay cache + window     | Replay detection test            |
| Consensus isolation breach  | Critical | Transport isolation rule  | Fuzz test with platform metadata |
| Fragment reassembly attack  | Medium   | Deterministic ordering    | Fragment ordering test           |
| Eclipse attack via gateways | High     | Diversity constraints     | Multi-gateway connectivity test  |

## Economic Analysis

### Market Dynamics

DOT creates a marketplace for transport bandwidth:

- **Supply:** Gateways providing platform connectivity
- **Demand:** Missions requiring cross-platform coordination
- **Price:** OCTO-B per byte relayed, with carrier-specific premiums

### Carrier Premium Structure

| Carrier Type         | Premium   | Rationale                              |
| -------------------- | --------- | -------------------------------------- |
| Native P2P           | Base rate | Lowest cost, highest reliability       |
| Matrix/Nostr         | 1.2x      | Federation overhead                    |
| Telegram/Discord     | 1.5x      | Platform API rate limits               |
| IRC                  | 1.0x      | Text-only, minimal overhead            |
| Slack                | 1.5x      | Similar to Discord                     |
| Signal/WhatsApp      | 2.0x      | Encrypted messenger overhead           |
| Webhook              | 1.0x      | Generic HTTP                           |
| LoRa/Bluetooth       | 3.0x      | Limited bandwidth, high value          |
| WebRTC               | 1.0x      | Direct P2P                             |
| Censorship-resistant | 2.5x      | Premium for anti-censorship capability |

### Gateway Economics

A gateway earning model:

```text
Revenue = (envelopes_relayed × OCTO_B_per_envelope)
        + (uptime_hours × OCTO_N_per_hour)
        + (consensus_contributions × OCTO_N_per_block)

Costs = (platform_API_costs)
      + (bandwidth_costs)
      + (stake_opportunity_cost)
```

## Compatibility

### Backward Compatibility

- DOT v1 is the initial version — no backward compatibility concerns
- Future versions MUST use the `version` field in `DeterministicEnvelope` for versioning
- Gateways MUST reject envelopes with unsupported versions

### Forward Compatibility

- Reserved fields in `DeterministicEnvelope` (currently `flags`) allow future extension
- `message_type` enum is extensible (values 0x000B-0xFFFF reserved for future use)
- Platform type identifiers are extensible (0x000E-0xFFFF for future platforms)

### RFC-0843 Integration

DOT integrates with RFC-0843 (OCTO-Network Protocol) as follows:

- Native P2P transport uses libp2p gossipsub (RFC-0843 primitives)
- DOT envelopes can be transported over RFC-0843 networking
- Gateway discovery extends RFC-0843 peer discovery
- Consensus integration uses RFC-0843 block production

## Test Vectors

### Envelope Serialization

```text
Input:
  version = 1
  network_id = 0x00000001
  message_type = 0x0001 (Message)
  source_peer = [0x01; 32]
  origin_gateway = [0x02; 32]
  logical_timestamp = 1000
  ttl_hops = 10
  payload_hash = BLAKE3-256("hello world")
  flags = 0

Expected canonical bytes (hex):
  0001 00000001 0001
  [32 bytes: envelope_id derived]
  [32 bytes: mission_id = all zeros]
  [32 bytes: source_peer = 0101...01]
  [32 bytes: origin_gateway = 0202...02]
  00000000000003E8  (logical_timestamp = 1000)
  000A  (ttl_hops = 10)
  [32 bytes: payload_hash]
  [32 bytes: route_trace_root = all zeros]
  0000000000000000  (flags = 0)
  [64 bytes: signature]
```

### Domain ID Derivation

```text
Input: platform_type = 0x0001 (Telegram), platform_id = "telegram:-1001234567890"
domain_hash = BLAKE3-256("telegram:-1001234567890")
Expected domain_id = { platform_type: 0x0001, domain_hash: [computed] }
```

### Logical Timestamp Ordering

```text
Envelope A: epoch=1, counter=100, gateway=[0x01; 32]
Envelope B: epoch=1, counter=100, gateway=[0x02; 32]
Envelope C: epoch=1, counter=101, gateway=[0x01; 32]

Canonical order: A < B < C
Reason: A and B have same (epoch, counter), A.gateway < B.gateway
        C has higher counter than both
```

## Alternatives Considered

| Approach                   | Pros                    | Cons                                        | Decision            |
| -------------------------- | ----------------------- | ------------------------------------------- | ------------------- |
| Native P2P only (RFC-0843) | Simple, proven          | No platform reach, no censorship resistance | Supplemented by DOT |
| Custom mesh protocol       | Full control            | No existing users, bootstrap problem        | Too expensive       |
| IPFS pubsub                | Existing infrastructure | No social platform integration              | Insufficient        |
| Matrix-only federation     | Proven federation       | Single protocol dependency                  | Too narrow          |
| ActivityPub                | Federated messaging     | Not designed for consensus                  | Wrong abstraction   |

**Decision:** DOT provides a platform-agnostic overlay that includes native P2P (via RFC-0843) as one of many carrier options.

## Implementation Phases

### Phase 1: Core Envelope and Native P2P (Months 1-3)

**Goal:** Deterministic envelope format with native P2P transport.

| Task | Description                                                     | RFC Dependency |
| ---- | --------------------------------------------------------------- | -------------- |
| 1.1  | Implement `DeterministicEnvelope` struct with DCS serialization | RFC-0126       |
| 1.2  | Implement `BroadcastDomainId` with platform type registry       | —              |
| 1.3  | Implement `GatewayIdentity` extending RFC-0009                  | RFC-0009       |
| 1.4  | Implement Ed25519 signature generation/verification             | RFC-0102       |
| 1.5  | Implement `OverlaySequence` logical timestamp                   | —              |
| 1.6  | Implement replay cache with deterministic eviction              | —              |
| 1.7  | Implement NativeP2P `PlatformAdapter` using libp2p gossipsub    | RFC-0843       |
| 1.8  | Write unit tests for all deterministic operations               | —              |
| 1.9  | Write integration tests for envelope round-trip                 | —              |

**Deliverables:** Envelope format, NativeP2P adapter, replay cache, test suite.

### Phase 2: Platform Adapters (Months 3-6)

**Goal:** Multi-platform transport with Telegram, Discord, Matrix adapters.

| Task | Description                                         | RFC Dependency |
| ---- | --------------------------------------------------- | -------------- |
| 2.1  | Implement Telegram `PlatformAdapter` (Bot API)      | —              |
| 2.2  | Implement Discord `PlatformAdapter` (Webhook)       | —              |
| 2.3  | Implement Matrix `PlatformAdapter` (Room events)    | —              |
| 2.4  | Implement Nostr `PlatformAdapter` (NIP-01 relays)   | —              |
| 2.5  | Implement payload encoding (Base64url + DOT prefix) | —              |
| 2.6  | Implement envelope fragmentation/reassembly         | —              |
| 2.7  | Implement multi-carrier propagation (parallel send) | —              |
| 2.8  | Implement carrier failover (automatic rerouting)    | —              |
| 2.9  | Write adapter integration tests per platform        | —              |

**Deliverables:** 4 platform adapters, fragmentation, multi-carrier propagation.

### Phase 3: Gateway Federation (Months 6-9)

**Goal:** Gateway-to-gateway coordination and federation.

| Task | Description                                         | RFC Dependency |
| ---- | --------------------------------------------------- | -------------- |
| 3.1  | Implement `GatewayCapacity` declaration             | —              |
| 3.2  | Implement gateway-to-gateway envelope forwarding    | RFC-0851       |
| 3.3  | Implement deterministic route computation           | —              |
| 3.4  | Implement `RouteCommitment` generation/verification | —              |
| 3.5  | Implement gateway health monitoring                 | —              |
| 3.6  | Implement OCTO-B bandwidth accounting               | —              |
| 3.7  | Write federation integration tests                  | —              |

**Deliverables:** Gateway federation, route computation, bandwidth accounting.

### Phase 4: Advanced Features (Months 9-12)

**Goal:** Privacy, censorship resistance, and economic integration.

| Task | Description                              | RFC Dependency |
| ---- | ---------------------------------------- | -------------- |
| 4.1  | Implement end-to-end envelope encryption | RFC-0853       |
| 4.2  | Implement stealth gateway mode           | RFC-0853       |
| 4.3  | Implement cover traffic generation       | RFC-0858       |
| 4.4  | Implement carrier premium pricing        | —              |
| 4.5  | Implement gateway staking integration    | —              |
| 4.6  | Write adversarial test suite             | —              |
| 4.7  | Write performance benchmarks             | —              |

**Deliverables:** Encryption, stealth mode, economics, adversarial tests.

### Phase 5: QUIC Native Transport (Months 12-15)

**Goal:** QUIC gateway-to-gateway transport per §8.7.

| Task | Description                                                           | RFC Dependency |
| ---- | --------------------------------------------------------------------- | -------------- |
| 5.1  | Add `PlatformType::Quic = 0x0015` to domain registry                  | —              |
| 5.2  | Implement `QuicAdapter` using `quinn` crate                           | RFC 9000       |
| 5.3  | Implement control stream protocol (capabilities, ping/pong, shutdown) | —              |
| 5.4  | Implement envelope stream framing (length-prefixed, unidirectional)   | —              |
| 5.5  | Implement ORR carrier-envelope forwarding (per-message, per-hop)      | RFC-0858       |
| 5.6  | Implement overlay session handshake (RFC-0853 §5 over QUIC stream)    | RFC-0853       |
| 5.7  | Implement GDP integration (QUIC peer registration, discovery)         | RFC-0851       |
| 5.8  | Implement 0-RTT with replay protection                                | RFC-0853 §7    |
| 5.9  | Implement connection migration support                                | RFC 9000 §9    |
| 5.10 | Write QUIC adapter integration tests                                  | —              |
| 5.11 | Write QUIC performance benchmarks                                     | —              |

**Deliverables:** QUIC adapter, stream framing, overlay session, GDP integration, benchmarks.

## Key Files to Modify

| File                                                 | Change                                     |
| ---------------------------------------------------- | ------------------------------------------ |
| `crates/octo-network/src/dot/mod.rs`                 | New DOT module                             |
| `crates/octo-network/src/dot/envelope.rs`            | DeterministicEnvelope implementation       |
| `crates/octo-network/src/dot/domain.rs`              | BroadcastDomainId                          |
| `crates/octo-network/src/dot/gateway.rs`             | GatewayIdentity, GatewayCapacity           |
| `crates/octo-network/src/dot/sequence.rs`            | OverlaySequence, logical timestamps        |
| `crates/octo-network/src/dot/replay.rs`              | ReplayCache                                |
| `crates/octo-network/src/dot/fragment.rs`            | Fragmentation/reassembly                   |
| `crates/octo-network/src/dot/adapters/mod.rs`        | PlatformAdapter trait                      |
| `crates/octo-network/src/dot/adapters/native_p2p.rs` | NativeP2P adapter                          |
| `crates/octo-network/src/dot/adapters/telegram.rs`   | Telegram adapter                           |
| `crates/octo-network/src/dot/adapters/discord.rs`    | Discord adapter                            |
| `crates/octo-network/src/dot/adapters/matrix.rs`     | Matrix adapter                             |
| `crates/octo-network/src/dot/adapters/nostr.rs`      | Nostr adapter                              |
| `crates/octo-network/src/dot/adapters/quic.rs`       | QUIC adapter (Phase 5)                     |
| `crates/octo-network/src/dot/route.rs`               | Route computation                          |
| `crates/octo-network/src/dot/canonical.rs`           | Canonical serialization (extends RFC-0126) |

## Future Work

- F1: Additional platform adapters (Signal, IRC, Slack, WhatsApp, LoRa, Bluetooth, WebRTC)
- F2: Onion relay routing integration (RFC-0858)
- F3: Proof-of-Relay integration (RFC-0860)
- F4: Mission overlay network integration (RFC-0855)
- F5: Deterministic overlay mempool (RFC-0857)
- F6: Cross-chain bridge transports
- F7: Satellite link support (Starlink, Iridium)
- F8: Mesh radio integration (Meshtastic)
- F9: QUIC connection migration with multi-path (RFC 9000 §9 + multipath QUIC drafts)

## Rationale

### Why overlay instead of replacing RFC-0843?

RFC-0843 (libp2p) is proven infrastructure. DOT extends it rather than replacing it because:

1. Native P2P remains the preferred transport for performance
2. Social platforms add reach, not replace proven networking
3. Multi-carrier resilience requires both native and overlay transports

### Why deterministic envelopes?

Without deterministic serialization at the transport boundary:

1. Consensus breaks when different nodes see different byte representations
2. Replay verification fails when envelope bytes differ
3. Signature verification becomes platform-dependent

RFC-0126 DCS eliminates these risks by enforcing canonical encoding.

### Why logical timestamps instead of wall-clock?

Wall-clock timestamps are:

1. Non-deterministic (NTP drift, timezone differences)
2. Manipulable (platform-provided timestamps are untrusted)
3. Platform-specific (each platform has different timestamp semantics)

Logical timestamps provide deterministic ordering independent of physical time.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft — core envelope, gateway model, platform adapters, phases                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.1.0   | 2026-05-30 | Added QUIC Transport Profile (§8.7): stream multiplexing, 0-RTT, connection management, two-layer handshake, `PlatformType::Quic = 0x0015`, `RAW/{binary}` encoding mode, Phase 5 implementation plan                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.2.0   | 2026-06-28 | Added TCP and UDP Transport Profiles (§8.8, §8.9): `PlatformType::Tcp = 0x0016`, `PlatformType::Udp = 0x0017`, length-prefix framing, RAW/{binary} encoding, security considerations. Rationale: QUIC sits at Layer 1 but has a PlatformType; TCP and UDP are equally valid as direct peer-to-peer transports for infrastructure nodes, quota router meshes, and internal service communication.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.3.0   | 2026-06-28 | Fixed payload transport gap: renamed `send_envelope` → `send_message(domain, envelope, payload)` in `PlatformAdapter` trait. Added `payload: &[u8]` parameter so adapters receive the actual data alongside routing metadata. Updated §8.6 encoding mode descriptions to reference payload parameter. This fixes a design gap where `PlatformAdapterBridge` discarded payload bytes after computing `payload_hash`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.4.0   | 2026-11-22 | **Amendment — the ORR integration points are corrected against RFC-0858 as it stood when this revision was made.** **§8.7.3's onion-hop frame is withdrawn**: it carried only `encrypted_layer` plus a cleartext `hop_index`, with no outer header and no hop record, which is structurally incompatible with RFC-0858 — a relay built to it could not read the `route_id`, the `hop_count` or the `protocol_version`, and could not verify the hop MAC — and the per-route bidirectional stream is wrong for ORR, whose hops are all different peers. The onion envelope is carried **verbatim as the carrier envelope's payload**, one carrier envelope per ORR message, addressed to the next hop's gateway id, and §8.7.3's stream table row now says so. **§7.3's `RouteCommitment` is marked as a different object from RFC-0858 §2.6's**, which is source-local and recomputable by no one but the source. And the overlay layer's forward-secrecy column now records that the onion path's ephemerals are **per-message** while the hop agreement remains **ephemeral-static**. **No envelope field, size or platform identifier changed**: the 282-byte `DeterministicEnvelope` and the carrier ceilings are untouched                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 1.5.0   | 2026-11-22 | **Amendment — the per-route onion stream is withdrawn everywhere, not only in §8.7.3.** §8.7.3 withdrew it, but the **Onion** row of the normative stream table, the framing sentence, the §8.7.5 integration row and the **Phase 5 implementation task 5.5** ("Implement onion stream protocol (bidirectional, per-route)") all still prescribed it — so an implementer working from this RFC's task table would build the withdrawn protocol. The **Onion** row is marked withdrawn, the subsection heading is now "**Onion transport:**", the §8.7.5 row says the onion travels as a carrier envelope on the **Envelope** stream, and task 5.5 is now "Implement ORR carrier-envelope forwarding (per-message, per-hop)". §7.3's note no longer cites "§What This Protocol Does Not Do item 6" for the route commitment's non-recomputability — that item is about the route **id**, and §2.6 states the commitment's property directly. **No envelope field, byte count, size, platform identifier or protocol version changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.6.0   | 2026-11-22 | **Amendment — the `§Related Use Cases` links now resolve.** They pointed at `../../docs/use-cases/…`, which from `rfcs/<status>/<category>/` resolves to `rfcs/docs/use-cases/…` — a directory that does not exist — so **every** use-case link in this document was broken. The prefix is now `../../../docs/use-cases/…`, and every link resolves. **No rule, field, byte, version or wire format changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.7.0   | 2026-11-25 | **Amendment — the platform table's two unnamed columns are named, so that the table renders.** The **Supported Platform Types** table's header carried **four** column names — Platform Type, Identifier, Transport Mechanism, Max Payload — while **ten** of its rows carried **six** cells: the seven rows that name a media-support flag and an attachment limit (Bluesky, Twitter, Reddit, WeChat, DingTalk, Lark, QQ) and the three that name a transport note (QUIC, TCP, UDP). A renderer takes the header's column count and **drops** the extra cells, so the media-support flag and the attachment limit were **invisible** in every one of those ten rows, and the fourteen four-cell rows had two empty columns the header never named. The header now names **Media Support** and **Attachment Limit**, and the fourteen rows that have neither carry two empty cells. **No identifier, ceiling, transport mechanism or wire format changed** — the ceilings RFC-0858 §2.7.7 cites (Twitter ~206 bytes, Bluesky ~221 bytes, UDP 65535 bytes and the rest) are unchanged, and they are the values in the fourth column.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.7.1   | 2026-11-25 | **Amendment — the Version History is put back in order, the Status block's version pin is corrected, and a stale version-pinned cross-reference is unpinned.** The table read 1.0.0 through 1.5.0 and then 1.7.0 before 1.6.0, so the row a reader reached last was not the newest revision; the rows are re-ordered by version and the record itself is unchanged. The Status block pinned "Accepted (v1.5.0)" while the document was v1.7.0, and now pins the current revision. The 1.4.0 revision's "RFC-0858 as it now stands (v1.9.0)" is replaced by "RFC-0858 as it stood when this revision was made": the pin named a revision this document has long since passed, and a version pin does not belong in a cross-reference in a changelog. **The statements that row corrected were re-verified against RFC-0858 in the ORR review's round 82 and still hold** — the outer header still carries the `route_id`, the `hop_count` and the `protocol_version` in the cleartext (§2.7.1), the layered route root is still source-local (§2.6), and the hop agreement is still ephemeral-static (§3.3). **No envelope field, size or platform identifier changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.7.2   | 2026-11-25 | **Amendment — the platform table's Bluetooth ceiling is corrected to 244 bytes.** The table said **512 bytes**, while §8.5's Carrier-Specific Fragmentation table has said **244 bytes** for BLE since the table was written, and the two tables give the **same** value for every other carrier they share — Telegram 4096, Discord 2000, Matrix 65536, Nostr 65536, Signal 65536, IRC 512, Slack 40000, WhatsApp 65536, Webhook Unlimited, WebRTC 65536, QUIC Unlimited and LoRa 256 — so the two tables state the same quantity, and the platform table's BLE value was the wrong one. **244 bytes is correct**: it is BLE's usable payload per advertisement, and §8.5's fragmentation strategy for BLE is "Multi-advertisement reassembly", which is only coherent if a single advertisement carries at most 244 bytes. The discrepancy was found by RFC-0858's §2.7.7 while it was sizing a carrier ceiling, and RFC-0858 resolved it **in RFC-0858** — by a rule reading "this RFC uses §8.5's values where the two tables disagree" — which a **DOT** implementer, reading this document and no other, could not see. That rule is withdrawn in RFC-0858. The same value was copied into `docs/architecture/octo-network-architecture.md` §15.1 and is corrected there too. **No envelope field, size, identifier or wire format changed** — this is a correction to a declared carrier limit.                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.7.3   | 2026-11-26 | **Ratification — the amendments RFC-0858's adversarial review loop made to this RFC are ratified.** The ratified revisions are **v1.4.0** (the onion-hop fields in §8.7.3, corrected against RFC-0858 as it stood), **v1.5.0** (the per-route onion stream withdrawn everywhere, not only in §8.7.3), **v1.6.0** (the §Related Use Cases links resolved), **v1.7.0** (the platform table's two unnamed columns named, so that the table renders), **v1.7.1** (the Version History put back in order, the Status block's version pin corrected, and three stale version-pinned cross-references unpinned) and **v1.7.2** (the platform table's Bluetooth ceiling corrected to **244 bytes**, against §8.5's own value — the one ratified amendment that changes a published number, and it corrects the table to the value this RFC already published elsewhere). **Ratified by @mmacedoeu on 2026-11-26**, on the same day RFC-0858 was Accepted. **Nothing changes in this revision**: no rule, field, size or wire format, and the platform table's Bluetooth ceiling is the ratified one. The Status block's version pin moves from v1.7.1 to v1.7.3, closing a drift the ratification surfaced                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.8.0   | 2026-12-07 | **R-Epoch — the overlay epoch's producer is named as absent.** §5.1 calls the epoch "consensus-derived" and §5.3 forbids consensus ordering depending on NTP, platform timestamps or the local clock, but this RFC never says what consensus derives it and the tree has no producer. RFC-0858 rests at least five normative rules on "the network's current epoch (RFC-0850 §5)", so the citation resolved to a term with no referent. `block_height` and `chain_block_height` are consumed as parameters and observed as values, never produced — so this is an architectural decision about **who is the clock**, not a wiring task. The epoch is stated to be an **input a deployment supplies**, a locally invented one is prohibited because §5.3 binds the derivation as well as the ordering, and an absent producer is a **refusal rather than epoch zero** — `0` is a valid epoch at genesis, so defaulting to it would silently construct routes that are invalid on arrival. See §R-Epoch.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.9.0   | 2026-12-07 | **R-Epoch-5 to R-Epoch-7 — the epoch does not need to be a time, and the missing producer is a smaller thing than v1.8.0 implied.** RFC-0858's requirements on the epoch are a monotonically increasing `u64` the network advances on a fixed schedule, with a duration of at least one hour — none of which is a statement about wall time. A consensus that agrees on a **height** therefore suffices, and a consensus that agrees on **time** is strictly stronger than this RFC's consumers need. This reframes the blocker v1.8.0 named: the question was "which consensus agrees on _when_", and the three answers considered were all rejected — PBTS is a consensus modification rather than a clock, an attested beacon's operator can refuse to advance it, and a quorum-attested time is attacker-chosen while no validator set exists. **None is needed.** The question is now "which chain finalizes a height", which is the substrate this project already intends to build. A height-derived source also conforms to §5.3 and R-Epoch-1 **more** strictly than a time-derived one, because a height contains no physical clock at all; the one-hour minimum is enforced against the chain's **declared** block time, which is a parameter and not a measurement, and that limit is stated rather than implied. The height MUST be **finalized**, because a reorg lowers the epoch, so such a source MUST declare `monotonic: false` and the registry's fence refuses the regression. **R-Epoch-2 and R-Epoch-4 are unchanged** — this RFC still specifies no chain and no source, and nothing in this tree emits a finalized height, so a height-derived source refuses exactly as a time-derived one does. **No envelope field, byte count, size, platform identifier or protocol version changed.** |
| 1.10.0  | 2026-12-07 | **R-Epoch-8 — a height-derived epoch MUST be longer than the chain's declared reorg depth, and a reorg is stated as an availability event.** RFC-0858 §2.1 defines the epoch as "a monotonically increasing u64", and a reorg of the declared depth that crosses an epoch boundary makes a height-derived epoch not one. This is the single configuration in which a height-derived source can be built into a state RFC-0858 forbids, so it is **refused at construction** rather than discovered when the chain reorganises. The availability cost is stated rather than left for an incident: the registry's fence keeps a high-water mark per `(clock, scope)`, so once an epoch has been read at `e`, every read below `e` is refused **until the chain advances back to `e`**, and a node that has read epoch 10 and sees a reorg to epoch 9 cannot construct routes for as long as the chain sits below 10. That is deliberate, because accepting the regressed epoch would contradict "monotonically increasing". `reset_fence` MUST NOT be used to paper over a reorg — it discards the fence, so a caller using it accepts an epoch the chain has rolled back — and its purpose remains a deliberate epoch-series reset. **A reorg deeper than the declared depth is outside this rule** and reaches the fence, so the declared depth is a claim the deployment stands behind, exactly as the declared block time is in R-Epoch-6, and neither is a measurement this RFC can verify. R-Epoch-2 and R-Epoch-4 are unchanged. **No envelope field, byte count, size, platform identifier or protocol version changed.**                                                                                                                                                                                      |
| 1.11.0  | 2026-12-07 | **R-Epoch-9 — epoch 0 is reserved, so the series starts at 1, and R-Epoch-3's premise is corrected.** Two Layer B types make epoch zero unrepresentable, and one of them encodes a substrate rule in it: `SeatBinding` refuses a zero epoch because "the advertisement rule is that an advertisement is admissible only when the writer is real, which the substrate expresses as `epoch != 0`", and `nullifier_checked` refuses it because an uninitialised epoch would otherwise produce a value indistinguishable from a real one. **A source that reported `0` at genesis would hand its consumer a value the consumer is built to read as unset, so an unreal writer could be advertised** — precisely what making zero unrepresentable exists to prevent. Both epoch sources in this tree numbered the first epoch 0 and were therefore non-conforming; they now start at 1. **R-Epoch-3's premise is corrected in place**: it said "`0` is a valid epoch — it is the value at genesis", which is false. Its conclusion is unchanged and better grounded — defaulting to `0` produces a value a consumer reads as _unset_, which is worse than a route that is merely invalid on arrival. A source MUST also **refuse rather than wrap** when its computed epoch would exceed `u64::MAX`: that is reachable for a height-derived source, because one block per epoch is admissible at a one-hour block time and a reorg depth of 0, so a height of `u64::MAX` yields `u64::MAX + 1`, and a wrapped epoch would be a small number — exactly what a wrap silently hands back. R-Epoch-2 and R-Epoch-4 are unchanged. **No envelope field, byte count, size, platform identifier or protocol version changed.**                                                                                                   |

| 1.12.0 | 2026-12-08 | **R-Fragmentation — §8.6's mode selection names a field that does not exist, loses the fragmentation gate and the error branch, and collapses three mechanisms into one flag.** §8.6's third and fourth branches read `capabilities.supports_upload`, and **`CapabilityReport` has no such field** — the archived mission `0850v` shows it was planned as `pub supports_upload: bool`, and the implemented type expresses the same capability as `media_capabilities: Option<MediaCapabilities>`, which `select_mode_with_max_text` gates on with `.is_some()`. §8.6's fourth branch also sends to `DOT/F/` **unconditionally** when there is no upload path: it never consults `supports_fragmentation` and has **no branch for "no viable mode"**, so a reader following §8.6 would fragment on an adapter that cannot fragment, and an oversized payload on an adapter that can neither upload nor fragment has no defined outcome. The implementation disagrees and is right — it gates on `supports_fragmentation` and returns `PayloadTooLargeError` — and the archived mission specified all three branches including the error. **§8.6 MUST name the field it means and MUST restore both the gate and the error branch.** Separately, §8.5's own table already distinguishes **three** mechanisms — adapter-level §9 fragmentation (Discord, Slack, IRC, LoRa), native upload (Telegram, Matrix) and transport-native fragmentation (QUIC, BLE, WebRTC) — which §8.6 collapses into one `supports_fragmentation: bool`, making every adapter's declaration ambiguous. **`supports_fragmentation` keeps its broad meaning** (the adapter can deliver a payload larger than `max_payload_bytes` by any mechanism, including chunked native upload), and a **new `supports_native_fragmentation`** names the case where the transport splits and reassembles transparently so the adapter needs no §9 path. The two MUST NOT be conflated: an adapter with both set needs no §9 code, so a reader taking the broad flag to mean "this adapter fragments" would look for an encode path that correctly does not exist and treat its absence as a defect. `supports_receive_fragments` and `max_fragment_size` are recorded as **naming collisions** — both mean native upload, not §9 — and neither may be read as evidence of §9 support. **The new property is specified here and not implemented**: `CapabilityReport` has no such field and adding one touches every adapter constructing the struct, which is mission work. **No envelope field, byte count, size, platform identifier, wire format or protocol version changed**, and §9's fragment structure, ordering and timeout are unchanged. |

| 1.13.0 | 2026-12-09 | **R-Frag-6 and §9.5 — §8.5 assigned fragmentation to a gateway that cannot perform it, and §9.1 fixed no wire layout.** §8.5 said "the gateway fragments it per Section 9", but `PlatformAdapter` has no fragment ingress: its only carrier method takes a complete `DeterministicEnvelope`, every envelope is a fixed 282 bytes, and `from_wire_bytes` rejects any other length — so a gateway calling `send_message` repeatedly would produce duplicate delivery rather than fragmentation. **Ruled: fragmentation is adapter-internal, performed through a shared fragment frame codec rather than invented per adapter**, the same relationship most adapters have with UDP or TCP. §8.5's sentence now names the adapter. Separately, **§9.5 is added and is new normative content**: §9.1 specifies a Rust `struct`, which is not a wire format — `#[repr(C)]` does not fix the layout of a type containing a `Vec`, so two implementations reading §9.1 alone could serialize the same fragment incompatibly. §9.5 fixes §9.1's field order with big-endian `u16`s, giving a 68-byte header, renders it as §8.6's `DOT/F/{base64_frag}` in URL-safe unpadded base64, states that the frame budget is measured in encoded frame characters, and specifies the sizing rule `n_max = 3 * floor(c / 4)` — noting that the tempting `floor(3 * c / 4)` overshoots, since unpadded base64 maps `n` bytes to `4 * ceil(n / 3)` characters and at `c = 6` it yields 4 bytes encoding to 8. The carriers this unblocks are the four whose ceilings sit below a fixed length: Bluetooth 244 bytes and LoRa 256 against a 282-byte envelope, Twitter 280 characters and Bluesky 300 against a 382-character `DOT/1/` frame. **No envelope field, byte count, size, platform identifier or protocol version changed**, and §9.1's structure, self-describing requirement, ordering and timeout are unchanged. |

| 1.13.1 | 2026-12-09 | **§9.5 — fragments MUST be posted as ordinary independent posts on a public platform.** §9.5's wire layout and frame budget were specified in v1.13.0; this adds the transport semantics a second implementer would otherwise have to guess. An adapter MUST NOT reply-chain fragments, MUST NOT rely on the platform's thread or ordering structure to convey `fragment_index`, and MUST NOT require a receiver to consult platform metadata to reassemble — §9.1's self-describing requirement is what makes that possible, since each fragment carries its own `envelope_id`, `fragment_index`, `fragment_total` and `envelope_hash`. The consequence is deliberate and stated: a carrier whose ceiling is below the fixed frame length turns one DOT envelope into several posts that are individually meaningless to a human reader, and only a DOT-aware receiver reassembles them. That is the trade chosen — no social semantics are invented, and reassembly does not become hostage to a platform that may reorder, delete or truncate posts. An adapter MUST also emit a reassembled envelope as a `DOT/1/` frame, so `canonicalize` verifies it through the path that already exists rather than a second one. **No envelope field, byte count, size, platform identifier, wire format or protocol version changed**; §9.5's layout and sizing rule are unchanged. |

| 2.0.0 | 2026-12-09 | **Universal framing — the fragment header shrinks from 68 to 20 bytes, and §8.6's mode ladder is withdrawn.** **The wire format changes, so this is a major version.** Three defects in the old design forced it. **First, the header was redundant.** It carried `envelope_hash`, a BLAKE3-256 over the complete envelope, alongside a 32-byte `envelope_id`. A reassembled message is verified by `DeterministicEnvelope::verify`, which recomputes `envelope_id` from the envelope's own canonical fields and checks the Ed25519 signature over them; an unkeyed hash over the same bytes is a strictly weaker check of the same property. Every one of the twenty-five adapters routes `canonicalize` through `verify`, which is the condition that makes the removal safe. **Second, the header was expensive.** 68 bytes base64-encodes to 98 characters — 40% of a 244-character Bluetooth frame — which forced three frames where two suffice. **Third, §8.6's ladder measured the wrong quantity and was barely used.** It compared the _mesh payload_ length against a text ceiling while the frame must also carry a fixed 282-byte envelope; `dot::transport::select_mode` had exactly one non-test caller across twenty-five adapters, and its capability predicates did not mean what it assumed — `supports_fragmentation` was `true` in thirteen adapters of which five fragment, and in the rest it meant "falls back to a file upload". **§9.1 now carries `set_id: [u8; 16]` — the first 16 bytes of `envelope_id` — plus the two `u16` fields, and no hash.** 128 bits puts a set-id collision at roughly 2^128 BLAKE3 evaluations; that bound matters because a collision would merge two messages' fragments into bytes that then fail verification, so a _reachable_ collision would be a denial of service against an in-flight message rather than a mere correctness bug. An 8-byte id would have kept every carrier at the same frame count, so 16 bytes buys the margin at no cost. **§9.5's layout, header size and minimum budget change accordingly: 20 bytes, and a 34-character minimum frame budget.** **§8.6's mode ladder is withdrawn and replaced by one entry point.** An adapter MUST obtain frames from `frame_message` and MUST NOT construct a frame itself; it supplies the message bytes and one number, the carrier's frame budget in characters, and receives `DOT/1/` when the message fits one frame and `DOT/F/` fragments when it does not. A budget comparison cannot fail the way a capability ladder can. **`RAW/{binary}` is withdrawn**: no adapter ever emitted it and `detect_mode` had no branch for it. Binary carriers carry the same message bytes under their own framing, which is a transport concern and not a DOT encoding mode. **§8.5's per-carrier "Fragment Strategy" column is withdrawn** — it described five mechanisms of which the tree implemented one, and implied bespoke per-carrier strategies to discover. **What is framed is now stated**: a DOT message is `envelope_wire || payload`, so `payload_hash` is a commitment a receiver can actually check. Measured effect on a bare 282-byte envelope: Bluetooth, LoRa and Twitter each drop from 3 frames to 2; Bluesky stays at 2 and IRC at 1. **The envelope's own fields, byte count, signature and `envelope_id` derivation are unchanged**, as are §9.2's ordering and timeout rules. |

| 2.1.0 | 2026-12-09 | **Two carrier ceilings corrected, and the unit of a ceiling is now declared.** **LoRa is 242 bytes, not 256.** A LoRa frame's length field is 8 bits, so the physical layer tops out at 255 bytes, and the application payload is smaller again because the MAC adds 8: 242 is the best case, at the fastest data rates. The old 256 exceeded even the physical layer's maximum, so it could only ever have produced frames the radio cannot send. **No constant is safe at every data rate** — the application payload falls to 51 bytes in EU868 at SF10-SF12 and to 11 bytes at US915 DR0 — so 242 is an upper bound rather than a guarantee, and reading the modem's configured data rate remains open work. A bare 282-byte envelope still needs two frames, so no carrier's frame count changes. **WebRTC's 65536 is the assumed default, not a fixed ceiling.** A data channel's ceiling is negotiated per connection through the `a=max-message-size` SDP attribute (RFC 8841), and the W3C algorithm takes the smaller of the remote's declared size and the local send buffer; **when a peer omits the attribute, 65536 is assumed**. The adapter declared 262,144 — a best-case-browser figure — which both refuses sends a modern peer would accept and permits sends that fail at runtime against a peer that said nothing. It now declares 65536, and the negotiated `RTCSctpTransport.maxMessageSize` supersedes that constant once a data channel is wired. **`CapabilityReport` gains `max_payload_unit`** (`Bytes`, `Chars`, `Utf16Units`, `Graphemes`), because `max_payload_bytes` alone was ambiguous: seven adapters returned a character count from a field named bytes, and `PayloadTooLargeError` reported it as a byte ceiling. This is a minor version: `CapabilityReport` is an in-process struct, not a wire format. **What the column measures is still undecided** — payload ceiling, carrier line limit, or whole-event size — and that question is owned by a mission, not settled here. |

| 2.2.0 | 2026-12-09 | **`supports_native_fragmentation` is implemented, and no adapter in the tree qualifies for it.** R-Frag-4 specified the field and said implementing it was mission work; it is now a field on `CapabilityReport`, declared explicitly inside `capabilities()` by all twenty-five adapter surfaces. **Every declaration is `false`, and that is measured rather than defaulted.** QUIC frames its own stream and drops a fragment frame after consuming its payload to keep the stream aligned; Bluetooth emits §9 fragments itself and holds its reassembly store inside `#[cfg(test)]`; WebRTC has no data channel wired at all. LoRa, IRC, Twitter and Bluesky reassemble with their own store — the opposite mechanism — and the upload carriers split nothing. **A gate fails the build** if an adapter declares `true` without a non-test reassembly path, or fails to declare the field at all. **R-Frag-1's field enumeration is corrected to eleven fields**, adding `max_payload_unit` and `supports_native_fragmentation`, so an implementer enumerating construction sites from this RFC sees the struct the tree has. **R-Frag-3's and R-Frag-4's citations to §8.5's withdrawn Fragment Strategy column are repaired**: the three mechanisms are restated as mechanisms, and which carriers qualify is now measured per adapter rather than read off a column v2.0.0 removed. This is a minor version: `CapabilityReport` is an in-process struct and no wire format changes. |

## Related RFCs

- RFC-0843 (Networking): OCTO-Network Protocol — native P2P foundation
- RFC-0851 (Networking): Gateway Discovery Protocol — gateway discovery
- RFC-0852 (Networking): Deterministic Gossip Protocol — propagation
- RFC-0853 (Networking): Overlay Cryptography — encryption layer
- RFC-0855 (Networking): Mission Overlay Networks — mission overlays
- RFC-0856 (Networking): Deterministic Route Selection — routing
- RFC-0009 (Process): Identity Management — identity model
- RFC-0126 (Numeric): Deterministic Serialization — canonical encoding
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution classes

## Related Use Cases

- [Decentralized Mission Execution](../../../docs/use-cases/decentralized-mission-execution.md)
- [Agent Marketplace](../../../docs/use-cases/agent-marketplace.md)
- [Hybrid AI-Blockchain Runtime](../../../docs/use-cases/hybrid-ai-blockchain-runtime.md)
- [Privacy-Preserving Query Routing](../../../docs/use-cases/privacy-preserving-query-routing.md)

## R-Epoch: this RFC does not specify the overlay epoch's producer

**Added in v1.8.0.** §5.1 declares the overlay sequence's `epoch` field to be a
"Network epoch (consensus-derived)", and §5.3 requires that consensus ordering
remain independent of NTP, platform timestamps, the local system clock and
timezone differences. **This RFC never says what consensus derives the epoch, and
the tree has no producer for it.** RFC-0858 rests at least five normative rules
on "the network's current epoch (RFC-0850 §5)" — including a MUST that a source
which cannot learn the network's epoch MUST NOT construct a route — so a reader
following the citation arrives here and finds a term with no referent.

### What is actually true

- **`block_height` and `chain_block_height` are consumed, not produced.** The
  state-machine engine takes `block_height` as a parameter and raises
  `FutureBlock` against a head it is given; the reputation anchor's
  `chain_block_height` is `Option<u64>`, `None` at submission. Both are
  **observed**, and nothing in this tree emits them.
- **No epoch producer, and no chain head producer, exists.** This is not a
  wiring task. It is an architectural decision about **who is the clock**.

### Rules

**R-Epoch-1.** The overlay `epoch` is an **input a deployment supplies**, not a
value this RFC derives. An implementation MUST NOT invent one locally and MUST
NOT derive one from a physical clock: §5.3's independence requirement binds the
derivation as well as the ordering, so a locally invented epoch would be exactly
the prohibited dependence.

**R-Epoch-2.** This RFC specifies **no** epoch source, and **no** consensus from
which one could be derived. A deployment selects a source; RFC-0855p-b §R-Clock
specifies the registry shape that makes the selection a governance choice rather
than a protocol constant, and the sources a deployment may register are its own.

**R-Epoch-3.** A consumer MUST treat the absence of an epoch producer as a
**refusal**, not as epoch zero. An implementation that defaults to `0` when it
cannot learn the network's epoch silently constructs routes that are invalid
from the moment they are built. The refusal is the correct behaviour, and it is
what RFC-0858's source-side rule already requires. (Premise corrected in
v1.11.0: this rule previously said "`0` is a valid epoch — it is the value at
genesis". **It is not.** `0` is the reserved "unset" encoding of the tree's
epoch-consuming types, and R-Epoch-9 states the consequence. The rule's
conclusion is unchanged and is now better grounded: defaulting to `0` produces
a value a consumer is built to read as _unset_, which is worse than a route
that is merely invalid on arrival.)

**R-Epoch-4.** Until a producer exists, **no implementation of this tree can
satisfy RFC-0858's epoch-dependent MUSTs**. That is stated here rather than left
for a reader to discover: the rules are correct, and the substrate they depend on
does not exist yet.

### The epoch does not need to be a time (added in v1.9.0)

R-Epoch-4 is unchanged and remains true: no producer exists in this tree. What
v1.9.0 changes is **what the missing producer has to be**, and it is a smaller
thing than the previous revisions implied.

**R-Epoch-5.** The epoch does **not** need to be derived from time. RFC-0858's
requirements on the epoch are that it is a monotonically increasing `u64` the
network advances on a **fixed schedule**, whose duration is **at least one
hour**. Not one of those is a statement about wall time; all three are
statements about an **agreed integer advancing on an agreed schedule**. A
consensus that agrees on a **height** therefore suffices, and a consensus that
agrees on **time** is a strictly stronger requirement than this RFC's consumers
need. An implementation MUST NOT build a time-synchronisation consensus in
order to obtain an epoch when an agreed height is available.

**R-Epoch-6.** A source derived from an agreed block height conforms to §5.3 and
R-Epoch-1 **more** strictly than a time-derived one, not less. §5.3 forbids
consensus ordering depending on NTP, platform timestamps, the local system
clock or timezone differences, and R-Epoch-1 extends that to the **derivation**.
A height contains no physical clock at all. The one-hour minimum is enforced
against the chain's **declared** block time — a deployment parameter, not a
measurement — and that is stated as the limit it is: if the chain's real block
time drifts above the declared one, the epoch is shorter than the source was
built to promise, and the source cannot detect it.

**R-Epoch-7.** The height a source reads MUST be **finalized**. An unfinalized
head can be reorganised away, which lowers the epoch. A height-derived source
MUST therefore declare `monotonic: false`, and the registry's fence refuses the
regression (RFC-0855p-b §R-Clock-12) rather than trusting the source.

**What this resolves, and what it does not.** The question was previously
"which consensus agrees on _when_", and three answers were considered and
rejected: a PBTS-style time consensus is a consensus modification rather than a
clock; an attested beacon's operator can refuse to advance it, which is a
censorship surface; and a quorum-attested time is attacker-chosen while no
validator set or voting power exists. **None of those is needed**, because the
question was stronger than the requirement. The question is now "which chain
finalizes a height", which is the substrate this project already intends to
build. R-Epoch-2 is unchanged — this RFC still specifies no chain and no source
— and R-Epoch-4 is unchanged: nothing in this tree emits a finalized height
today, so a height-derived source refuses exactly as a time-derived one does.

**R-Epoch-8.** A height-derived source MUST be configured so that its epoch is
**strictly longer** than the chain's declared reorg depth, and MUST refuse a
configuration in which it is not. RFC-0858 §2.1 defines the epoch as "a
monotonically increasing u64"; a reorg of the declared depth that crosses an
epoch boundary makes it not one. This is the single configuration in which a
height-derived source can be built into a state RFC-0858 forbids, so it is
refused at construction rather than discovered when the chain reorganises.

**A reorg is an availability event, and the rule says so.** RFC-0855p-b's fence
keeps a high-water mark per `(clock, scope)`, so once an epoch has been read at
`e`, every read below `e` is refused **until the chain advances back to `e`**. A
node that has read epoch 10 and sees a reorg to epoch 9 cannot construct routes
for as long as the chain sits below 10. That is deliberate — accepting the
regressed epoch would contradict "monotonically increasing" — but it is a real
availability cost, and an implementation MUST NOT discover it during an
incident. `reset_fence` MUST NOT be used to paper over a reorg: it discards the
fence, so a caller using it accepts an epoch the chain has rolled back. Its
purpose is a deliberate epoch-series reset — a test, or a migration.

**What R-Epoch-8 does not bound.** A reorg **deeper** than the deployment
declared is outside this rule. Such a reorg reaches the fence, which refuses it
and holds until the chain catches up. The declared depth is therefore a claim
the deployment stands behind, exactly as the declared block time is in
R-Epoch-6, and neither is a measurement this RFC can verify.

**R-Epoch-9.** A conforming epoch source MUST NOT report epoch `0`. **The epoch
series starts at 1.** Two Layer B types make epoch zero unrepresentable, and one
of them encodes a substrate rule in it: `SeatBinding` refuses a zero epoch
because "the advertisement rule is that an advertisement is admissible only when
the writer is real, which the substrate expresses as `epoch != 0`", and
`nullifier_checked` refuses it because an uninitialised epoch would otherwise
produce a value indistinguishable from a real one. A source that reported `0` at
genesis would hand its consumer a value the consumer is built to read as
**unset** — so an unreal writer could be advertised, which is exactly what
making zero unrepresentable exists to prevent. Starting the series at 1 is the
minimal way to honour a reservation the tree already made; it is not a remap
bolted on to dodge a sentinel.

**A source MUST refuse rather than wrap when its computed epoch would exceed
`u64::MAX`.** This is reachable for a height-derived source and not for a
time-derived one: with one block per epoch — admissible at a one-hour block time
and a declared reorg depth of 0 — a height of `u64::MAX` yields `u64::MAX + 1`.
A wrapped epoch would be a small number, and a small number is exactly what a
wrap silently hands back, so the refusal is the correct behaviour.

## R-Fragmentation: §8.6's mode selection names a field that does not exist, and collapses three mechanisms into one flag

**Added in v1.12.0.** §8.6 is the normative mode-selection algorithm, and a
reader implementing it from this document alone cannot do so. Three separate
defects, all measured against the tree.

### R-Frag-1 — `capabilities.supports_upload` does not exist

§8.6's third and fourth branches read:

```text
- If `payload.len() > max_text_bytes && capabilities.supports_upload` → `DOT/2/{msg_id}` (native mode)
- If `payload.len() > max_text_bytes && !capabilities.supports_upload` → `DOT/F/{fragment}` (fragment mode)
```

**`CapabilityReport` has no `supports_upload` field.** Its fields are
`max_payload_bytes`, `max_payload_unit`, `supports_fragmentation`,
`supports_encryption`, `supports_raw_binary`, `rate_limit_per_second`,
`media_capabilities`, `supports_receive_fragments`,
`supports_edited_messages`, `max_fragment_size` and
`supports_native_fragmentation`. The archived mission `0850v-dot-dual-binary-transport`
shows the field was **planned** — its trait sketch carries
`pub supports_upload: bool` — and the implemented type expresses the same
capability as `media_capabilities: Option<MediaCapabilities>` instead.

So the RFC's algorithm references a name that was never built, and the flag the
tree actually reads is an `Option`, not a `bool`. The implemented
`select_mode_with_max_text` gates native upload on
`capabilities.media_capabilities.is_some()`.

**§8.6 MUST name the field it means.** This RFC specifies an algorithm; an
algorithm over a field that does not exist is not a specification.

### R-Frag-2 — the text lost the fragmentation gate and the error branch

§8.6's fourth branch sends to `DOT/F/` **unconditionally** whenever there is no
upload path. It never consults `supports_fragmentation`, and it has no branch for
"no viable mode" — so a reader following §8.6 would fragment on an adapter that
cannot fragment.

The implementation disagrees, and it is right:

```rust
// 4. Fragment mode (split into platform-sized chunks)
if capabilities.supports_fragmentation {
    return Ok(TransportMode::Fragment);
}

// 5. No viable mode
Err(PayloadTooLargeError { payload_len, max_payload: capabilities.max_payload_bytes })
```

The archived mission `0850v` specified **all three** branches, including the
error:

```text
- If payload.len() > max_text_bytes && !capabilities.supports_upload && capabilities.supports_fragmentation → Use `DOT/F/{fragment}`
- If payload.len() > max_text_bytes && !capabilities.supports_upload && !capabilities.supports_fragmentation → Error: payload too large
```

**§8.6's normative text MUST restore the `supports_fragmentation` gate and the
error branch.** The error branch matters most: without it, an oversized payload
on an adapter that can neither upload nor fragment has no defined outcome, and
the only safe outcome is a refusal.

### R-Frag-3 — three mechanisms, one flag

§8.5's own table already distinguishes three different ways a carrier handles a
payload larger than its inline limit:

| Mechanism                          | §8.5 wording                                                                                                   | Carriers                         |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------- | -------------------------------- |
| **Adapter-level §9 fragmentation** | "Multi-message with sequence markers", "Multi-line with sequence markers", "Mandatory fragmentation"           | Discord, Slack, IRC, LoRa        |
| **Native upload**                  | "Document attachment for large fragments", "media upload for large payloads"                                   | Telegram, Matrix                 |
| **Transport-native fragmentation** | "Stream-level framing, no fragmentation needed", "Multi-advertisement reassembly", "DataChannel fragmentation" | QUIC, BLE, WebRTC                |
| **None**                           | "Text only, no fragmentation", "No fragmentation needed"                                                       | Signal, Nostr, WhatsApp, Webhook |

**The "§8.5 wording" column above quotes a column this RFC withdrew in v2.0.0.**
The mechanisms are real and distinct, and they stand on their own; the quoted
phrases and the carrier lists do not. An implementer following this table as a
claim about §8.5 will look for a column that is no longer there.

These are not three names for one thing:

- **Adapter-level §9 fragmentation** requires the adapter to emit
  `EnvelopeFragment`s and to run a reassembly buffer with a timeout. The adapter
  owns both halves.
- **Native upload** requires the adapter to call a platform media API and
  reference the result by message id. The adapter splits nothing and reassembles
  nothing; it uploads, and `download_media` resolves the reference.
- **Transport-native fragmentation** requires **no adapter code at all** — the
  carrier splits and reassembles transparently. A QUIC stream or a BLE
  advertisement sequence is already a reassembly mechanism.

§8.6 collapses all three into a single `supports_fragmentation: bool`, which is
why an adapter's declaration of it is currently ambiguous: a reader cannot tell
whether the adapter chunks uploads, implements §9, or rides a transport that
handles it.

### R-Frag-4 — `supports_fragmentation` keeps its broad meaning; transport-native fragmentation gets its own property

**`supports_fragmentation` means: this adapter can deliver a payload larger than
`max_payload_bytes`, by any mechanism** — chunked native upload, adapter-level
§9 `EnvelopeFragment`, or a transport that fragments natively. An adapter that
uploads in chunks satisfies it.

**A new property, `supports_native_fragmentation: bool`, means: the transport
itself splits an oversized payload and reassembles it transparently, so the
adapter needs no §9 encode path and no reassembly buffer.** QUIC stream framing,
BLE multi-advertisement reassembly and WebRTC DataChannel fragmentation are the
mechanisms that would qualify. §8.5 no longer carries a per-carrier strategy
column — v2.0.0 withdrew it — so which carriers qualify is **measured per
adapter**, not read off a table.

The two MUST NOT be conflated, and the reason is operational rather than
aesthetic: an adapter with `supports_native_fragmentation: true` and
`supports_fragmentation: true` needs **no §9 code**, so a reader who takes the
broad flag to mean "this adapter fragments" would look for an encode path that
correctly does not exist — and, worse, would treat its absence as a defect. A
reader who takes the narrow flag to mean "this adapter cannot fragment" would
route around a carrier that handles it.

`supports_native_fragmentation` is `false` by default. An adapter MUST NOT set
it `true` unless the transport reassembles transparently and the adapter
therefore requires no §9 path.

### R-Frag-5 — `supports_receive_fragments` is not §9 fragmentation

The substrate's `supports_receive_fragments` is documented as receiving
**DOT/2** messages — "a `RawPlatformMessage` whose `payload` is a DOT/1 caption
and whose `metadata["document_id"]` carries a platform-specific file reference
that `download_media` can resolve". That is native upload, not §9
fragmentation.

`max_fragment_size` carries the same conflation in its own doc comment: it is
"the largest payload the adapter will **upload** as a single fragment".

**Neither field MAY be read as evidence that an adapter implements §9.** The
name `supports_receive_fragments` is a naming defect — it says "fragments" and
means "media references" — and this RFC records the collision rather than
renaming a substrate field from a document.

### What this does not change

No envelope field, byte count, size, platform identifier, wire format or
protocol version changes. §9's `EnvelopeFragment` structure, its self-describing
requirement, its ordering and its timeout are **unchanged** — this amendment
corrects §8.6's mode selection and names a distinction §8.5 already drew.

`supports_native_fragmentation` is **implemented as of v2.2.0**: the field exists
on `CapabilityReport` and every adapter surface declares it explicitly inside
`capabilities()`. **Every adapter in the tree declares `false`**, and that is a
measured outcome rather than a default — none of the three mechanisms above is
performed by a transport in this tree. QUIC frames its own stream and drops a
fragment frame after consuming its payload; Bluetooth emits §9 fragments itself
and holds its reassembly store inside `#[cfg(test)]`; WebRTC has no data channel
wired at all. A gate fails the build if an adapter declares `true` without a
non-test reassembly path, or fails to declare the field at all.

### R-Frag-6 — §8.5 assigned fragmentation to a gateway that cannot perform it

**Added in v1.13.0.** §8.5 opened with "When an envelope exceeds the adapter's
`max_payload_bytes`, **the gateway** fragments it per Section 9." No gateway can.

`PlatformAdapter` exposes seven methods, and the only one that puts bytes on a
carrier is:

```rust
async fn send_message(
    &self,
    domain: &BroadcastDomainId,
    envelope: &DeterministicEnvelope,
    payload: &[u8],
) -> Result<DeliveryReceipt, PlatformAdapterError>;
```

It takes a **whole envelope**. There is no fragment parameter and no fragment
method. Every `DeterministicEnvelope` is a fixed 282 bytes — 218 signing bytes
plus a 64-byte signature — and `from_wire_bytes` rejects any other length, so a
gateway that wanted to fragment per §9 would have to call `send_message` several
times with complete envelopes. That is duplicate delivery, not fragmentation.

**Ruling.** Fragmentation is **adapter-internal**, performed through a shared
fragment frame codec rather than invented per adapter — the same relationship
most adapters already have with UDP or TCP. §9.5 specifies that codec's wire
layout and frame budget. `octo-network`'s `dot::fragment_frame` implements it.

The evidence that the sentence was never implemented is that the carriers whose
ceilings sit below the fixed envelope length simply could not transmit:

| Carrier   | Ceiling   | Fixed frame it must fit | Before v1.13.0             |
| --------- | --------- | ----------------------- | -------------------------- |
| Bluetooth | 244 bytes | 282 bytes               | rejected every envelope    |
| LoRa      | 242 bytes | 282 bytes               | rejected every envelope    |
| Twitter   | 280 chars | 382 chars               | posted an over-limit frame |
| Bluesky   | 300 chars | 382 chars               | posted an over-limit frame |

The 382-character frame is `DOT/1/` plus base64 of 282 bytes: 282 is `3 * 94`,
so base64 yields exactly 376 characters unpadded, and `6 + 376 = 382`. Neither
RFC stated the comparison — RFC-0858 §2.7.7 gives BLE 244 bytes and the envelope
a fixed 282 bytes **in the same paragraph** without noticing 244 is smaller,
because BLE is excluded from onion routes for being too small and so never binds
there. Exclusion from onion routing is not a reason to leave a carrier unable to
transmit one frame.

**What this changes.** §8.5's sentence now names the adapter. §9.5 is added, and
it is genuinely new normative content: §9.1's `struct` fixed no byte layout, so
before v1.13.0 two implementations could serialize the same fragment
incompatibly. No envelope field, byte count, size, platform identifier or
protocol version changes, and §9.1's structure, self-describing requirement,
ordering and timeout are unchanged.
