---
title: "RFC-0851: Gateway Discovery Protocol (GDP)"
status: Accepted
version: 1.2.0
created: 2026-05-25
updated: 2026-12-26
authors:
  - CipherOcto Core Team
related:
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0843 (Networking): OCTO-Network Protocol
  - RFC-0009 (Process): Identity Management
  - RFC-0126 (Numeric): Deterministic Serialization
---

# RFC-0851: Gateway Discovery Protocol (GDP)

## Status

Accepted (2026-06-17) — v1.2.0 amendment (2026-12-26): RFC-0854p-b §11 acceptance edit — `GatewayAdvertisement` gains `vk_roots_root` (field 11), `version = 2`, five-field endpoint order, DCS fields 1–12 signed preimage, and the version-2 GADV test vector. (Prior: v1.1.4 amendment (2026-12-19): the `OverlayEndpoint.bandwidth_class` range rule is stated normatively and RFC-0858 §5.2.1 cites it.)

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

The Gateway Discovery Protocol (GDP) defines how CipherOcto nodes discover gateways, advertise capabilities, establish overlay topology, exchange route metadata, negotiate transport compatibility, maintain deterministic peer visibility, resist Sybil and eclipse attacks, and bootstrap decentralized mission overlays.

GDP is the overlay equivalent of:

| Internet Analogy | GDP Equivalent                |
| ---------------- | ----------------------------- |
| DNS              | Gateway identity resolution   |
| BGP              | Overlay route advertisement   |
| ARP              | Local overlay discovery       |
| DHT bootstrap    | Initial peer acquisition      |
| mDNS             | Local opportunistic discovery |

GDP extends RFC-0843 (OCTO-Network Protocol) peer discovery with overlay-specific gateway capabilities, transport advertisements, and deterministic discovery ordering.

## Dependencies

**Requires:**

- RFC-0850 (Networking): DOT — gateway identity, broadcast domains
- RFC-0843 (Networking): OCTO-Network Protocol — base peer discovery
- RFC-0009 (Process): Identity Management — identity model
- RFC-0126 (Numeric): Deterministic Serialization — canonical encoding

**Optional:**

- RFC-0860 (Networking): Proof-of-Relay — trust scoring integration

## Design Goals

| Goal                         | Target                       | Metric                                             |
| ---------------------------- | ---------------------------- | -------------------------------------------------- |
| G1: Sovereign Discovery      | No centralized registry      | Zero single points of failure                      |
| G2: Deterministic Visibility | Canonical discovery ordering | Identical output from identical input              |
| G3: Platform Independence    | Transport-agnostic           | Works across all DOT carriers                      |
| G4: Byzantine Tolerance      | Adversarial-resistant        | Survive f < n/3 malicious gateways (BFT threshold) |
| G5: Opportunistic Networking | Dynamic route acquisition    | <5s discovery time                                 |
| G6: Partition Recovery       | Autonomous healing           | Convergence after partition                        |
| G7: Replay Safety            | Canonical advertisements     | Zero replay acceptance                             |
| G8: Scalable Federation      | Millions of gateways         | Sublinear overhead                                 |

## Motivation

### CAN WE? — Feasibility Research

Research confirms feasibility through:

- **Kademlia DHT** (RFC-0843) provides battle-tested peer discovery at scale
- **OpenClaw channel adapters** demonstrate multi-platform gateway discovery
- **BGP route advertisement** provides proven model for distributed route propagation
- **mDNS/Bonjour** demonstrates local network discovery without central authority

### WHY? — Why This Matters

Without GDP:

- Gateways cannot find each other — overlay network cannot form
- New nodes cannot bootstrap — network cannot grow
- Route information cannot propagate — deterministic routing fails
- Sybil attacks are undetectable — network integrity compromised

## Specification

### 1. Gateway Identity

Every gateway possesses a sovereign cryptographic identity (extends RFC-0850 Section 3.2):

GDP uses the canonical `GatewayIdentity` struct defined in RFC-0850 Section 3.2. The `gateway_class` field uses the `GatewayClass` enum (not raw `u16`). Any field additions MUST be made in RFC-0850 and referenced here.

**C-GDP-3 fix:** RFC-0851 now references RFC-0850's `GatewayClass` enum for `gateway_class` instead of raw `u16`. The implementation at `crates/octo-network/src/dot/gateway.rs` uses `GatewayClass` consistently.

### 2. Discovery Scope

GDP defines discovery scopes for gateway visibility. These are the **canonical** discovery scopes used by all overlay protocols.

```rust
#[repr(u16)]
enum DiscoveryScope {
    Local = 0x0001,       // Same broadcast domain
    Regional = 0x0002,    // Geographic/latency region
    Mission = 0x0003,     // Temporary overlay visibility
    Global = 0x0004,      // Entire DOT mesh
    Private = 0x0005,     // Invite-only discovery
    Consensus = 0x0006,   // Validator/consensus node discovery
}
```

**C-GDP-1 fix — DiscoveryScope vs MON MissionDiscoveryScope:**

RFC-0855 (MON) defines `MissionDiscoveryScope` (a separate enum with different semantics) for mission-specific visibility. MON's scopes describe **who can discover a mission**, while GDP's scopes describe **how broadly a gateway advertises**. The mapping is:

| MON MissionDiscoveryScope | GDP DiscoveryScope     | Notes                                            |
| ------------------------- | ---------------------- | ------------------------------------------------ |
| Public                    | Global                 | Mission discoverable by all gateways             |
| InviteOnly                | Private                | Mission discoverable only by invited gateways    |
| Stealth                   | Private + stealth flag | Mission existence hidden, requires discovery key |
| Federated                 | Regional               | Mission discoverable within trusted federation   |
| Ephemeral                 | Mission                | Mission discoverable within mission lifetime     |

MON uses a separate `MissionDiscoveryScope` enum (`#[repr(u16)]` starting at `0x0100`) to avoid discriminant collision.

**C-GDP-5 fix — DiscoveryScope vs RouteScopeFlag (RFC-0856):**

RFC-0856 defines `RouteScopeFlag` as a `#[repr(u64)]` bitmask. GDP's `DiscoveryScope` uses `#[repr(u16)]` sequential discriminants. The mapping between them is:

| GDP DiscoveryScope | DRS RouteScopeFlag | Type               | Notes                            |
| ------------------ | ------------------ | ------------------ | -------------------------------- |
| Local (0x0001)     | Local (0x0010)     | u16 enum → u64 bit | Different repr, different values |
| Regional (0x0002)  | Regional (0x0002)  | u16 enum → u64 bit | Same value, different types      |
| Mission (0x0003)   | Mission (0x0004)   | u16 enum → u64 bit | Different values                 |
| Global (0x0004)    | Global (0x0001)    | u16 enum → u64 bit | Different values                 |
| Private (0x0005)   | Private (0x0008)   | u16 enum → u64 bit | Different values                 |
| Consensus (0x0006) | Consensus (0x0020) | u16 enum → u64 bit | Different values                 |

**Conversion function:** `route_scope_from_discovery(scope: DiscoveryScope) -> RouteScopeFlag` MUST be defined in the implementation. GDP scope is for discovery visibility; DRS scope is for route domain isolation. Both are needed but serve different purposes.

**C-GDP-2 fix — RFC-0008 Execution Class Mapping:**

| GDP Operation                                                  | Execution Class | Rationale                     |
| -------------------------------------------------------------- | --------------- | ----------------------------- |
| Advertisement serialization                                    | Class A         | Consensus-critical identity   |
| Advertisement signature verification                           | Class A         | Consensus-critical validation |
| Discovery ordering by (network_id, gateway_id, sequence, hash) | Class A         | Consensus-critical ordering   |
| Cache eviction ordering                                        | Class A         | Consensus-critical state      |
| Heartbeat verification                                         | Class A         | Consensus-critical liveness   |
| Heartbeat failure detection                                    | Class A         | Consensus-critical liveness   |
| Route scoring (integer arithmetic)                             | Class A         | Consensus-critical scoring    |
| Gateway discovery (finding gateways)                           | Class B         | Configurable timeouts         |
| Discovery lifecycle transitions                                | Class B         | Configurable timeouts         |
| Advertisement propagation                                      | Class C         | Transport-dependent           |
| Platform adapter I/O                                           | Class C         | Inherently non-deterministic  |

### 3. Discovery Plane vs Data Plane

| Plane           | Function                    | Protocol       |
| --------------- | --------------------------- | -------------- |
| Discovery Plane | Gateway visibility/topology | GDP            |
| Data Plane      | Actual envelope routing     | DOT (RFC-0850) |

### 4. Gateway Advertisement (GADV)

```rust
struct GatewayAdvertisement {
    version: u16,                   // MUST be 2 (0x0002); version-1 advertisements are not accepted
    gateway_id: [u8; 32],
    network_id: u32,
    sequence: u64,                  // Strictly monotonic per gateway
    logical_timestamp: u64,
    gateway_class: u16,
    capabilities_root: [u8; 32],    // Merkle root of capabilities
    transport_root: [u8; 32],       // Merkle root of transport endpoints
    route_root: [u8; 32],           // Merkle root of route vectors
    trust_root: [u8; 32],           // Trust score commitment (RFC-0860)
    vk_roots_root: [u8; 32],        // Field 11: Merkle root of accepted VK manifest roots (RFC-0854p-b §4)
    overlay_endpoints: Vec<OverlayEndpoint>, // Field 12
    signature: [u8; 64],            // Field 13
}
```

Under RFC-0126 the fields carry ids 1–13 in declaration order: `vk_roots_root` is field 11, `overlay_endpoints` is field 12, and `signature` is field 13. The advertisement `version` becomes `0x0002`; a version-1 advertisement is not accepted.

**Canonicalization:** Endpoint ordering by `(transport_type, endpoint_hash, priority, bandwidth_class, flags)` (RFC-0854p-b §4's five-field refinement of the two-field order), capability ordering by enum value, route ordering by `(destination, next_hop)` — all lexicographic. A version-2 decoder MUST require the decoded `overlay_endpoints` list to be strictly ascending in the five-field order; a list with an adjacent pair not strictly ascending — including two entries equal in all five fields — is malformed and the advertisement is refused. A verifier MUST NOT sort or re-encode the received list before verifying.

**Signing preimage:** The gateway signature covers the canonical DCS encoding of fields 1–12 (field id + value, in declaration order), including `vk_roots_root` (field 11) and `overlay_endpoints` (field 12); `signature` (field 13) is excluded. The encoding of field 12 is fixed: `[u8; 32]` fields are 32 raw bytes; an `OverlayEndpoint` (§6) is the DCS struct of its five declared fields 1–5 (`u32_be(field_id)` then value: `transport_type` `u16` big-endian, `endpoint_hash` 32 raw bytes, `priority` `u16` big-endian, `bandwidth_class` `u16` big-endian, `flags` `u64` big-endian); `overlay_endpoints` is `DVEC<OverlayEndpoint>` (`u32_be(count)` then each endpoint), with the endpoints ordered strictly ascending by `(transport_type, endpoint_hash, priority, bandwidth_class, flags)` before encoding. That ordering is part of the signed preimage, not only of the Merkle computation. This replaces the shipped values-only preimage of fields 1–10 that omits `overlay_endpoints`; a version-2 implementer MUST NOT reuse it.

**Merkle Root Computation:**

All Merkle roots other than `vk_roots_root` (`capabilities_root`, `transport_root`, `route_root`, `trust_root`) use the same algorithm:

1. Canonicalize the items (sort by the ordering rules above)
2. Compute leaf hashes: `leaf_i = BLAKE3-256(canonical_bytes(item_i))`
3. Build binary Merkle tree: `parent = BLAKE3-256(left_child || right_child)`
4. If odd number of leaves, duplicate the last leaf
5. The root is the hash of the final parent node

**Empty sets:** If a set is empty, the Merkle root is `[0x00; 32]` (all zeros).

**`vk_roots_root` is excluded from the RFC-0851 algorithm above** and follows RFC-0854p-b §4's domain-separated, non-duplicating tree over `(mission_id, vk_root)` pairs sorted ascending by `mission_id`:

```text
leaf_hash(mission_id, vk_root) =
    BLAKE3(0x00 || "cipherocto/vk/advert/leaf/v1" || mission_id || vk_root)
internal(left, right) = BLAKE3(0x01 || left || right)
For n > 1, split at k = largest power of two strictly less than n:
    root = internal(MTH(leaves[..k]), MTH(leaves[k..]))
An odd trailing leaf is its own subtree and is never duplicated.
An empty set yields [0x00; 32].
```

### 5. Capability Advertisement

```rust
#[repr(u64)]
enum GatewayCapability {
    // Base capabilities (inherited from RFC-0850 GatewayRoleFlags)
    Edge = 0x0001,
    Relay = 0x0002,
    Consensus = 0x0004,
    Archive = 0x0008,
    Stealth = 0x0010,
    Translation = 0x0020,

    // GDP-specific extensions (HIGH-1 fix: aligned with RFC-0850 base)
    Storage = 0x0040,
    OnionRelay = 0x0080,
    AIExecution = 0x0100,
    VectorIndex = 0x0200,
    ZkVerification = 0x0400,
    MissionCoordinator = 0x0800,
}
```

**HIGH-1 fix:** `GatewayCapability` now uses `#[repr(u64)]` bitmask positions aligned with RFC-0850's `GatewayRoleFlags` for the base 6 (Edge through Translation). GDP-specific extensions use higher bit positions (0x0040+). This resolves the contradiction between Section 6, M-GDP-10, and RFC-0850.

### 6. Transport Advertisement

```rust
struct OverlayEndpoint {
    transport_type: u16,        // Per RFC-0850 platform types
    endpoint_hash: [u8; 32],    // BLAKE3-256 of platform endpoint ID
    priority: u16,              // Lower = preferred
    bandwidth_class: u16,       // 0-255; the range rule is stated below
    flags: u64,
}
```

**The `bandwidth_class` range rule, stated once (added in v1.1.4).** `bandwidth_class` is a
value in the range **0 to 255 inclusive**, carried in a `u16` field. This is the single
definition of the field's range, and RFC-0858 §5.2.1 cites it rather than defining a second
one: a gateway MUST NOT advertise a `bandwidth_class` above 255, and a reader MUST reject — not
truncate — an advertisement whose value exceeds 255, including when RFC-0858's `TransportVector`
narrows the same quantity to `u8`. A value above 255 is invalid, not a wider class.

### 7. Route Vector

```rust
struct RouteVector {
    destination_gateway: [u8; 32],
    next_hop: [u8; 32],
    hop_count: u16,
    trust_weight: u32,
    latency_class: u16,
    bandwidth_class: u16,
}
```

**Deterministic scoring (integer-only):** `score = trust_weight * 5 + bandwidth_class * 3 + latency_class * 2`

**Note:** All weights are integers multiplied by 10 to eliminate floating-point arithmetic. Per RFC-0008, consensus-critical scoring MUST use Class A (Protocol Deterministic) operations. Floating-point is forbidden. See RFC-0105 (DQA) for the deterministic numeric foundation.

### 8. Discovery Lifecycle

**Bootstrap:** Seed list → QR/blob → Local broadcast → Existing DOT domain → Trusted peers → Mission invitation

**Expansion:** Gateway A advertises peers → peer graph expands recursively (DHT-like)

**Stabilization:** Maintain preferred gateways, trust-weighted neighbors, route diversity, anti-eclipse diversity.

### 9. Discovery Ordering

All advertisements sorted by: `(network_id, gateway_id, sequence, advertisement_hash)`

Sequence MUST be strictly monotonic. Violation → rejection.

### 10. Gateway Cache

```rust
struct GatewayCacheEntry {
    advertisement_hash: [u8; 32],
    first_seen: u64,
    last_seen: u64,
    trust_score: u32,
    identity: GatewayIdentity,
    /// MUST be sorted by enum value (ascending) for deterministic Merkle computation
    capabilities: Vec<GatewayCapability>,
    /// MUST be sorted by (transport_type, endpoint_hash, priority, bandwidth_class, flags) for deterministic Merkle computation
    endpoints: Vec<OverlayEndpoint>,
}
```

**Determinism Requirement:** `capabilities` MUST be sorted by `GatewayCapability` enum value (ascending) and `endpoints` MUST be sorted by `(transport_type, endpoint_hash, priority, bandwidth_class, flags)` (lexicographic, RFC-0854p-b §4's five-field order) before Merkle root computation. This ensures all nodes compute identical `capabilities_root` and `transport_root` for the same advertisement. The five-field order governs both the `transport_root` input and gateway-cache sorting, so a list tying on `(transport_type, endpoint_hash)` has a deterministic order and a §10-following node agrees with a §4 verifier.

**Deterministic eviction:** Uses the composite eviction formula defined in Section 13 (M-GDP-2). Lower eviction_score → evicted first. Ties broken by lexicographic `gateway_id`.

### 11. Anti-Sybil Mechanisms

GDP MUST assume adversarial gateway creation. Anti-sybil integrates with RFC-0860 (PoRelay) Section 7.

**11.1 Stake-Gated Discovery**

Minimum stake required per discovery scope (per BLUEPRINT dual-stake model):

| Scope     | OCTO Global Stake | OCTO-B Role Stake  | Rationale                            |
| --------- | ----------------- | ------------------ | ------------------------------------ |
| Local     | 0                 | 0                  | Same broadcast domain, trust assumed |
| Regional  | 500 OCTO          | 50 OCTO-B          | Moderate barrier                     |
| Mission   | Mission-defined   | Mission-defined    | Per MON governance                   |
| Global    | 1,000 OCTO        | 100 OCTO-B         | Highest barrier, Sybil-resistant     |
| Private   | Invite-only       | Inviter-determined | Trust delegated to inviter           |
| Consensus | 1,000 OCTO        | 200 OCTO-B         | Validator-grade trust required       |

The 1,000 OCTO global minimum comes from `docs/01-foundation/whitepaper/v1.0-whitepaper.md` §11.2.4 (Dual-Stake Anti-Sybil model).

**11.2 Diversity Constraints**

Gateways MUST maintain diversity across:

| Dimension    | Metric                             | Minimum Threshold                |
| ------------ | ---------------------------------- | -------------------------------- |
| Transport    | Number of distinct platform types  | ≥ 2 for Regional, ≥ 3 for Global |
| Geographic   | Number of distinct regions         | ≥ 2 for Global                   |
| Trust-source | Number of distinct trust attestors | ≥ 2 for Regional                 |

Non-compliant gateways are deprioritized (not rejected) in discovery ordering. Diversity score: `diversity_score = transport_diversity * 3 + geographic_diversity * 2 + trust_diversity * 1`.

**11.3 Rejection Behavior**

| Condition                                 | Action                                  |
| ----------------------------------------- | --------------------------------------- |
| Stake below minimum for scope             | Advertisement silently dropped          |
| Zero diversity for Global scope           | Advertisement deprioritized (score = 0) |
| Known Sybil cluster (correlated behavior) | All cluster members deprioritized       |

**11.4 Integration with RFC-0860**

GDP's `trust_root` Merkle commitment references RFC-0860 Section 4 `RelayScore`. Gateways with higher PoRelay trust scores receive higher discovery priority.

### 12. Gateway Heartbeat and Failure Detection

**H-GDP-1 fix:** The canonical `GatewayHeartbeat` struct is defined in RFC-0860 Section 3.2. GDP references RFC-0860's definition and specifies only the processing rules here.

**GDP Heartbeat Processing Rules:**

- Heartbeats are accepted by membership: a `GatewayHeartbeat` is accepted at most once per `(gateway_id, epoch, sequence)`, the verifier keeps the accepted set and rejects a duplicate as `ReplayDetected`
- Verification checks membership only, so heartbeats may arrive or be verified out of order without rejecting an earlier epoch's heartbeat
- Gateway considered degraded after N missed heartbeats (default: 3, network-configured)
- Heartbeat interval: 30s (default)
- Failure detection: 90s (3 × 30s)
- On failure detection: gateway removed from active discovery, trust score decremented

**H-GDP-2 fix — GatewayCapacity Integration:**

RFC-0850's `GatewayCapacity` is conveyed as part of the capability Merkle tree under `capabilities_root`. Gateways include capacity information as entries in the capabilities Merkle tree. Discovering gateways can verify capacity claims against observed behavior.

**H-GDP-3 fix — GdpError Enum:**

```rust
#[derive(Clone, Debug)]
enum GdpError {
    // Advertisement errors
    InvalidAdvertisement { reason: &'static str },
    StaleSequence { got: u64, minimum: u64 },
    ReplayDetected { gateway_id: [u8; 32], sequence: u64 },
    InvalidSignature { gateway_id: [u8; 32] },

    // Capability errors
    CapabilityMismatch { required: u64, available: u64 },
    InsufficientStake { scope: u16, required: u64, available: u64 },

    // Cache errors
    CacheFull { max_entries: u32 },

    // Heartbeat errors
    HeartbeatTimeout { gateway_id: [u8; 32], missed: u32 },
    HeartbeatOutOfOrder { gateway_id: [u8; 32], got: u64, expected: u64 },

    // Discovery errors
    ScopeNotPermitted { scope: u16, stake: u64 },
    DiversityViolation { dimension: &'static str, required: u32, actual: u32 },
}
```

### 13. Discovery Gossip

**H-GDP-5 fix — DGP Integration:**

GDP advertisements are propagated as DGP `DiscoveryAdvertisement` objects (RFC-0852 Section 3). The integration is:

| GDP DiscoveryScope | DGP GossipDomainId.scope | Default TTL |
| ------------------ | ------------------------ | ----------- |
| Local              | LOCAL                    | 3 hops      |
| Regional           | REGIONAL                 | 10 hops     |
| Mission            | MISSION                  | 5 hops      |
| Global             | GLOBAL                   | 20 hops     |
| Private            | PRIVATE                  | 3 hops      |
| Consensus          | CONSENSUS                | 10 hops     |

GDP advertisements wrap into DGP `GossipObject` with `object_type = DiscoveryAdvertisement` and `domain_id` derived from `DiscoveryScope`.

**M-GDP-8 fix — Advertisement Expiration:**

Advertisements expire after `logical_timestamp + EXPIRY_EPOCHS` (default: 100 epochs). Expired advertisements are removed from cache during purge. This supplements sequence monotonicity with temporal bounds.

**M-GDP-6 fix — Consensus Discovery:**

Consensus gateways use `DiscoveryScope::Consensus` (0x0006) for validator discovery. This maps to DGP's CONSENSUS gossip domain. Consensus discovery has higher stake requirements (1,000 OCTO + 200 OCTO-B) and requires validator-grade trust.

**M-GDP-3 fix — Lifecycle States:**

```rust
#[repr(u16)]
enum DiscoveryLifecycle {
    Bootstrap = 0x0001,     // < 5 known gateways, flood mode
    Expansion = 0x0002,     // Growing peer graph, incremental gossip
    Stabilization = 0x0003, // Steady state, trust-weighted neighbors
    Degraded = 0x0004,      // Partition detected, anti-entropy mode
    Recovering = 0x0005,    // Healing after partition
}
```

Transition conditions:

- Bootstrap → Expansion: ≥ 5 known gateways
- Expansion → Stabilization: < 10% new gateways per epoch
- Any → Degraded: > 33% of known gateways unreachable
- Degraded → Recovering: anti-entropy reconciliation succeeds
- Recovering → Stabilization: < 5% divergence in Merkle summaries

**Gossip Modes:**

| Mode          | Use              | When                                               |
| ------------- | ---------------- | -------------------------------------------------- |
| Flood         | Bootstrap        | Node startup, < 5 known gateways                   |
| Incremental   | Normal operation | Steady state, propagate new/updated advertisements |
| Anti-entropy  | State healing    | Every 60s (default), Merkle summary exchange       |
| Directed sync | Mission overlays | On mission join, sync mission-scoped gateways      |

**M-GDP-2 fix — Cache Eviction Formula:**

```text
eviction_score = trust_score * 10 + utility_score * 5 + recency_score * 2
```

Where:

- `trust_score` = RFC-0860 `RelayScore.composite` normalized to 0-1000 basis points: `trust_score = min(composite * 1000 / 9500000, 1000)` (integer floor division; `composite = raw_score * stake_multiplier / 1000`, `raw_score` at most 950000, `stake_multiplier` at most 10000, so `composite` is at most 9500000)
- `utility_score` = number of routes using this gateway in last 100 epochs (0-1000)
- `recency_score` = 1000 - min(1000, current_epoch - last_seen)

Lower eviction_score → evicted first. Ties broken by lexicographic `gateway_id`.

**M-GDP-1 fix — OverlayEndpoint:**

`OverlayEndpoint` is defined in RFC-0851 Section 6 (not RFC-0850). It represents a platform-specific transport endpoint for gateway communication. |

### 14. Discovery-DC Integration

> **Added by RFC-0851p-b / RFC-0863p-a update (v1.1.0).** This section specifies how the discovery plane interacts with the Domain Governance plane — specifically, how `GatewayCache` entries are affected by DC lifecycle transitions and group decommission events.

#### Cache Invalidation on Group Decommission

When a DomainCoordinator issues `DOT/1/UNBIND_ALL` (RFC-0850p-f) and the `GroupState` transitions to `UnboundAllDone`, all `GatewayCache` entries that were discovered through that domain MUST be evicted. The eviction is scoped to the `OverlayEndpoint`s whose `transport_type` matches the decommissioned domain's `PlatformType` and whose `endpoint_hash` was derived from that domain's `BroadcastDomainId`.

```text
function on_domain_decommissioned(domain: BroadcastDomainId, cache: GatewayCache):
    for (gateway_id, entry) in cache.entries():
        entry.endpoints.retain(|ep| ep.endpoint_hash != domain_hash(domain))
        if entry.endpoints.is_empty():
            cache.remove(gateway_id)
```

This ensures that a decommissioned social group does not leave stale peers in the discovery cache.

#### DC Lifecycle → Cache Trust Level

The DC lifecycle state (RFC-0855p-b `CoordinatorLifecycle`) affects the trust level of cache entries discovered through the DC's domain:

| DC Lifecycle State                   | Cache Entry Trust Level | Action                                              |
| ------------------------------------ | ----------------------- | --------------------------------------------------- |
| `Active`                             | `Trusted`               | Normal; entry participates in routing               |
| `Elected` / `Designated`             | `Provisional`           | Entry participates but not preferred                |
| `Suspect`                            | `Degraded`              | Entry used only as last resort                      |
| `Handover`                           | `Blocked`               | Entry not used for routing until handover completes |
| `Demoting` / `Resigned` / `Inactive` | `Untrusted`             | Entry evicted from cache                            |

The trust level is stored in `GatewayCacheEntry.trust_level: DcTrustLevel` (new field, additive; `DcTrustLevel` is defined in RFC-0851p-b §Data Structures). Existing cache entries without a trust level default to `DcTrustLevel::Trusted`.

#### Scope Mapping for Domain-Discovered Peers

Peers discovered through a DC-managed domain use `DiscoveryScope::Mission` (not `Global` or `Regional`), because the domain is bound to a specific `mission_id` via the BIND ceremony (RFC-0850p-c). This ensures that domain-discovered peers are only visible within their mission's discovery scope.

```text
scope = DiscoveryScope::Mission
scope_filter = ScopeFilter::mission(binding.mission_id)
```

#### Gossip Mode for Domain Discovery

Per §13, the gossip mode for domain-discovered peers follows the lifecycle state:

| Lifecycle               | Gossip Mode  | TTL         |
| ----------------------- | ------------ | ----------- |
| Bootstrap (domain join) | Flood        | 3 (Local)   |
| Expansion               | Incremental  | 5 (Mission) |
| Stabilization           | Incremental  | 5 (Mission) |
| Degraded (DC Suspect)   | Anti-Entropy | 5 (Mission) |

Domain discovery uses `GossipScope::MISSION` (not `LOCAL` or `GLOBAL`) because the domain is mission-scoped.

#### Bootstrap → Post-Bootstrap Gossip Transition

During DotDomain bootstrap, the initial `GADV_REQUEST` uses `GossipScope::LOCAL` (TTL=3) because the node does not yet know the mission scope. After the `GroupRegistry` lookup confirms the `mission_id`, subsequent gossip switches to `GossipScope::MISSION` (TTL=5). The transition happens at the point where `binding.mission_id` is confirmed (§14 Scope Mapping).

```text
// Bootstrap start: LOCAL scope
scope = DiscoveryScope::Local  // TTL=3

// After GroupRegistry confirms mission_id: MISSION scope
scope = DiscoveryScope::Mission  // TTL=5
scope_filter = ScopeFilter::mission(binding.mission_id)
```

## Performance Targets

| Metric                   | Target            |
| ------------------------ | ----------------- |
| Bootstrap discovery      | <5s               |
| Advertisement processing | <1ms              |
| Cache lookup             | <1µs              |
| Route propagation        | <2s               |
| Heartbeat interval       | 30s               |
| Failure detection        | <90s              |
| Cache capacity           | 10K gateways/node |

## Security Considerations

| Threat       | Impact | Mitigation                 |
| ------------ | ------ | -------------------------- |
| Sybil        | High   | Stake + PoR diversity      |
| Eclipse      | High   | Diversity constraints      |
| Replay       | High   | Sequence monotonicity      |
| Poisoning    | High   | Signed advertisements      |
| Enumeration  | Medium | Scoped discovery           |
| Partitioning | Medium | Multi-transport federation |

## Adversarial Review

| Threat                              | Impact | Mitigation                    |
| ----------------------------------- | ------ | ----------------------------- |
| 1000 Sybil gateways                 | High   | Stake + diversity constraints |
| Advertisement replay                | High   | Sequence monotonicity         |
| Eclipse via selective advertisement | High   | Multi-transport diversity     |
| Route poisoning                     | High   | Signed route vectors          |
| Cache exhaustion                    | Medium | Deterministic eviction        |

## Implementation Phases

### Phase 1: Core Discovery (Months 1-3)

- GatewayAdvertisement with DCS serialization
- GatewayIdentity derivation
- CapabilityAdvertisement with Merkle commitment
- GatewayCache with deterministic eviction
- Bootstrap via seed list

### Phase 2: Route Propagation (Months 3-5)

- RouteVector with deterministic scoring
- Incremental gossip propagation
- Anti-entropy reconciliation
- Integration with DOT route computation

### Phase 3: Health and Trust (Months 5-8)

- GatewayHeartbeat generation/verification
- Failure detection
- RFC-0860 trust scoring integration
- Diversity constraint enforcement

### Phase 4: Advanced Discovery (Months 8-12)

- Local broadcast (mDNS)
- Mission-scoped discovery
- Private/invite-only discovery
- Stake-gated global propagation

## Economic Analysis

### Token Integration

| Activity               | Token      | Rationale                               |
| ---------------------- | ---------- | --------------------------------------- |
| Relay availability     | OCTO-B     | Bandwidth for advertisement propagation |
| Discovery coordination | OCTO-O     | Orchestration of discovery protocols    |
| Stable uptime          | OCTO-N     | Node operation and availability         |
| Trusted routing        | PoR boosts | Reputation-weighted discovery priority  |

### Gateway Economics

Gateways earn discovery rewards for:

- Maintaining uptime (heartbeat consistency)
- Propagating advertisements reliably
- Providing accurate route metadata
- Supporting diverse transport carriers

### Stake Requirements

**MEDIUM-1 fix — Stake values reconciled with Section 11.1:**

The authoritative stake requirements are defined in Section 11.1 (Anti-Sybil Mechanisms). This section references them for economic analysis. The dual-stake model requires both OCTO global stake and OCTO-B role stake:

| Scope     | OCTO Global Stake | OCTO-B Role Stake  | Source                     |
| --------- | ----------------- | ------------------ | -------------------------- |
| Local     | 0                 | 0                  | §11.1                      |
| Regional  | 500 OCTO          | 50 OCTO-B          | §11.1                      |
| Mission   | Mission-defined   | Mission-defined    | MON governance             |
| Global    | 1,000 OCTO        | 100 OCTO-B         | §11.1 (whitepaper S11.2.4) |
| Private   | Invite-only       | Inviter-determined | §11.1                      |
| Consensus | 1,000 OCTO        | 200 OCTO-B         | §11.1                      |

**Note:** All arithmetic is integer-only per RFC-0008 Class A requirements. Floating-point is forbidden for consensus-critical operations. The 1,000 OCTO global minimum comes from `docs/01-foundation/whitepaper/v1.0-whitepaper.md` §11.2.4.

**M-GDP-4 fix — Economic Integration:**

GDP economic integration follows RFC-0850 Section 13 and RFC-0860 Section 8. Gateway discovery economics are governed by:

- **Advertisement relay:** OCTO-B per advertisement relayed (per RFC-0850 bandwidth model)
- **Discovery coordination:** OCTO-O for orchestration of discovery protocols
- **Gateway uptime:** OCTO-N for stable heartbeat maintenance
- **Trust integration:** RFC-0860 PoRelay trust scores influence discovery priority
- **Fee splitting:** Discovery relay earns 10% of the DOT bandwidth fee for advertisements

**M-GDP-10 fix — GatewayCapability vs GatewayRoleFlags:**

GDP's `GatewayCapability` extends RFC-0850's `GatewayRoleFlags` bitmask. The base 6 capabilities (Edge=0x0001 through Translation=0x0020) are inherited from RFC-0850. GDP adds 6 extensions:

| Capability         | Bit Position | Description                   |
| ------------------ | ------------ | ----------------------------- |
| Storage            | 0x0040       | Decentralized storage gateway |
| OnionRelay         | 0x0080       | Onion routing relay node      |
| AIExecution        | 0x0100       | AI inference gateway          |
| VectorIndex        | 0x0200       | Vector search endpoint        |
| ZkVerification     | 0x0400       | ZK proof verification         |
| MissionCoordinator | 0x0800       | Mission lifecycle management  |

**Note:** Bitmask positions (u64) and MissionDiscoveryScope discriminants (u16) are independent namespaces. GDP extensions use 0x0040+ to avoid overlap with MissionDiscoveryScope range (0x0100-0x0105) where ZkVerification (0x0400) and MissionCoordinator (0x0800) are clearly separated.

**M-GDP-8 fix — Advertisement Expiration:**

Advertisements expire after `logical_timestamp + EXPIRY_EPOCHS` (default: 100 epochs, network-configurable). Expired advertisements are removed from cache during purge cycles. This supplements sequence monotonicity with temporal bounds and prevents stale gateway entries from accumulating.

**M-GDP-3 fix — Lifecycle States:**

```rust
#[repr(u16)]
enum DiscoveryLifecycle {
    Bootstrap = 0x0001,     // < 5 known gateways, flood mode
    Expansion = 0x0002,     // Growing peer graph, incremental gossip
    Stabilization = 0x0003, // Steady state, trust-weighted neighbors
    Degraded = 0x0004,      // Partition detected, anti-entropy mode
    Recovering = 0x0005,    // Healing after partition
}
```

Transition conditions:

- Bootstrap → Expansion: ≥ 5 known gateways
- Expansion → Stabilization: < 10% new gateways per epoch
- Any → Degraded: > 33% of known gateways unreachable
- Degraded → Recovering: anti-entropy reconciliation succeeds
- Recovering → Stabilization: < 5% divergence in Merkle summaries

**M-GDP-6 fix — Consensus Discovery:**

Consensus gateways use `DiscoveryScope::Consensus` (0x0006) for validator discovery. This maps to DGP's CONSENSUS gossip domain. Consensus discovery has higher stake requirements (1,000 OCTO + 200 OCTO-B) and requires validator-grade trust scores.

**M-GDP-2 fix — Cache Eviction Formula:**

```text
eviction_score = trust_score * 10 + utility_score * 5 + recency_score * 2
```

Where:

- `trust_score` = RFC-0860 `RelayScore.composite` normalized to 0-1000 basis points: `trust_score = min(composite * 1000 / 9500000, 1000)` (integer floor division; `composite = raw_score * stake_multiplier / 1000`, `raw_score` at most 950000, `stake_multiplier` at most 10000, so `composite` is at most 9500000)
- `utility_score` = number of routes using this gateway in last 100 epochs (0-1000)
- `recency_score` = 1000 - min(1000, current_epoch - last_seen)

Lower eviction_score → evicted first. Ties broken by lexicographic `gateway_id`. This formula is deterministic (all integer arithmetic per RFC-0008 Class A) and produces consistent results across all nodes.

## Compatibility

### RFC-0843 Integration

GDP extends RFC-0843's peer discovery with overlay-specific features:

- RFC-0843 uses Kademlia DHT for native P2P discovery
- GDP adds platform-agnostic gateway discovery across heterogeneous transports
- Gateway advertisements can propagate via DOT carriers (RFC-0850)
- GDP discovery state can be synchronized via DGP (RFC-0852)

### Forward Compatibility

- Gateway class enum is extensible (values 0x0007-0x003F reserved for future roles, 0x0040-0xFFFF available)
- Capability flags are extensible (bitmask allows 64 capability types)
- Discovery scopes are extensible (values 0x0007-0x00FE for future scopes, 0x00FF-0xFFFF reserved)
- MissionDiscoveryScope (RFC-0855) uses 0x0100-0x0104 range to avoid collision

## Test Vectors

### Heartbeat Processing

```text
Heartbeat A: gateway_id=[0x01;32], sequence=1 → ACCEPTED (first heartbeat)
Heartbeat B: gateway_id=[0x01;32], sequence=1 → REJECTED (duplicate sequence)
Heartbeat C: gateway_id=[0x01;32], sequence=3 → REJECTED (out of order, expected 2)
Heartbeat D: gateway_id=[0x01;32], sequence=2 → ACCEPTED (next in sequence)
```

### Merkle Root Computation

```text
Empty set: root = [0x00; 32]

Single item: root = BLAKE3-256(canonical_bytes(item))

Two items: root = BLAKE3-256(leaf_0 || leaf_1)

Three items: root = BLAKE3-256(
    BLAKE3-256(leaf_0 || leaf_1),
    BLAKE3-256(leaf_2 || leaf_2)  // duplicate last leaf
)
```

### Stake Verification

```text
Gateway with 500 OCTO + 50 OCTO-B:
  - Regional scope: ACCEPTED (≥ 500 + 50)
  - Global scope: REJECTED (< 1000 + 100)

Gateway with 1000 OCTO + 100 OCTO-B:
  - Regional scope: ACCEPTED
  - Global scope: ACCEPTED
```

### Gateway Advertisement v2 Vector

Signed preimage = DCS struct fields 1–12 (`signature` field 13 excluded) with field 12 encoded as in §4 (RFC-0854p-b §Test Vectors). Values: `version = 0x0002`, `gateway_id = [0x01; 32]`, `network_id = 1`, `sequence = 2`, `logical_timestamp = 1000`, `gateway_class = 0x0001`, `capabilities_root = [0x0A; 32]`, `transport_root = [0x0B; 32]`, `route_root = [0x0C; 32]`, `trust_root = [0x0D; 32]`, `vk_roots_root = [0x0E; 32]`. `overlay_endpoints` is supplied as `(0x0002, [0x22; 32], priority 1, bandwidth_class 5, flags 4)` then `(0x0001, [0x11; 32], priority 2, bandwidth_class 3, flags 1)`, and encoded in the canonical order `(0x0001, [0x11; 32], …)` then `(0x0002, [0x22; 32], …)`.

| Item                      | Value                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Preimage length           | 400 bytes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Preimage (hex)            | `00000001000200000002010101010101010101010101010101010101010101010101010101010101010100000003000000010000000400000000000000020000000500000000000003e8000000060001000000070a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a000000080b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b000000090c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0000000a0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0000000b0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0000000c00000002000000010001000000021111111111111111111111111111111111111111111111111111111111111111000000030002000000040003000000050000000000000001000000010002000000022222222222222222222222222222222222222222222222222222222222222222000000030001000000040005000000050000000000000004` |
| Preimage BLAKE3           | `55e1cd86296f8ecc9b2bfd060a2d18d94193773a75686ef685ec4d9cf818899b`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Signer seed               | `[0x33; 32]`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Signer Ed25519 public key | `17cb79fb2b4120f2b1ec65e4198d6e08b28e813feb01e4a400839b85e18080ce`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Signature (64 bytes, hex) | `a25709a2ba5b2cb3755b4d3e1a3fb4e2d2d278b30fdb6bfc67c91d1542b6190c0b4dd95ff7f2b2f7c2ba628b9c94fb360edacb3ed00bff9e4898ce345e17120c`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

The signature verifies under the stated Ed25519 public key over the 400-byte preimage. The two endpoints differ in `transport_type`, so the vector pins the primary ordering; the five-field tie-break is stated in §4 and exercised by the refusal vectors, not by this vector.

### Deterministic Discovery Ordering

```text
Gateway A: network_id=1, gateway_id=[0x01;32], sequence=1, hash=BLAKE3-256("A")
Gateway B: network_id=1, gateway_id=[0x01;32], sequence=1, hash=BLAKE3-256("B")
Gateway C: network_id=1, gateway_id=[0x01;32], sequence=2, hash=BLAKE3-256("C")

Canonical order: A < B < C
Reason: A and B have same (network_id, gateway_id, sequence), A.hash < B.hash
        C has higher sequence than both
```

### Cache Eviction Order

Using the composite eviction formula from Section 13 (M-GDP-2):
`eviction_score = trust_score * 10 + utility_score * 5 + recency_score * 2`
where `recency_score = 1000 - min(1000, current_epoch - last_seen)`

```text
Cache entries (current_epoch = 2000):
  X: trust=100, last_seen=1000, utility=50
     recency = 1000 - min(1000, 2000-1000) = 0
     score = 100*10 + 50*5 + 0*2 = 1250

  Y: trust=50,  last_seen=2000, utility=80
     recency = 1000 - min(1000, 2000-2000) = 1000
     score = 50*10 + 80*5 + 1000*2 = 2900

  Z: trust=100, last_seen=1500, utility=30
     recency = 1000 - min(1000, 2000-1500) = 500
     score = 100*10 + 30*5 + 500*2 = 2150

Eviction order: X → Z → Y
Reason: X has lowest eviction_score (1250) due to zero recency (last_seen=1000,
oldest entry). Z is next (2150) with moderate recency and low utility.
Y is last (2900) — lowest trust but most recent and highest utility.
```

## Alternatives Considered

| Approach                     | Pros               | Cons                                 | Decision               |
| ---------------------------- | ------------------ | ------------------------------------ | ---------------------- |
| Kademlia DHT only (RFC-0843) | Proven, efficient  | No platform-agnostic discovery       | Supplemented by GDP    |
| Centralized registry         | Simple             | Single point of failure, censorship  | Rejected               |
| Blockchain-based discovery   | Decentralized      | High latency, expensive              | Too slow for real-time |
| mDNS-only                    | Zero configuration | Local only, no federation            | Insufficient reach     |
| DNS-based discovery          | Familiar model     | Centralized, requires infrastructure | Rejected               |

**Decision:** GDP provides sovereign, deterministic discovery that extends RFC-0843's DHT with overlay-specific capabilities.

## Rationale

### Why separate from RFC-0843?

RFC-0843's Kademlia DHT is optimized for native P2P. GDP adds:

1. Platform-agnostic gateway discovery (not just libp2p peers)
2. Deterministic advertisement ordering for consensus safety
3. Capability and transport advertisement for heterogeneous routing
4. Mission-scoped discovery for temporary overlays
5. Stake-gated global propagation for Sybil resistance

### Why Merkle-committed capabilities?

Without Merkle commitments:

1. Gateways could advertise capabilities and silently revoke them
2. Capability verification requires trusting the gateway
3. No audit trail for capability changes

Merkle roots enable lightweight verification without trusting the gateway.

### Why deterministic cache eviction?

Non-deterministic eviction (LRU with wall-clock timestamps) would cause:

1. Different nodes evict different entries
2. Discovery state diverges across the network
3. Consensus on gateway topology becomes impossible

Deterministic eviction by (trust, utility, age) ensures convergence.

## Key Files to Modify

| File                                           | Change                  |
| ---------------------------------------------- | ----------------------- |
| `crates/octo-network/src/gdp/mod.rs`           | GDP module root         |
| `crates/octo-network/src/gdp/advertisement.rs` | GatewayAdvertisement    |
| `crates/octo-network/src/gdp/identity.rs`      | GatewayIdentity         |
| `crates/octo-network/src/gdp/capabilities.rs`  | CapabilityAdvertisement |
| `crates/octo-network/src/gdp/transport.rs`     | TransportAdvertisement  |
| `crates/octo-network/src/gdp/route.rs`         | RouteVector             |
| `crates/octo-network/src/gdp/cache.rs`         | GatewayCache            |
| `crates/octo-network/src/gdp/heartbeat.rs`     | GatewayHeartbeat        |
| `crates/octo-network/src/gdp/gossip.rs`        | Discovery gossip        |
| `crates/octo-network/src/gdp/bootstrap.rs`     | Bootstrap discovery     |

## Future Work

- F1: Hierarchical discovery (regional → global)
- F2: Stealth discovery (encrypted advertisements)
- F3: Partial topology disclosure
- F4: Merkleized topology snapshots for forensic auditing

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.1.0   | 2026-06-25 | Added §14 "Discovery-DC Integration" (cache invalidation on decommission, DC lifecycle → trust level, scope mapping, gossip mode for domain discovery). Referenced by RFC-0851p-b and RFC-0863p-a.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.1.1   | 2026-11-25 | **Amendment — the three `§Related Use Cases` links now resolve.** They said `../../docs/use-cases/…`, which from `rfcs/accepted/networking/` resolves to `rfcs/docs/use-cases/…` — a directory that does not exist. All three target files exist, at `docs/use-cases/`. The same repair was made in RFC-0850, RFC-0853, RFC-0855 and RFC-0856 by the ORR review's round 74, and this document was left standing because it was not amended then. **No protocol rule, message, field or wire format changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.1.2   | 2026-11-26 | **Ratification — the amendment RFC-0858's adversarial review loop made to this RFC is ratified.** The ratified revision is **v1.1.1** (the three §Related Use Cases links now resolve: they said `../../docs/use-cases/…`, which from `rfcs/accepted/networking/` resolves to a directory that does not exist). **Ratified by @mmacedoeu on 2026-11-26**, on the same day RFC-0858 was Accepted. **Nothing changes in this revision**: no rule, field, size or wire format — v1.1.1 corrected three link paths, and this revision records the ratification of that correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.1.3   | 2026-12-19 | **Amendment — stale RFC-0860 references and the trust-score scale are corrected.** §11.4 and §12 cited RFC-0860 §2.2 for `RelayScore` and `GatewayHeartbeat`, but RFC-0860 §4 defines `RelayScore` and §3.2 defines `GatewayHeartbeat`; §11 cited §6 for anti-sybil where RFC-0860 §7 defines it. The cache-eviction `trust_score` is now defined as RFC-0860's `RelayScore.composite` normalized to the 0-1000 basis the formula consumes (`min(composite * 1000 / 9500000, 1000)`; `composite = raw_score * stake_multiplier / 1000`, `raw_score` at most 950000, `stake_multiplier` at most 10000) instead of the stale 0-1000 composite claim; the §12 heartbeat processing rule now states RFC-0860 §3.2 accepted-set membership replay instead of rejecting out-of-order heartbeats, and M-GDP-4 cites RFC-0860 Section 8 for economic integration. **No field, size or wire format changed** — the §12 heartbeat processing rule is aligned to RFC-0860 §3.2 accepted-set membership (a rule correction), and the remaining changes are reference and scale corrections                                                                                                                                                                                                  |
| 1.1.4   | 2026-12-19 | **Amendment — the `OverlayEndpoint.bandwidth_class` range rule is stated once and RFC-0858 §5.2.1 cites it.** §6 now states that `bandwidth_class` is a value in the range 0 to 255 inclusive carried in a `u16` field, that a gateway MUST NOT advertise a value above 255, and that a reader MUST reject — not truncate — an advertisement whose value exceeds 255, including when RFC-0858's `TransportVector` narrows the same quantity to `u8`. **No field, size or wire format changed** — this constrains the range of an existing field and settles the `u16`/`u8` width question RFC-0858 §5.2.1 raised                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.2.0   | 2026-12-26 | **Amendment — RFC-0854p-b acceptance edit (§11 of RFC-0854p-b).** §4: `GatewayAdvertisement` gains `vk_roots_root: [u8; 32]` as field 11 after `trust_root` (shifting `overlay_endpoints` to field 12 and `signature` to field 13), `version` becomes `2` (version-1 advertisements are not accepted), and the signature preimage is the canonical DCS encoding of fields 1–12 (field id + value, including `overlay_endpoints`) replacing the shipped values-only fields 1–10 preimage; field 12's `DVEC<OverlayEndpoint>` encoding is stated; endpoint ordering becomes RFC-0854p-b §4's five-field `(transport_type, endpoint_hash, priority, bandwidth_class, flags)` order with decoder refusal of non-ascending lists; `vk_roots_root` is excluded from the RFC-0851 Merkle-root algorithm and follows RFC-0854p-b §4's domain-separated non-duplicating tree. §10: the `GatewayCacheEntry.endpoints` doc comment and the Determinism Requirement use the five-field order, which governs `transport_root` and cache sorting. §Test Vectors: the version-1 serialization vector is replaced by the version-2 GADV vector (400-byte preimage, BLAKE3 hash, signer seed and signature, two `overlay_endpoints`). §5 unchanged — `vk_roots_root` allocates no capability bit |

## Related RFCs

- RFC-0850 (Networking): DOT — gateway identity, broadcast domains
- RFC-0843 (Networking): OCTO-Network Protocol — base peer discovery
- RFC-0852 (Networking): DGP — gossip propagation
- RFC-0855 (Networking): MON — mission overlay networks consuming GDP discovery
- RFC-0855p-b (Networking): Mission Coordinator Lifecycle — DC lifecycle → cache trust level (§14)
- RFC-0855p-c (Networking): DomainCoordinator Role — DC authority for domain discovery
- RFC-0850p-c (Networking): Transport Group Binding — BIND/UNBIND → cache invalidation (§14)
- RFC-0850p-f (Networking): Group Decommission — UNBIND_ALL → cache eviction (§14)
- RFC-0851p-a (Networking): Network Bootstrap Protocol — BootstrapMethod enum
- RFC-0851p-b (Networking): DotDomain Bootstrap Mode — DotDomain discovery via social adapters
- RFC-0863p-a (Networking): Domain-Governed Transport — consumes §14 trust levels
- RFC-0856 (Networking): DRS — route selection
- RFC-0860 (Networking): PoRelay — trust scoring

## Related Use Cases

- [Decentralized Mission Execution](../../../docs/use-cases/decentralized-mission-execution.md)
- [Hybrid AI-Blockchain Runtime](../../../docs/use-cases/hybrid-ai-blockchain-runtime.md)
- [Node Operations](../../../docs/use-cases/node-operations.md)
