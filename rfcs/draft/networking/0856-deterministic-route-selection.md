---
title: "RFC-0856: Deterministic Route Selection (DRS)"
status: Draft
version: 2.2.0
created: 2026-05-25
updated: 2026-12-23
authors:
  - CipherOcto Core Team
related:
  - RFC-0001 (Process): Mission Lifecycle
  - RFC-0008 (Process): Deterministic AI Execution Boundary
  - RFC-0009 (Process): Identity Evolution
  - RFC-0102 (Numeric): Wallet Cryptography
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0843 (Networking): OCTO-Network Protocol
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0852 (Networking): Deterministic Gossip Protocol
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0855 (Networking): Mission Overlay Networks
  - RFC-0858 (Networking): Onion Relay Routing
  - RFC-0860 (Networking): Proof-of-Relay
---

# RFC-0856: Deterministic Route Selection (DRS)

## Status

Draft

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

Deterministic Route Selection (DRS) defines how CipherOcto nodes compute, evaluate, admit, order, select, cache, revoke, and reconcile overlay routes across heterogeneous transport fabrics.

DRS provides:

- a canonical route object whose identifier binds every consensus-relevant field;
- deterministic route scoring and a best-first total ordering;
- trusted route acceptance backed by an RFC-0860 composite committed in an epoch trust state;
- domain-bound route identity and revocation;
- a deterministic cache with a total eviction order;
- explicit multi-path packet mapping and mission policies;
- a clean separation from RFC-0858's onion diversity objective.

The core invariant: **Route computation MUST be deterministic at the consensus boundary even when physical network conditions are nondeterministic.**

DRS builds on RFC-0850 (DOT) overlay transport, RFC-0851 (GDP) gateway discovery, RFC-0852 (DGP) gossip propagation, RFC-0853 (OCrypt) cryptographic primitives, RFC-0855 (MON) mission overlays, and RFC-0860 (PoRelay) relay scoring.

## Dependencies

**Requires:**

- RFC-0850 (Networking): Deterministic Overlay Transport — envelope format, logical clock, gateway model
- RFC-0851 (Networking): Gateway Discovery Protocol — gateway advertisements and discovery scopes
- RFC-0852 (Networking): Deterministic Gossip Protocol — `GossipObjectType::RouteUpdate` propagation
- RFC-0853 (Networking): Overlay Cryptography — hash and signature substrate
- RFC-0855 (Networking): Mission Overlay Networks — mission-scoped routing
- RFC-0860 (Networking): Proof-of-Relay — `RelayScore.composite` trust input and stake eligibility
- RFC-0126 (Numeric): Deterministic Serialization — big-endian declared-order encoding
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution classes
- RFC-0009 (Process): Identity Evolution — identity keys and signature algorithm dispatch

**Optional:**

- RFC-0854 (Networking): Deterministic Proof Substrate — future route attestation
- RFC-0858 (Networking): Onion Relay Routing — onion route construction consumer
- RFC-0843 (Networking): OCTO-Network Protocol — native P2P routing primitives
- RFC-0102 (Numeric): Wallet Cryptography — key format
- RFC-0001 (Process): Mission Lifecycle — mission lifecycle reference for mission policies

## Design Goals

| Goal                              | Target                      | Metric                                                                                                        |
| --------------------------------- | --------------------------- | ------------------------------------------------------------------------------------------------------------- |
| G1: Deterministic Convergence     | 100% consistency            | Identical admission, scoring, ordering and selection under identical shared inputs across all implementations |
| G2: Multi-Transport Routing       | 8+ carrier types            | Telegram, Discord, Matrix, Nostr, QUIC, Bluetooth, LoRa, WebRTC                                               |
| G3: Adversarial Admission         | 100% refusal                | Every forged, stale, revoked, cross-domain, or self-declared-trust advertisement is refused                   |
| G4: Mission Isolation             | Zero cross-domain admission | Route identity and signature bind the `RouteDomain`; an advertisement for another domain is refused           |
| G5: Deterministic Adaptation      | 100% consistency            | Identical shared state yields identical route transitions; local failover is Class C                          |
| G6: Replay Safety                 | Zero stale admission        | Freshness window plus accepted-set refusal of duplicate route ids                                             |
| G7: Onion Candidate Compatibility | RFC-0858 consumable         | Ordered hop lists are consumable by RFC-0858 §8; DRS makes no concealment claim                               |
| G8: Economic Integration          | OCTO-B/N settlement         | `route_cost` is bound into the route identity; relay rewards follow RFC-0860                                  |
| G9: Proof Compatibility           | Committed trust state       | Unique labelled `TrustRoot` over the epoch's RFC-0860 composites                                              |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can deterministic route selection operate across heterogeneous, non-deterministic transport fabrics?**

Traditional networking assumes stable packet infrastructure. CipherOcto assumes hostile heterogeneous relay ecosystems where routes may traverse Telegram groups, Discord channels, Matrix federations, QUIC peers, LoRa relays, Bluetooth mesh, intermittent gateways, and censorship-resistant overlays.

Classical routing algorithms (OSPF, BGP, Dijkstra) are insufficient because:

1. They assume homogeneous network topology
2. They rely on latency-based metrics (non-deterministic)
3. They don't account for censorship resistance
4. They lack cryptographic attestation
5. They don't support mission-scoped routing

DRS separates physical transport nondeterminism from logical route determinism.

### WHY? — Why This Matters

Without DRS:

- Route decisions differ across nodes — consensus breaks
- No censorship resistance — blocking one carrier blocks all traffic
- No mission isolation — all traffic shares routing scope
- No trust-weighted selection — malicious relays treated equally
- No replay safety — stale routes can be re-injected

DRS is the routing intelligence that makes DOT (RFC-0850), GDP (RFC-0851), and PoRelay (RFC-0860) work together deterministically.

### Relationship to Existing RFCs

- **RFC-0850 (DOT):** DRS operates on DOT envelopes and gateway topology; epochs come from DOT's logical clock.
- **RFC-0851 (GDP):** DRS consumes gateway advertisements and maps `DiscoveryScope` into route domains.
- **RFC-0852 (DGP):** DRS route advertisements and revocations travel in `GossipObjectType::RouteUpdate`.
- **RFC-0853 (OCrypt):** DRS relies on BLAKE3 and signature primitives.
- **RFC-0855 (MON):** DRS provides mission-scoped route policies.
- **RFC-0858 (ORR):** RFC-0858 §8 consumes DRS candidates and applies its own diversity objective and domain-scoped constraints.
- **RFC-0860 (PoRelay):** DRS normalizes `RelayScore.composite`; it defines no parallel trust formula.
- **RFC-0843 (OCTO-Network):** DRS extends native P2P routing with overlay abstraction.

## Roles and Authorities

### Role/Authority Coverage Table

| Role                      | Identifier                                 | Authority Scope                                                | Lifecycle                              | Source/Ref       |
| ------------------------- | ------------------------------------------ | -------------------------------------------------------------- | -------------------------------------- | ---------------- |
| Source gateway            | `source_gateway: [u8; 32]`                 | read shared state; selects routes; issues revocations          | route selection is stateless per epoch | §4, §7, §14      |
| Advertising gateway       | `source_gateway` signer key                | write (sign) its own route advertisements and revocations only | identity state per RFC-0009            | §4.4, §14.2      |
| Verifier node             | `validate_structure`, `verify_route_trust` | none; read-only validation                                     | stateless                              | §4.5, §8.3, §9.2 |
| Trust-state provider      | `TrustRoot`, `TrustState`                  | write epoch trust entries derived from RFC-0860 composites     | per-epoch commitment                   | §9.2             |
| Weight-schedule authority | `ScoringWeights` schedule                  | write network scoring weights                                  | epoch-activated schedule               | §6.3             |
| Revocation issuer         | `gateway_id` signer key                    | write revocations for its own routes in one domain             | permanent per route                    | §14              |
| Mission policy author     | `MissionRoutePolicy`                       | write mission-scoped relay constraints                         | managed by RFC-0855 mission state      | §13              |
| AI advisor                | advisory output only                       | none                                                           | stateless                              | §18              |
| Local cache operator      | `RouteCache`                               | local read/write of cached entries                             | local entry lifecycle                  | §15              |

### Authorities

1. **Route advertisement signing** — the gateway whose identifier is `source_gateway` holds the only signing authority for that route. The verifying key is resolved from that gateway's RFC-0009 identity record.
2. **Revocation signing** — `gateway_id` holds signing authority for revocations bound to that gateway and one `RouteDomain`.
3. **Trust state** — the epoch's `TrustRoot` is a commitment to RFC-0860 `RelayScore.composite` entries; DRS consumes and verifies it and does not create trust entries itself.
4. **Weight schedule** — network-level protocol configuration; DRS validates and applies the epoch's active entry. Approval of a new entry is outside DRS.
5. **Mission policy** — published through RFC-0855 mission state; it filters candidates and never overrides network weights.
6. **AI output** — advisory only; it holds no write authority over any input of route selection.

### Out-of-scope roles

Gateway stake custody, slashing adjudication, and consensus participation are outside DRS; they belong to the network governance and RFC-0860 eligibility layers. DRS refuses invalid advertisements and does not execute slashes.

## Specification

### 1. System Architecture

```mermaid
flowchart TB
    subgraph DRS["DRS Route Engine"]
        SC[Scoring Engine]
        TS[Trust Verifier]
        RS[Route Selector]
        RC[Route Cache]
        AD[Admission Validator]
        RV[Revocation Registry]
    end

    subgraph Inputs["Input Sources"]
        GA[GDP Advertisements]
        GS[DGP RouteUpdate]
        MP[Mission Policies]
        TC[Committed Trust State]
        WS[Weight Schedule]
    end

    subgraph Outputs["Output"]
        RR[Selected Routes]
        RO[Route Overlay]
        RP2[Route Proofs]
    end

    GA --> AD
    GS --> AD
    TC --> TS
    AD --> TS
    AD --> RV
    AD --> SC
    WS --> SC
    MP --> RS
    SC --> RS
    TS --> RS
    RS --> RR
    RS --> RC
    RR --> RO
    RC --> RP2
```

### 2. Core Principle

> Route computation MUST be deterministic at the consensus boundary even when physical network conditions are nondeterministic.

The consensus-relevant input tuple is:

```text
(route advertisements, active ScoringWeights entry, TrustState at trust_epoch,
 current_epoch, MissionRoutePolicy, revocation state, admission replay state)
```

All consensus algorithms in this document are pure functions of that tuple. Cache
contents, `last_accessed_epoch`, `first_seen_epoch` and the `route_score` captured
at insertion are local operational state (Class C); they govern eviction only and
MUST NOT change route validity, canonical ordering or the selected best route.

### 3. Route Domains

#### 3.1 Route Domain Definition

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct RouteDomain {
    /// Network identifier
    pub network_id: u32,
    /// Mission identifier (zero for non-mission routes)
    pub mission_id: [u8; 32],
    /// Scope flags (exactly one bit of RouteScopeFlag)
    pub scope_flags: u64,
}

#[repr(u64)]
pub enum RouteScopeFlag {
    Global      = 0x0001,
    Regional    = 0x0002,
    Mission     = 0x0004,
    Private     = 0x0008,
    Local       = 0x0010,
    Consensus   = 0x0020,
}

/// Convert GDP DiscoveryScope to DRS RouteScopeFlag
/// (RFC-0851 §2, C-GDP-5 mapping).
pub fn route_scope_from_discovery(scope: DiscoveryScope) -> RouteScopeFlag {
    match scope {
        DiscoveryScope::Local => RouteScopeFlag::Local,
        DiscoveryScope::Regional => RouteScopeFlag::Regional,
        DiscoveryScope::Mission => RouteScopeFlag::Mission,
        DiscoveryScope::Global => RouteScopeFlag::Global,
        DiscoveryScope::Private => RouteScopeFlag::Private,
        DiscoveryScope::Consensus => RouteScopeFlag::Consensus,
    }
}
```

#### 3.2 Domain Encoding and Hash

A domain encodes to 44 bytes as `u32_be(network_id) || mission_id || u64_be(scope_flags)`.
Its hash is `BLAKE3-256("octo:drs:domain:v1" || domain_encoding)`.

#### 3.3 Domain Ordering

Domains are ordered by lexicographic comparison of their 44-byte encoding. Equivalently, by `(network_id, mission_id, scope_flags)` in big-endian field order.

#### 3.4 Domain Validation

`RouteDomain::validate()` enforces:

1. `scope_flags` contains only bits from `RouteScopeFlag` and has exactly one bit set.
2. The `Mission` bit is set if and only if `mission_id != [0u8; 32]`.

A domain failing validation is refused with `DrsError::InvalidRouteDomain { domain }`.

#### 3.5 Domain Isolation

The domain is part of `route_id` (§4.2) and of the signature preimage (§4.3). Admission checks that the advertisement's domain equals the receiving domain; a mismatch is refused. Revocation is bound to the same `(gateway_id, domain)` pair (§14). Cross-domain routing requires an explicit policy outside this document; DRS itself performs no automatic cross-domain bridging.

### 4. Canonical Route Object

#### 4.1 Route Advertisement

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct DeterministicRoute {
    /// Globally unique route identifier, derived by §4.2
    pub route_id: [u8; 32],
    /// Domain the route belongs to (§3)
    pub domain: RouteDomain,
    /// Source (advertising and signing) gateway identifier
    pub source_gateway: [u8; 32],
    /// Destination gateway identifier
    pub destination_gateway: [u8; 32],
    /// Number of hops in `hops` (1..=8; equal to `hops.len()`)
    pub hop_count: u16,
    /// Ordered hop list; hop 0 is the next hop, the last hop is the destination
    pub hops: Vec<RouteHop>,
    /// Merkle root of the ordered hop transcripts (§5.3)
    pub transport_vector_root: [u8; 32],
    /// Normalized RFC-0860 RelayScore composite of the advertising gateway (§9.1)
    pub trust_score: u64,
    /// Trust-state epoch the trust score is normalized from (§9.2)
    pub trust_epoch: u64,
    /// Bandwidth class (0..=65535)
    pub bandwidth_class: u16,
    /// Latency class (0..=65535)
    pub latency_class: u16,
    /// Censorship resistance class (0..=65535)
    pub censorship_resistance_class: u16,
    /// Total route cost (micro OCTO-B)
    pub route_cost: u64,
    /// Route epoch (from the DOT logical clock)
    pub route_epoch: u64,
    /// Route expiry epoch; 0 means no expiry field (§15.2)
    pub valid_until_epoch: u64,
    /// RFC-0009 AlgorithmId bytes (16 bytes) naming the signature algorithm
    pub signing_algorithm: [u8; 16],
    /// Signature over §4.3; DCS byte-vector encoding
    pub signature: Vec<u8>,
}
```

Field order is fixed as declared for both the route-id preimage and canonical DCS serialization. Multi-byte integers are big-endian; `Vec` and byte-vector lengths are `u32_be` prefixes (RFC-0126).

#### 4.2 Route ID Derivation

> **This `route_id` is NOT RFC-0858's `route_id`.** RFC-0858 §2.1 binds a different preimage (including `mission_id`, `layered_route_root` and `route_nonce`) and derives onion keys from it. The two share a name and nothing else.

```text
RouteHop encoding:
    u16_be(hop_index) || gateway_id ||
    TransportVector encoding (§5.2)

route_id = BLAKE3-256(
    "octo:drs:route-id:v1" ||
    u8(DRS_PROTOCOL_VERSION = 1) ||
    domain.encode() ||
    source_gateway ||
    destination_gateway ||
    u16_be(hop_count) ||
    u32_be(hops.len()) || RouteHop[0] || ... || RouteHop[n-1] ||
    transport_vector_root ||
    u64_be(trust_score) ||
    u64_be(trust_epoch) ||
    u16_be(bandwidth_class) ||
    u16_be(latency_class) ||
    u16_be(censorship_resistance_class) ||
    u64_be(route_cost) ||
    u64_be(route_epoch) ||
    u64_be(valid_until_epoch) ||
    signing_algorithm[16]
)
```

`route_id` excludes only `signature`; it binds every other field, including the domain, ordered hop list, trust score and epoch, scoring classes, cost, expiry and signing algorithm. A change to any bound field produces a different identifier.

All DCS encodings in this document use RFC-0126 big-endian declared-order fields with `u32` length prefixes. A Rust `#[repr(C)]` attribute in the snippets is a memory-layout annotation and does not define wire bytes.

#### 4.3 Canonical Signing Bytes

```text
signing_bytes =
    "octo:drs:route-sign:v1" ||
    route_id ||
    domain.encode() ||
    source_gateway ||
    destination_gateway ||
    u16_be(hop_count) ||
    u32_be(hops.len()) || RouteHop[0] || ... || RouteHop[n-1] ||
    transport_vector_root ||
    u64_be(trust_score) ||
    u64_be(trust_epoch) ||
    u16_be(bandwidth_class) ||
    u16_be(latency_class) ||
    u16_be(censorship_resistance_class) ||
    u64_be(route_cost) ||
    u64_be(route_epoch) ||
    u64_be(valid_until_epoch) ||
    signing_algorithm[16]
```

The derived `route_id` is included; `signature` is excluded, so signing is not circular. The verifier resolves the signature algorithm from the route's 16-byte `signing_algorithm` through the RFC-0009 algorithm registry and requires the resolved `AlgorithmId` to equal it; an unsupported or unbootstrapped algorithm is refused (`UnsupportedAlgorithm`, `AlgorithmUnavailable`). The signer key MUST be the RFC-0009 identity public key of `source_gateway`: admission derives `GatewayIdentity::derive_gateway_id(public_key, domain.network_id, signing_identity_creation_epoch)` and requires the result to equal `source_gateway`, else `GatewayIdMismatch { expected, derived }`.

#### 4.4 Structural Validation

`DeterministicRoute::validate_structure()` returns:

1. `InvalidRouteDomain` when §3.4 fails.
2. `InvalidRoute` when `hops.len()` is outside `1..=8`, `hop_count != hops.len()`, or any `hop_index` differs from its position.
3. `InvalidRoute` when a hop's `reliability_score` or `censorship_score` exceeds `1_000_000`.
4. `InvalidRoute` when the last hop's `gateway_id != destination_gateway`.
5. `InvalidRoute` when `trust_score > 1_000_000`.
6. `InvalidRoute` when `valid_until_epoch != 0` and `valid_until_epoch < route_epoch`.
7. `InvalidRoute` when `transport_vector_root` differs from the recomputed root (§5.3).
8. `InvalidRoute` when `route_id` differs from the recomputed identifier (§4.2).

Signature verification and trust-state verification are admission steps (§8.3).

### 5. Transport Vectors and Hops

#### 5.1 Ordered Hops

A route consists of an ordered list of `RouteHop` entries. Hop `0` is the next hop from the source; the final hop's gateway is the destination. A route may change carrier between hops. The hop list is the single ordered structure; there is no second ordering key.

#### 5.2 Transport Vector

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct TransportVector {
    /// Transport / platform type (RFC-0850 platform table)
    pub transport_type: u16,
    /// Transport class (0..=65535)
    pub transport_class: u16,
    /// Reliability score (0..=1_000_000)
    pub reliability_score: u32,
    /// Censorship-resistance score (0..=1_000_000)
    pub censorship_score: u32,
    /// Cost class (micro OCTO-B per byte)
    pub cost_class: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RouteHop {
    /// Zero-based position of this hop in the route
    pub hop_index: u16,
    /// Gateway serving this hop
    pub gateway_id: [u8; 32],
    /// Transport chosen for this hop
    pub transport: TransportVector,
}
```

`TransportVector` encodes as `u16_be(transport_type) || u16_be(transport_class) || u32_be(reliability_score) || u32_be(censorship_score) || u32_be(cost_class)`.

#### 5.3 Transport Vector Root

```text
leaf_i = BLAKE3-256("octo:drs:transport-leaf:v1" || RouteHop_i.encode())
node   = BLAKE3-256("octo:drs:transport-node:v1" || left || right)
```

The tree pairs adjacent leaves left-to-right; an odd node at any level is promoted unchanged to the next level. An empty hop list hashes the ASCII label `octo:drs:transport-empty:v1`. Because each leaf includes its `hop_index`, gateway and transport fields and the list is ordered by position, two implementations cannot disagree on the root. Admission recomputes the root from the carried hops and refuses a mismatch.

### 6. Deterministic Route Scoring

#### 6.1 Scoring Function

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct ScoringWeights {
    pub trust_weight: u64,
    pub bandwidth_weight: u64,
    pub latency_weight: u64,
    pub censorship_weight: u64,
    pub cost_weight: u64,
    /// First epoch at which this set is active
    pub activation_epoch: u64,
}

pub fn compute_route_score(
    route: &DeterministicRoute,
    weights: &ScoringWeights,
) -> Result<u64, DrsError> {
    weights.validate()?;
    let trust_component = route.trust_score.saturating_mul(weights.trust_weight);
    let bandwidth_component =
        (route.bandwidth_class as u64).saturating_mul(weights.bandwidth_weight);
    let latency_component =
        (route.latency_class as u64).saturating_mul(weights.latency_weight);
    let censorship_component = (route.censorship_resistance_class as u64)
        .saturating_mul(weights.censorship_weight);
    let cost_component = route.route_cost.saturating_mul(weights.cost_weight);

    Ok(trust_component
        .saturating_add(bandwidth_component)
        .saturating_add(latency_component)
        .saturating_add(censorship_component)
        .saturating_sub(cost_component))
}
```

All arithmetic is `u64` with saturating add/sub/mul; no floating point is permitted.

#### 6.2 Weight Validation

Each of the five weights MUST be in `0..=1_000_000` and the five weights MUST sum to exactly `1_000_000`. Failure returns `DrsError::InvalidWeights { field }`. A weight of zero is legal when the remaining weights sum to `1_000_000`.

#### 6.3 Weight Schedule

`active_weights(schedule, epoch)`:

1. Sort entries by `activation_epoch`.
2. Refuse duplicate activation epochs with `InvalidWeightSchedule`.
3. Refuse a schedule with no entry at `activation_epoch == 0` with `InvalidWeightSchedule`.
4. Validate every entry with §6.2.
5. Return the entry with the greatest `activation_epoch <= epoch`.

Weights are network-level consensus parameters. The approval process for adding a schedule entry is outside this document; the entry is authoritative only once it is part of the consensus weight schedule. Mission policies do not override weights (§13.4). AI output is not an input to this lookup (§18).

#### 6.4 Forbidden Consensus Inputs

Route scoring, route identity, admission and ordering MUST NOT depend on:

- local CPU load, memory pressure, thread timing or scheduler behavior;
- local latency measurements or transport timing;
- wall-clock time or NTP synchronization;
- random number generation;
- platform-native delivery metrics or interface statistics.

The route-level `bandwidth_class`, `latency_class`, `censorship_resistance_class` and `route_cost` are signed gateway claims, not committed measurements; admission validates their widths and bounds but does not independently measure them (§Implicit Assumptions Audit). Scoring uses the signed values.

Local latency, platform availability, geographic estimates and partition reachability MAY be used for local Class C behavior (UI, hints, local failover), but MUST NOT enter any consensus-relevant input tuple in §2.

### 7. Route Ordering

#### 7.1 Canonical Route Ordering

```rust
/// Canonical best-first order: score DESC, route_epoch DESC, route_id ASC.
pub fn compare_routes(
    a: &DeterministicRoute,
    b: &DeterministicRoute,
    score_a: u64,
    score_b: u64,
) -> std::cmp::Ordering {
    score_b
        .cmp(&score_a)
        .then_with(|| b.route_epoch.cmp(&a.route_epoch))
        .then_with(|| a.route_id.cmp(&b.route_id))
}
```

`Ordering::Less` means `a` sorts before `b` and is better. `route_id` comparison is lexicographic over 32 bytes. Ties are impossible because distinct routes have distinct `route_id` values.

#### 7.2 Best-Route Selection

```rust
pub fn select_best_route<'a>(
    routes: &'a [(&'a DeterministicRoute, u64)],
) -> Option<&'a DeterministicRoute> {
    routes
        .iter()
        .min_by(|a, b| compare_routes(a.0, b.0, a.1, b.1))
        .map(|(route, _)| *route)
}
```

One definition of order is used for route selection and multi-path secondary ordering (§12); no other route ordering is canonical. Cache eviction has its own total order (§15.2), which shares only the final `route_id` ascending tie-break.

### 8. Route Discovery and Admission

#### 8.1 Discovery Sources

| Source                 | Description       | Priority       |
| ---------------------- | ----------------- | -------------- |
| Gateway advertisements | GDP (RFC-0851)    | Primary        |
| Gossip propagation     | DGP (RFC-0852)    | Primary        |
| Mission coordination   | MON (RFC-0855)    | Mission-scoped |
| Static configuration   | Trusted routes    | Bootstrap      |
| Recursive referrals    | Overlay expansion | Secondary      |

#### 8.2 DGP Carriage

Route advertisements and revocations travel in RFC-0852 `GossipObjectType::RouteUpdate = 0x0002`. The payload starts with a one-byte kind discriminator: `0x01` = route advertisement (DCS-encoded `DeterministicRoute`), `0x02` = revocation (DCS-encoded `RouteRevocation`). No new gossip object type or message type is defined. Route messages propagate incrementally; flood propagation is reserved for bootstrap, partition healing and emergency recovery.

#### 8.3 Admission Validation

`admit_route(route, &AdmissionInput, &mut replay)` is the enforcement entry point. `AdmissionInput` carries `receiving_domain`, `current_epoch`, `algorithm`, `public_key`, `signing_identity_creation_epoch`, `trust_state`, `revocations`, `mission_policy` and `relay_metadata`. `relay_metadata` is one `RelayMetadata` entry per hop in route order; each entry carries the `gateway_id` it describes. A route is admitted only if all steps pass, in this order:

1. **Structure** — `route.validate_structure()` (§4.4).
2. **Signature and signer identity binding** — `route.validate_signature(algorithm, public_key)` (§4.3), then `GatewayIdentity::derive_gateway_id(public_key, route.domain.network_id, signing_identity_creation_epoch)` MUST equal `route.source_gateway`, else `GatewayIdMismatch { expected, derived }`.
3. **Domain** — `route.domain` equals `receiving_domain`, else `DomainMismatch`.
4. **Freshness and replay** — `replay.check(route, current_epoch)` (§8.4); this checks without committing the accepted set.
5. **Expiry** — `route.check_not_expired(current_epoch)`; expiry is `valid_until_epoch != 0 && valid_until_epoch < current_epoch`.
6. **Trust** — `trust_state.verify_route_trust(route)` (§9.2), which requires a state verified against a consensus `TrustRoot` (else `TrustRootUnverified { epoch }`), an epoch equal to `route.trust_epoch` and a committed entry; admission then requires a current trust epoch: `trust_epoch <= current_epoch` and `current_epoch - trust_epoch <= replay.window()`, else `TrustStateStale { trust_epoch, current_epoch }`.
7. **Revocation** — `revocations.is_revoked(route)` must be false, else `RouteRevoked`.
8. **Mission policy** — a mission-scoped domain MUST supply a policy and a non-mission domain MUST NOT supply one; the supplied policy's `domain` MUST equal `route.domain`; a valid policy MUST satisfy `policy.hop_count_permitted(route.hops.len())` and, for every hop, `RelayMetadata.gateway_id == hop.gateway_id` and `policy.relay_permitted(...)` evaluated on that hop's RFC-0851 relay metadata, else `MissionPolicyRejected` naming the hop index. A supplied policy that fails validation is refused `InvalidMissionPolicy`.
9. **Commit** — only after steps 1–8 pass, `replay.commit(route)` records the route id and the function returns an `AdmittedRoute`.

A route refused at any step 1–8 MUST NOT enter the cache, commit a replay entry, or influence selection. `RouteCache::insert_admitted` accepts only an `AdmittedRoute`; `RouteCache::insert` is the structural cache primitive, validates `route_id`/structure, and MUST be called for an already-admitted route. Refusal returns the corresponding `DrsError` variant (§19). The transport consumer (`DrsTransportBridge`) exposes `admit_and_send`, which calls `admit_route` before dispatch; `resolve_and_send` accepts only an `AdmittedRoute`.

#### 8.4 Freshness and Replay

```rust
pub const DEFAULT_REPLAY_WINDOW: u64 = 1_000;

pub struct ReplayGuard {
    window: u64,
    accepted: std::collections::BTreeMap<[u8; 32], u64>, // route_id -> route_epoch
}

impl ReplayGuard {
    pub fn check(&mut self, route: &DeterministicRoute, current_epoch: u64) -> Result<(), DrsError>;
    pub(crate) fn commit(&mut self, route: &DeterministicRoute);
    pub fn admit(&mut self, route: &DeterministicRoute, current_epoch: u64) -> Result<(), DrsError>;
}
```

A route is fresh iff `route_epoch <= current_epoch` and `current_epoch - route_epoch <= window`. `check` first drops accepted entries older than `window` at `current_epoch`, then refuses a non-fresh route with `RouteNotFresh { route_epoch, current_epoch }`, then refuses an already-accepted `route_id` with `ReplayDetected { route_id }`; it does not insert `route`. The trust state used at admission step 6 is bounded by the same window: `route.trust_epoch <= current_epoch` and `current_epoch - route.trust_epoch <= window`, else `TrustStateStale`. `commit` inserts the accepted entry and is called by `admit_route` only after every §8.3 step passes. `admit` is the standalone check-and-commit convenience for a route already known to satisfy the other steps; full admission MUST use `admit_route`, so a route refused at a later step never burns its id. A route's `valid_until_epoch = 0` disables only the expiry field; it does not bypass the freshness window. The accepted-set retention is `window` epochs after `route_epoch`; the accepted set is part of the §2 admission replay state and its persistence is a deployment concern (Future Work F8).

### 9. Trust-Weighted Routing

#### 9.1 Trust Source and Normalization

DRS defines no parallel relay-trust formula. The trust input is RFC-0860 §4 `RelayScore.composite`, bounded by `9_500_000` (950,000 raw × 10,000 stake multiplier / 1,000). DRS normalizes it to `0..=1_000_000`:

```rust
pub const RELAY_COMPOSITE_MAX: u64 = 9_500_000;
pub const DRS_TRUST_MAX: u64 = 1_000_000;

pub fn normalize_relay_score(composite: u64) -> u64 {
    let clamped = composite.min(RELAY_COMPOSITE_MAX);
    clamped.saturating_mul(DRS_TRUST_MAX) / RELAY_COMPOSITE_MAX
}

pub fn compute_trust_score(composite: u64) -> Result<u64, DrsError> {
    if composite > RELAY_COMPOSITE_MAX {
        return Err(DrsError::TrustScoreOutOfRange {
            composite,
            max: RELAY_COMPOSITE_MAX,
        });
    }
    Ok(normalize_relay_score(composite))
}
```

`proof_of_relay` counts are not a DRS input; only the committed composite is. RFC-0860 §4 is the single home for constructing `RelayScore.composite`. RFC-0860 v1.6.0 amended its §7.3 and §10 statements that previously described RFC-0856 as reading the capped `proof_of_relay` count, so both documents now state the composite input.

#### 9.2 Committed Trust State

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustEntry {
    pub gateway_id: [u8; 32],
    pub composite: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustRoot {
    pub trust_root: [u8; 32],
    pub epoch: u64,
    pub entry_count: u64,
}
```

Entries are sorted by `gateway_id` ascending; a duplicate `gateway_id` or composite above `9_500_000` is refused. Leaf and internal hashes are:

```text
leaf  = BLAKE3-256("octo:drs:trust-leaf:v1" || gateway_id || u64_be(composite))
node  = BLAKE3-256("octo:drs:trust-node:v1" || left || right)
empty = BLAKE3-256("octo:drs:trust-empty:v1")
```

An odd node is promoted unchanged. The empty-state commitment is the labelled empty hash, not 32 zero bytes.

`TrustState::verify_route_trust(route)` enforces:

1. The state was verified against a consensus `TrustRoot` (`is_verified()`), else `TrustRootUnverified { epoch }`.
2. `route.trust_epoch == root.epoch`, else `TrustRootUnavailable { epoch }`.
3. `source_gateway` has an entry, else `TrustEntryMissing { gateway_id, epoch }`.
4. `compute_trust_score(entry.composite)` equals `route.trust_score`, else `TrustScoreMismatch { expected, actual }`.

A gateway therefore cannot self-declare a trust score: the score is accepted only when it equals the normalization of the gateway's committed composite for that epoch. The `TrustRoot` is derived from the epoch's RFC-0860 composite set; it is not signed by the advertising gateway and is distinct from RFC-0851's per-advertisement `trust_root` field. An implementation MUST NOT substitute the advertisement field for the epoch trust state.

The epoch `TrustRoot` is a consensus-carried commitment. `TrustState::from_entries` is a local constructor that commits to the entries it was given and leaves the state unverified (`is_verified() == false`); a verifier receiving entries from the network MUST construct the state with `TrustState::from_entries_with_root(entries, epoch, expected_root)` or call `verify_commitment(&expected_root)` against the consensus-carried root, which marks the state verified. `verify_commitment` checks the commitment field by field and names the first disagreement: root bytes → `TrustRootMismatch { expected, actual }`, epoch → `TrustRootEpochMismatch { expected, actual }`, entry count → `TrustRootEntryCountMismatch { expected, actual }`. A state built with `from_entries` alone MUST NOT be used to accept network routes; `verify_route_trust` refuses it with `TrustRootUnverified { epoch }`.

#### 9.3 Stake, Slashing, and RFC-0860 Alignment

Stake eligibility is governed upstream: a gateway appears in the epoch `TrustState` only when the RFC-0860 eligibility process includes it. RFC-0860's fixed `MINIMUM_STAKE = 1000 OCTO-B` for reward eligibility MUST NOT be reduced by DRS. Scope-specific gateway dual-stake amounts are owned by RFC-0851 §11.1 (Local 0 OCTO + 0 OCTO-B; Regional 500 OCTO + 50 OCTO-B; Global 1,000 OCTO + 100 OCTO-B; Consensus 1,000 OCTO + 200 OCTO-B; Mission per MON governance; Private invite-defined), with the 1,000 OCTO global floor also recorded in `docs/03-technology/blockchain-integration.md`; the dual-stake model itself is described in `docs/04-tokenomics/token-design.md` §10–§11. Eligibility is enforced upstream, not re-checked by route admission. DRS defines no slashing formula, slash amount, or adjudicator: route forgery is refused at admission (signature or trust mismatch), and any slashing follows the network governance and RFC-0860 processes. DRS MUST NOT accept an advertisement on the basis of an unverified stake claim.

#### 9.4 RFC-0858 Consumer Boundary

RFC-0858 §8 is the onion route construction consumer of DRS. DRS produces ordered candidate routes with 1..=8 hops; RFC-0858 requires 2..=8 hops for onion routes and applies its own selection constraints: the fixed per-domain `domain_key` SHOULD input, `min_trust_score` expressed in **RFC-0860 composite points**, `min_transport_diversity`, and the five diversity dimensions of RFC-0858 §8. Those constraints and dimensions are not DRS scoring fields and are applied by the RFC-0858 layer over DRS candidates; an implementation checks `min_trust_score` against `TrustEntry.composite`, not against the normalized DRS `trust_score`. RFC-0858 §8 explicitly separates its diversity weights from DRS §6.1's scoring weights. RFC-0856 does not define a secret selection input, so a deployment requiring RFC-0858 §2.3 unlinkability must supply one outside DRS.

### 10. Adaptive Route Evolution

#### 10.1 Adaptation Triggers

```rust
#[repr(u16)]
pub enum RouteAdaptationTrigger {
    CarrierFailure = 0x0001,
    TrustDegradation = 0x0002,
    CensorshipDetected = 0x0003,
    MissionPolicyChange = 0x0004,
    GatewayCompromise = 0x0005,
    EpochTransition = 0x0006,
}
```

#### 10.2 Deterministic Versus Local Adaptation

A consensus route transition occurs only when a member of the §2 input tuple changes: a new route advertisement is admitted, the active weight entry changes by epoch, a new trust epoch is committed, a revocation is applied, or the epoch advances. Given identical tuple values, all nodes produce identical route sets and orderings.

Locally observed triggers (`CarrierFailure`, `CensorshipDetected`) are Class C observations. They MAY drive local failover hints or a local multi-path choice (§12), but MUST NOT alter a signed route, the trust state, the weight schedule or consensus selection. A node that wants a replacement route selects among already-admitted routes using §7.1.

### 11. Onion-Compatible Routing and Privacy

#### 11.1 Relay Knowledge Partition

DRS computes the ordered hop list; RFC-0858 wraps it in onion layers. The RFC-0858 §2.3 partition is the authoritative statement of what a relay learns; this section restates it for the DRS/ORR boundary:

- The **entire 172-byte cleartext outer header** is public: `route_id`, `message_id`, `layered_route_root`, `protocol_version`, `hop_count`, `dest_ephemeral_public`, `route_nonce` and `freshness_witness`.
- Six facts are disclosed: the relay's position (`hop_index` in the cleartext hop record); the route length (`hop_count`); the source's transport peer address; the source's per-route message ordering (`freshness_witness`); the existence of a destination layer (`dest_ephemeral_public`); and the route's message count (`message_id`).
- The other four header fields disclose nothing beyond those six: `route_id` groups a route's messages, `layered_route_root` is an opaque digest, `protocol_version` is already exposed by version negotiation, and `route_nonce` binds the route id to the source.
- A relay does not learn the previous hop's gateway id; it learns only the previous hop's transport peer address (RFC-0858 §2.7.2). It does not learn the origin identity, the destination identity except at the exit, or the full hop list.

#### 11.2 Privacy Limits of Deterministic Selection

DRS uses only public inputs (§2) and defines no secret selection input. Deterministic selection therefore makes the hop list computable by any observer who holds the input tuple and knows the source, destination and epoch. Route advertisements additionally carry `hops` in cleartext over DGP (§8.2), so an observer of an advertisement learns the hop list without performing the derivation. DRS makes **no** route-correlation or topology-concealment claim; RFC-0858 §2.3 and its assumption A13 record this unlinkability cost. Mission isolation is an admission property (§3.5), not a traffic-concealment property. A deployment that needs unlinkability against a passive observer must supply a secret selection input outside this document (Future Work F9). Cover traffic, participant enumeration resistance and topological hiding are not provided by DRS.

#### 11.3 Onion Route Integration

DRS supplies the ordered hop list; RFC-0858 §3.1 derives keys and nonces by BLAKE3 extract-and-expand from `source_onion_secret` or X25519 shared secrets, with the RFC-0858 `route_id` and `message_id` in the derivation info string; `route_nonce` makes the RFC-0858 route id unique per `(source, route instance)`, and per-message freshness/ordering is the source's `freshness_witness`/`message_id` counter. Validation remains deterministic. DRS's `route_id` (§4.2) is not the RFC-0858 `route_id` and MUST NOT be substituted for it in any onion key derivation.

### 12. Multi-Path Routing

#### 12.1 Multi-Path Route Set

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredRoute {
    pub route: DeterministicRoute,
    pub route_score: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiPathRoute {
    /// Best route under §7.1
    pub primary: ScoredRoute,
    /// Secondary routes, strictly ordered by §7.1 (best first)
    pub secondaries: Vec<ScoredRoute>,
    pub policy: MultiPathPolicy,
}

#[repr(u16)]
pub enum MultiPathPolicy {
    /// Primary only; fail over to the first secondary when primary fails
    Failover = 0x0001,
    /// Propagate on all paths simultaneously
    Redundant = 0x0002,
    /// Deterministic round-robin split across all routes
    LoadBalance = 0x0003,
}
```

`MultiPathRoute::validate()` requires: no duplicate `route_id` among primary and secondaries; `primary` is canonical-best against every secondary; `secondaries` are in strict §7.1 order. The candidate set is chosen locally (Class C) and MUST be revalidated if rebuilt.

#### 12.2 Packet Mapping

`select_route_for_packet(packet_sequence_number, primary_failed)`:

| Policy        | Result                                                                                                              |
| ------------- | ------------------------------------------------------------------------------------------------------------------- |
| `Failover`    | primary when `primary_failed == false`; otherwise first secondary, or primary if no secondary exists                |
| `Redundant`   | primary (all routes are returned by `routes_for_packet`)                                                            |
| `LoadBalance` | index `packet_sequence_number % (1 + secondaries.len())`; index 0 is primary, index `i > 0` is `secondaries[i - 1]` |

`routes_for_packet` returns the primary followed by all secondaries in §7.1 order for `Redundant`, and the single selected route for the other policies. Probabilistic splitting is forbidden. `primary_failed` is a local observation (Class C); once supplied, the mapping is a deterministic pure function (Class A).

### 13. Mission-Aware Routing

#### 13.1 Mission Route Policy

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StealthConfig {
    /// Minimum censorship-resistance class (0..=65535)
    pub min_censorship_resistance: u16,
    /// Exact ASNs excluded, strictly ascending and unique
    pub blocked_asns: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionRoutePolicy {
    /// Mission-scoped domain (Mission flag set, non-zero mission id)
    pub domain: RouteDomain,
    /// Allowed regions; Global allows every region (strictly ascending, unique)
    pub allowed_regions: Vec<GeoRegion>,
    /// Minimum normalized DRS trust score (0..=1_000_000)
    pub min_trust_score: u64,
    /// Minimum relay bandwidth class
    pub min_bandwidth: BandwidthClass,
    /// Maximum route hops (1..=8)
    pub max_hops: u16,
    /// Optional censorship-resistance floor and blocked ASN list
    pub stealth: Option<StealthConfig>,
}
```

#### 13.2 Policy Validation

`MissionRoutePolicy::validate()` returns `InvalidMissionPolicy { field }` when any of these fail:

1. `domain.validate()` succeeds and the `Mission` flag is set.
2. `allowed_regions` is non-empty and strictly ascending by `GeoRegion` discriminant.
3. `min_trust_score <= 1_000_000`.
4. `max_hops` is in `1..=8`.
5. When `stealth` is present, `blocked_asns` is strictly ascending and unique.

The `domain` field binds a policy to one mission domain. Admission (§8.3 step 8) requires `policy.domain == route.domain` and refuses a policy supplied for a non-mission domain, so a policy for one mission can never filter another mission's candidates.

#### 13.3 Relay Evaluation

`hop_count_permitted(hop_count)` is true iff `1 <= hop_count <= max_hops`. `relay_permitted(relay_trust, relay_region, relay_bandwidth, relay_censorship_resistance, relay_asn)` returns false for an invalid policy and otherwise requires all of:

1. `relay_trust >= min_trust_score` (normalized DRS score).
2. `allowed_regions` contains `GeoRegion::Global` or contains `relay_region`.
3. `relay_bandwidth >= min_bandwidth` under the `BandwidthClass` ordering.
4. When `stealth` is present: `relay_censorship_resistance >= stealth.min_censorship_resistance`, and `relay_asn` is not in `stealth.blocked_asns`.

`relay_satisfies_constraints` returns `policy.validate().is_ok() && policy.relay_permitted(...)`. `AdmissionInput.relay_metadata` carries a `RelayMetadata { gateway_id, trust_score, region, bandwidth, censorship_resistance, asn }` per hop from RFC-0851 gateway advertisements; admission step 8 (§8.3) requires the metadata at index `i` to name `route.hops[i].gateway_id` and evaluates `hop_count_permitted` and `relay_permitted` before canonical ordering, excluding candidates with a rejected hop. `StealthConfig` is a censorship floor, not a randomization or topology-hiding mechanism.

#### 13.4 No Mission Weight Override

The active scoring weight entry is network-level for all domains (§6.3). A mission policy has no weight fields and MUST NOT alter scoring, route identity or ordering; it only filters candidates before selection.

### 14. Route Revocation

#### 14.1 Revocation Object

```rust
pub const REVOCATION_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RouteRevocation {
    /// Format version; MUST be 1
    pub version: u8,
    /// Gateway issuing the revocation
    pub gateway_id: [u8; 32],
    /// Domain the revocation applies to
    pub domain: RouteDomain,
    /// Route ids, strictly ascending and unique; empty revokes all through epoch
    pub route_ids: Vec<[u8; 32]>,
    /// Epoch of this revocation
    pub revocation_epoch: u64,
    /// RFC-0009 AlgorithmId bytes (16 bytes)
    pub signing_algorithm: [u8; 16],
    /// Signature over §14.2; DCS byte-vector encoding
    pub signature: Vec<u8>,
}
```

#### 14.2 Signing and Validation

```text
revocation_signing_bytes =
    "octo:drs:revocation-sign:v1" ||
    u8(version) ||
    gateway_id ||
    domain.encode() ||
    u32_be(route_ids.len()) || route_ids[0] || ... || route_ids[n-1] ||
    u64_be(revocation_epoch) ||
    signing_algorithm[16]
```

`signature` is excluded. The signing key MUST be `gateway_id`'s RFC-0009 identity key; algorithm dispatch follows §4.3, and receipt processing derives `GatewayIdentity::derive_gateway_id(public_key, domain.network_id, identity_creation_epoch)` and requires it to equal `gateway_id`, else `GatewayIdMismatch { expected, derived }`. `RouteRevocation::validate_signature(algorithm, public_key)` returns `SignatureVerificationFailed`, `UnsupportedAlgorithm` or `AlgorithmUnavailable`; `verify_signature` is the boolean convenience. `validate_structure()` validates the domain (§3.4) and refuses `version != 1` or any `route_ids` pair that is not strictly ascending (`InvalidRevocation`).

#### 14.3 Processing and State

```rust
pub struct RevocationRecord {
    pub max_epoch: u64,
    pub all_through_epoch: Option<u64>,
    pub revoked_ids: std::collections::BTreeSet<[u8; 32]>,
}

pub struct RevocationRegistry {
    records: std::collections::BTreeMap<([u8; 32], RouteDomain), RevocationRecord>,
}
```

`RevocationRegistry::apply_verified(revocation)` is the crate-internal post-verification merge: it validates structure, refuses `revocation_epoch < record.max_epoch` with `InvalidRevocation` (stale replay), merges equal epochs idempotently, advances `max_epoch`, inserts explicit ids into `revoked_ids`, and for an empty `route_ids` list advances `all_through_epoch = max(existing, revocation_epoch)`. Receipt processing MUST use `apply_revocation(revocation, receiving_domain, algorithm, public_key, identity_creation_epoch, &mut registry)`: it verifies the signature with `validate_signature`, binds the key to `revocation.gateway_id` via `GatewayIdentity::derive_gateway_id(public_key, revocation.domain.network_id, identity_creation_epoch)` (else `GatewayIdMismatch`), refuses a domain mismatch with `DomainMismatch`, then merges via `apply_verified`. `apply_verified` is not a public receipt entry point.

`is_revoked(route)` or `RouteRevocation::revokes(route)` requires `route.domain == domain` and `route.source_gateway == gateway_id`, then:

- explicit list non-empty: the route is revoked iff `route.route_id` is in `route_ids` — effective permanently, independent of `route_epoch`;
- explicit list empty: the route is revoked iff `route_epoch <= revocation_epoch`.

Processing order on receipt: `apply_revocation` verifies the signature, verifies the signer key binding and the domain match, and merges into the registry; the caller then removes matching entries from the local cache, propagates the revocation in DGP `RouteUpdate` kind `0x02` (§8.2), and logs for audit. A revoked `route_id` cannot be un-revoked. Because `route_id` binds route content (§4.2), re-advertising the same content yields the same id and remains revoked; a replacement route must change content (including `route_epoch`) to obtain a new id, and when revoked by an empty list its `route_epoch` must exceed the revocation epoch.

### 15. Route Persistence

#### 15.1 Cache Entry

```rust
#[derive(Clone, Debug)]
pub struct RouteCacheEntry {
    pub route: DeterministicRoute,
    /// Score computed with the weights active when this route was cached
    pub route_score: u64,
    /// Epoch when this route was first inserted
    pub first_seen_epoch: u64,
    /// Epoch when this route was last accessed or revalidated
    pub last_accessed_epoch: u64,
}
```

The cache is keyed by `route_id`, which already binds the domain. `get` updates `last_accessed_epoch`; an entry expired at `current_epoch` is removed and reported as absent (`None`). `insert` on an existing id preserves `first_seen_epoch` and updates the score, route and `last_accessed_epoch`. Cache contents, access epochs and the score captured at insertion are local operational state (Class C), not a consensus output. `insert` checks zero capacity first, refusing every insertion into a zero-capacity cache with `CacheFull { max_entries: 0 }`, then structurally validates the route; `insert_admitted` is the post-admission entry point accepting only an `AdmittedRoute`.

#### 15.2 Deterministic Eviction and Expiry

Eviction order is the total order:

```text
(route_score ASC, last_accessed_epoch ASC, route_cost DESC, route_id ASC)
```

Equivalently, the map key uses `u64::MAX - route_cost` for the cost component because the map iterates ascending. The first entry in this order is the worst and is evicted first. When the cache is at capacity, a new route is refused with `CacheFull { max_entries }` if its full key is strictly less than the current worst key; otherwise the worst entry is evicted and the new entry is inserted. A zero-capacity cache (`max_entries == 0`) refuses every insertion with `CacheFull { max_entries: 0 }`.

Given identical cache entries, access history, capacity and max age, two nodes evict and expire the same entries. Because access history and capacity are local operational state (Class C), nodes with different local access histories or capacities may retain different subsets; the retained cache is not a consensus output.

Expiry rules:

- `route.is_expired(current_epoch)` is `valid_until_epoch != 0 && valid_until_epoch < current_epoch`; `valid_until_epoch = 0` means the expiry field is disabled.
- `evict_expired(current_epoch, max_age)` removes an entry when `is_expired` is true or `current_epoch.saturating_sub(first_seen_epoch) > max_age`.
- The network parameter `route_cache_max_age_epochs` defaults to `100` and is in `1..=1000`.

`valid_until_epoch = 0` does not exempt a route from the cache max-age rule or from the admission freshness window (§8.4).

#### 15.3 Invalidation

A cached entry is invalid when: `is_expired(current_epoch)` is true (§15.2); a matching revocation applies (§14.3); revalidation against the current `TrustState` fails (§9.2); its signature fails; or a mission policy rejects one of its hops.

### 16. Partition Resilience

#### 16.1 Local Diagnostics

```rust
#[repr(u16)]
pub enum PartitionState {
    Healthy = 0x0001,
    Degraded = 0x0002,
    Partitioned = 0x0003,
    Recovering = 0x0004,
}
```

`PartitionMetrics::compute_state(total, reachable)` returns `Healthy` when `total == 0` or fewer than 20% of relays are unreachable (with `reachable` clamped to `total`), `Degraded` at 20%–49% unreachable, and `Partitioned` at 50% or more unreachable. `needs_recomputation()` is true for `Partitioned` and `Recovering`. These states are local Class C diagnostics; they do not enter route validation, route identity, scoring or consensus state.

#### 16.2 Partitioned Operation and Reconciliation

A partitioned segment MAY continue using cached routes. On reconnection, nodes exchange route summaries through DGP anti-entropy. Reconciliation of admitted candidates is deterministic:

1. Each received route re-enters the §8.3 admission pipeline independently.
2. The admitted candidate set is the union keyed by `route_id`; an identical `route_id` carries identical signed content, so duplicate delivery is idempotent (replay rules in §8.4 still apply to fresh admissions).
3. Revocation registries merge by the epoch rule in §14.3.

Given identical shared inputs (the §2 tuple), reconciled nodes hold identical admitted candidate sets and select the same best route. Local caches are Class C operational state: capacity, access history and insertion history can differ, so retained cache subsets are not required to be identical and no capacity normalization is defined beyond the network parameter. Local failover is not a consensus transition (§10.2), and this document states no wall-clock failover bound.

### 17. Token Economics Integration

#### 17.1 Settlement Mapping

| Activity              | Token               | Rationale                                                                           |
| --------------------- | ------------------- | ----------------------------------------------------------------------------------- |
| Route bandwidth       | OCTO-B              | Relay bandwidth per hop, settled per RFC-0860                                       |
| Gateway uptime        | OCTO-N              | Availability and stable routing incentives                                          |
| Trusted relaying      | (no separate token) | Trust weighting uses committed RFC-0860 composite; relay rewards follow RFC-0860 §8 |
| Mission orchestration | OCTO-O              | Mission-specific route orchestration                                                |
| Route attestation     | OCTO-S              | Storage of route proofs (future)                                                    |

#### 17.2 Route Cost Field

`DeterministicRoute.route_cost` is a signed, route-bound **total** route cost in micro OCTO-B across all hops. A gateway computes its own advertised cost; the signed field is authoritative for scoring and admission. The optional `RouteCostBreakdown` helper (base cost per hop, bandwidth multiplier, geographic penalty, trust discount) returns a total across `hop_count` for populating `route_cost`; it is a local Class C pricing convenience and MUST NOT override the signed `route_cost`. DRS mints no token and defines no trust premium token.

#### 17.3 Stake Eligibility

Eligibility is enforced by the discovery and RFC-0860 layers; see §9.3 and the Token Economics Reference under Economic Analysis.

### 18. AI-Native Routing

#### 18.1 Advisory Scope

AI agents MAY:

- propose route optimizations and weight-schedule entries for governance review;
- predict carrier failures for local Class C hints;
- suggest relay diversity improvements to operators;
- propose mission policies through RFC-0855 mission state.

#### 18.2 Deterministic Constraint

AI output is not a member of the §2 input tuple. Canonical route selection is the pure function `(advertisements, active weights, trust state, current epoch, mission policy, revocation state) -> ordered routes`; two runs with different AI outputs and identical tuple inputs MUST return identical results. AI output is not an input to that function, so the property is structural; Phase 4.3 adds the advisory-boundary test. AI cannot modify mission weights (§13.4), sign advertisements, alter the trust state, or bypass admission. Any AI-proposed weight change becomes authoritative only through the network weight schedule (§6.3).

### 19. Error Types

Every refusal names one `DrsError` variant carrying the failed condition's typed inputs. A rejected route MUST NOT enter the cache or influence selection.

```rust
pub enum DrsError {
    RouteNotFound { route_id: [u8; 32] },
    InvalidWeights { field: String },
    InvalidWeightSchedule { reason: String },
    CacheFull { max_entries: u32 },
    InvalidRouteDomain { domain: RouteDomain },
    DomainMismatch { route_domain: RouteDomain, receiving_domain: RouteDomain },
    SignatureVerificationFailed,
    UnsupportedAlgorithm { algorithm: [u8; 16] },
    AlgorithmUnavailable { algorithm: [u8; 16] },
    GatewayIdMismatch { expected: [u8; 32], derived: [u8; 32] },
    TrustRootMismatch { expected: [u8; 32], actual: [u8; 32] },
    TrustRootEpochMismatch { expected: u64, actual: u64 },
    TrustRootEntryCountMismatch { expected: u64, actual: u64 },
    TrustRootUnverified { epoch: u64 },
    TrustStateStale { trust_epoch: u64, current_epoch: u64 },
    TrustScoreOutOfRange { composite: u64, max: u64 },
    TrustScoreMismatch { expected: u64, actual: u64 },
    TrustEntryMissing { gateway_id: [u8; 32], epoch: u64 },
    TrustRootUnavailable { epoch: u64 },
    InvalidRoute { field: String },
    RouteExpired,
    RouteNotFresh { route_epoch: u64, current_epoch: u64 },
    ReplayDetected { route_id: [u8; 32] },
    RouteRevoked { route_id: [u8; 32] },
    InvalidMissionPolicy { field: String },
    MissionPolicyRejected { route_id: [u8; 32], reason: String },
    InvalidRevocation { reason: String },
}
```

| Variant                                             | Raised when                                                                                                                                                                                                                         |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `RouteNotFound { route_id }`                        | a required cache lookup misses for `route_id`                                                                                                                                                                                       |
| `InvalidWeights { field }`                          | a weight is outside `0..=1_000_000` or the five weights do not sum to `1_000_000` (§6.2)                                                                                                                                            |
| `InvalidWeightSchedule { reason }`                  | a schedule lacks genesis at epoch 0, repeats an activation epoch, or has no active entry (§6.3); an invalid entry itself returns `InvalidWeights` (§6.2)                                                                            |
| `CacheFull { max_entries }`                         | insertion of a new route would exceed `max_entries` and its full eviction key is worse than the worst cached key, or `max_entries == 0` (§15.2)                                                                                     |
| `InvalidRouteDomain { domain }`                     | the domain carries zero, unknown or multiple scope-flag bits, or Mission-bit/`mission_id` disagree (§3.4)                                                                                                                           |
| `DomainMismatch { route_domain, receiving_domain }` | an admission route or revocation carries a domain different from the receiving domain (§8.3 step 3, §14.3)                                                                                                                          |
| `SignatureVerificationFailed`                       | the signature does not verify over the signing bytes under the route's or revocation's algorithm and key (§4.3, §14.2)                                                                                                              |
| `UnsupportedAlgorithm { algorithm }`                | `signing_algorithm` is not a registered RFC-0009 algorithm or the supplied verifier algorithm differs (§4.3, §14.2)                                                                                                                 |
| `AlgorithmUnavailable { algorithm }`                | the signature algorithm registry failed to bootstrap (§4.3, §14.2)                                                                                                                                                                  |
| `GatewayIdMismatch { expected, derived }`           | the signer key does not derive the claimed gateway id at the supplied identity creation epoch (§4.3, §8.3 step 2, §14.3)                                                                                                            |
| `TrustScoreOutOfRange { composite, max }`           | an RFC-0860 composite exceeds `9_500_000` (§9.1)                                                                                                                                                                                    |
| `TrustScoreMismatch { expected, actual }`           | `trust_score` is not the normalized committed composite for `source_gateway` (§9.2)                                                                                                                                                 |
| `TrustEntryMissing { gateway_id, epoch }`           | the committed trust state has no entry for `gateway_id` at `epoch` (§9.2)                                                                                                                                                           |
| `TrustRootUnavailable { epoch }`                    | the supplied trust state's epoch differs from `route.trust_epoch` (§9.2)                                                                                                                                                            |
| `TrustRootMismatch { expected, actual }`            | a `TrustState` root bytes differ from the consensus-carried `TrustRoot` (§9.2)                                                                                                                                                      |
| `TrustRootEpochMismatch { expected, actual }`       | a `TrustState` root epoch differs from the consensus-carried `TrustRoot` (§9.2)                                                                                                                                                     |
| `TrustRootEntryCountMismatch { expected, actual }`  | a `TrustState` root entry count differs from the consensus-carried `TrustRoot` (§9.2)                                                                                                                                               |
| `TrustRootUnverified { epoch }`                     | a `TrustState` was built without verifying it against a consensus `TrustRoot` (§9.2)                                                                                                                                                |
| `TrustStateStale { trust_epoch, current_epoch }`    | the route's `trust_epoch` is in the future or older than the replay window at admission step 6 (§8.3, §8.4)                                                                                                                         |
| `InvalidRoute { field }`                            | a structural invariant fails: hop count, `hop_count`, `hop_index`, transport score, last hop, trust range, expiry ordering, transport root, route id, or a duplicate trust entry (§4.4, §5.3, §9.2)                                 |
| `RouteExpired`                                      | admission expiry check sees `valid_until_epoch != 0 && valid_until_epoch < current_epoch` (§8.3)                                                                                                                                    |
| `RouteNotFresh { route_epoch, current_epoch }`      | `route_epoch > current_epoch` or the age exceeds the replay window (§8.4)                                                                                                                                                           |
| `ReplayDetected { route_id }`                       | `route_id` is already in the accepted set (§8.4)                                                                                                                                                                                    |
| `RouteRevoked { route_id }`                         | admission step 7 finds the route revoked in the registry (§8.3, §14.3)                                                                                                                                                              |
| `InvalidMissionPolicy { field }`                    | a mission policy fails §13.2 validation (invalid or non-mission domain, regions, thresholds, hops, blocked ASNs)                                                                                                                    |
| `MissionPolicyRejected { route_id, reason }`        | admission step 8 has no policy for a mission domain, a policy for another or a non-mission domain, the hop count exceeds `max_hops`, relay metadata is missing or names another gateway, or a hop's relay is rejected (§8.3, §13.3) |
| `InvalidRevocation { reason }`                      | a revocation has a wrong version, non-ascending ids, or a stale epoch (§14.2, §14.3)                                                                                                                                                |

## Lifecycle Requirements

### Route Lifecycle State Machine

```mermaid
stateDiagram-v2
    [*] --> Advertised: gateway signs route (§4)
    Advertised --> Rejected: admission step fails (§8.3)
    Advertised --> Accepted: admission passes
    Accepted --> Cached: insert into RouteCache (§15)
    Cached --> Accessed: get updates last_accessed_epoch
    Accessed --> Cached: return entry
    Cached --> Expired: expiry or max age (§15.2)
    Cached --> Revoked: valid revocation applied (§14.3)
    Cached --> Invalidated: trust/signature/policy revalidation fails (§15.3)
    Cached --> Evicted: capacity eviction (§15.2)
    Expired --> [*]
    Revoked --> [*]
    Invalidated --> [*]
    Evicted --> [*]
    Rejected --> [*]
```

### Route Transition Table

| From       | To          | Trigger                                | Deterministic? | Side Effects                                     | Signing Requirement            |
| ---------- | ----------- | -------------------------------------- | -------------- | ------------------------------------------------ | ------------------------------ |
| Advertised | Accepted    | All §8.3 steps pass                    | Yes            | Route may enter selection                        | Route signature (§4.3)         |
| Advertised | Rejected    | Any §8.3 step fails                    | Yes            | None; no cache entry                             | Route signature checked (§4.3) |
| Accepted   | Cached      | `insert`                               | Yes            | Store score, first_seen and last_accessed epochs | None                           |
| Cached     | Accessed    | `get(route_id, epoch)`                 | Yes            | Update last_accessed_epoch                       | None                           |
| Cached     | Expired     | `is_expired` or max age                | Yes            | Removed from cache                               | None                           |
| Cached     | Revoked     | Valid revocation applied               | Yes            | Removed from cache                               | Revocation signature (§14.2)   |
| Cached     | Invalidated | Revalidation fails                     | Yes            | Removed from cache                               | None                           |
| Cached     | Evicted     | Capacity full and new key is not worse | Yes            | Worst entry removed                              | None                           |

### Liveness, Recovery, and Time Bounds

- **Liveness:** DRS defines no heartbeat. Gateway liveness is RFC-0851/RFC-0860; route freshness is bounded by the replay window (§8.4).
- **Recovery:** a new higher-epoch signed advertisement, a new trust epoch, a new weight activation or a revocation drives recovery; local partition state (§16) is diagnostic only.
- **Bounds:** hops `1..=8`; replay window default `1_000` epochs; cache max age default `100` epochs, range `1..=1_000`; cache capacity is a network parameter; `valid_until_epoch = 0` disables only the expiry field.

## Determinism Requirements

- All consensus arithmetic is integer `u64` with saturating operations; no floating point.
- Encoding uses RFC-0126 big-endian fixed-width integers and `u32_be` length prefixes in declared field order.
- Every hash has a unique ASCII domain-separation label: `octo:drs:domain:v1`, `octo:drs:route-id:v1`, `octo:drs:route-sign:v1`, `octo:drs:transport-leaf:v1`, `octo:drs:transport-node:v1`, `octo:drs:transport-empty:v1`, `octo:drs:trust-leaf:v1`, `octo:drs:trust-node:v1`, `octo:drs:trust-empty:v1`, `octo:drs:revocation-sign:v1`.
- Map iteration that affects an output is replaced by an explicit total order (`gateway_id` in the trust tree, `route_id` in cache key ties, §7.1 for routes).
- Epoch values come from the DOT logical clock (RFC-0850 §5), never from wall time.
- DRS protocol version `1` is bound into `route_id`; a changed preimage requires a new version and a new label.

## RFC-0008 Execution Class Mapping

| DRS Operation                                                       | Class | Rationale                                                                    |
| ------------------------------------------------------------------- | ----- | ---------------------------------------------------------------------------- |
| Route scoring (§6)                                                  | A     | Consensus-critical scoring                                                   |
| Weight schedule lookup (§6.3)                                       | A     | Determines every node's weights                                              |
| Route ID derivation (§4.2)                                          | A     | Consensus-critical commitment                                                |
| Canonical route ordering (§7)                                       | A     | Determines best route                                                        |
| Route admission (§8.3)                                              | A     | Determines accepted set                                                      |
| Trust normalization and trust-root commitment (§9)                  | A     | Consensus-critical trust input                                               |
| Route trust verification (§9.2)                                     | A     | Prevents self-declared trust                                                 |
| Revocation validation and registry merge (§14)                      | A     | Consensus-critical route state                                               |
| Mission policy validation and relay evaluation (§13)                | A     | Consensus-critical candidate filter                                          |
| Route cache eviction order (§15.2)                                  | C     | Local cache state; deterministic given identical contents and access history |
| Multi-path packet mapping given policy and `primary_failed` (§12.2) | A     | Deterministic packet target                                                  |
| Partition reconciliation candidate union and admission (§16.2)      | A     | Deterministic convergence of admitted candidates                             |
| Cache retained-set convergence (§16.2)                              | C     | Depends on local capacity and access history                                 |
| Route discovery from network sources                                | C     | Non-deterministic network conditions                                         |
| Local partition diagnostics (§16.1)                                 | C     | Local reachability observation                                               |
| Local failover trigger `primary_failed`                             | C     | Local observation                                                            |
| Route pricing helper (§17.2)                                        | C     | Signed `route_cost` is authoritative                                         |
| AI advisory output (§18)                                            | C     | Not a selection input                                                        |
| Latency measurement and probing                                     | C     | Non-deterministic timing/transport                                           |
| Onion route construction (RFC-0858)                                 | C     | ORR layer consumer                                                           |

## Performance Targets

| Metric                   | Target        | Notes                                           |
| ------------------------ | ------------- | ----------------------------------------------- |
| Route scoring            | <1ms          | Single route score computation                  |
| Route selection          | <10ms         | Select best from 100 candidates                 |
| Route cache lookup       | <1µs          | Ordered map lookup by route_id                  |
| Trust state construction | <5ms          | Sort and commit entries                         |
| Route propagation        | <1s           | New route visible to connected peers            |
| Reconciliation           | <60s          | Full route table reconciliation after partition |
| Throughput               | >10K routes/s | Route processing rate                           |

## Implicit Assumptions Audit

| Assumption                                                                                                  | Where Relied Upon | Blast Radius if False                                    | Mitigation / Status                                                                                                                                                                                                                                                |
| ----------------------------------------------------------------------------------------------------------- | ----------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The epoch trust state is derived from RFC-0860 composites without compromise                                | §9.2, §8.3        | Critical: forged composites pass admission               | Consensus-carried `TrustRoot` checked by `from_entries_with_root`/`verify_commitment`; state carries a verified flag and `verify_route_trust` refuses unverified states (`TrustRootUnverified`); `trust_epoch` is bounded by the replay window (`TrustStateStale`) |
| `source_gateway`'s RFC-0009 identity key is the correct signer key and key rotation is visible to verifiers | §4.3              | High: stale key accepts/rejects wrongly                  | Admission derives `GatewayIdentity::derive_gateway_id(public_key, network_id, signing_identity_creation_epoch)` and requires equality with the claimed gateway (`GatewayIdMismatch`); resolve from current identity record, rotation per RFC-0009                  |
| Relay metadata used by mission policies comes from signed RFC-0851 advertisements                           | §13.3             | High: inconsistent candidate filtering                   | Each `RelayMetadata` carries `gateway_id` and admission requires it to equal `hop.gateway_id`; evaluation uses advertised metadata tracked to RFC-0851                                                                                                             |
| All nodes share the same weight schedule and cache parameters                                               | §6.3, §15.2       | High: divergent selection; differing local retention     | Weight schedule is consensus-level and validated; cache state is Class C and affects retention only                                                                                                                                                                |
| `current_epoch` is the DOT consensus logical clock                                                          | §8.4, §15.2       | High: divergent freshness and expiry                     | Epoch from RFC-0850 logical clock; no wall clock                                                                                                                                                                                                                   |
| A partition heals with identical shared inputs and cache capacity                                           | §16.2             | Medium: different retained cache subsets                 | Admitted candidate union and registry merge are deterministic; retained caches are Class C                                                                                                                                                                         |
| Upstream discovery/PoRelay enforces dual-stake and minimum-stake eligibility                                | §9.3              | High: ineligible gateway could be present in trust state | Trust state is the gate; DRS refuses missing entries; tracked to RFC-0860                                                                                                                                                                                          |
| The DRS input tuple is public to a passive observer                                                         | §11.2             | High: route correlation and hop-list derivation          | Documented limitation; no concealment claimed; Future Work F9                                                                                                                                                                                                      |
| Persistence of `ReplayGuard` and `RevocationRegistry` across restarts is a deployment responsibility        | §8.4, §14.3       | Medium: replay after restart                             | Documented; Future Work F8                                                                                                                                                                                                                                         |
| Transport vector scores are gateway claims bound by the signed root, not measured truth                     | §5.3              | Medium: misleading carrier quality                       | Signed and root-bound; disputes are an economic/reputation matter                                                                                                                                                                                                  |
| Route-level scoring classes and `route_cost` are gateway claims, not measured or committed values           | §6.1, §6.4        | Medium: a gateway advertises favourable classes/cost     | Signed and bound into `route_id`; trust is committed; independent measurement is future work                                                                                                                                                                       |

## Security Considerations

### Consensus Attacks

Ordering is one total order (§7.1); route identity binds all fields and the algorithm (§4.2); scoring weights validate and activate by epoch (§6); there is no parallel trust formula (§9.1). A malicious relay cannot change a route's score, identity, domain or trust score without invalidating the identifier, the signature or the trust-state check.

### Economic Exploits

A gateway cannot self-declare a high `trust_score`: admission requires the normalized committed RFC-0860 composite (§9.2). `route_cost` is signed and route-bound (§17.2); a gateway may price itself out of selection but cannot alter another gateway's cost. Stake and slashing are upstream (§9.3).

### Proof Forgery

Signatures are verified through RFC-0009 algorithm dispatch with the 16-byte algorithm identifier bound into `route_id` and the signing preimage (§4.2, §4.3). A mismatched algorithm, unknown algorithm or invalid key yields a refusal. Revocations use a distinct signing label (§14.2).

### Replay Attacks

Admission enforces a freshness window and an accepted-set keyed by `route_id` (§8.4); revocation epochs are monotonic per `(gateway_id, domain)` and stale revocations are refused (§14.3). Route expiry is checked consistently, and `valid_until_epoch = 0` does not bypass freshness.

### Determinism Violations

Forbidden inputs are enumerated in §6.4; every hash is labelled; every ordering is total; integer-only arithmetic is used; the RFC-0008 mapping classifies the causal functions.

### Topology Leakage and Privacy

DRS provides no route-correlation concealment: deterministic selection from public inputs lets an observer with the input tuple compute the hop list (§11.2). RFC-0858 §2.3/A13 record the unlinkability cost. Mission isolation is admission isolation, not traffic concealment. `StealthConfig` is a censorship floor and blocked-ASN filter, not randomized routing.

### Eclipse and Censorship

DRS itself defines no relay-diversity requirement; RFC-0858 §8's diversity objective applies to onion route construction (§9.4). Multi-path policies (§12) allow redundant dissemination and local failover, while the candidate set and any failover observation are Class C.

## Adversarial Review

| Threat                           | Impact   | Mitigation                                                       | Verification                                                                                                          |
| -------------------------------- | -------- | ---------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Non-deterministic scoring        | Critical | Integer-only arithmetic; validated weights; epoch schedule       | `test_scoring_test_vector`, `test_weight_validation_rules`, `test_active_weights_schedule`                            |
| Ordering ambiguity               | Critical | Single `compare_routes` order (§7.1)                             | `test_compare_routes_order`, `test_compare_routes_tie_break_order`                                                    |
| Self-declared trust score        | Critical | `TrustState::verify_route_trust` against committed composite     | `test_trust_state_verifies_route`, `test_trust_state_rejects_forged_score_and_missing_entry`                          |
| Route forgery                    | High     | Algorithm-bound signature (§4.3)                                 | `test_verify_signature_invalid_key`, `test_verify_signature_rejects_mismatched_algorithm`                             |
| Cross-domain replay              | High     | Domain bound into route id and signature; admission domain check | `test_route_id_binds_domain`, `test_route_domain_validate`                                                            |
| Stale replay                     | High     | Freshness window and accepted-set                                | `test_replay_guard`, `test_replay_guard_fresh_and_stale`                                                              |
| Revocation replay or wrong scope | High     | Domain/gateway binding; monotonic registry epoch                 | `test_revocation_registry_epoch_and_union`, `test_revocation_binds_domain_and_gateway`                                |
| Cache eviction divergence        | High     | Total key; full-key refusal rule                                 | `test_cache_deterministic_order_and_cost_tiebreak`, `test_cache_reject_tie_worse_by_full_key`                         |
| Multipath policy mismatch        | High     | Explicit per-policy mapping; canonical secondary order           | `test_failover_packet_zero_and_one_use_primary`, `test_redundant_returns_all_routes`, `test_load_balance_round_robin` |
| Mission policy ambiguity         | High     | Validated fields and explicit comparator                         | `test_mission_policy_validation`, `test_relay_stealth_gate_and_blocked_asn`                                           |
| AI-driven selection drift        | Critical | AI excluded from the input tuple; structural, Phase 4.3 test     | RFC-0008 mapping and §18.2                                                                                            |

## Adversary Analysis

| Decision                                                               | Who benefits from breaking it           | Cost to attacker                                                             | Gain if successful                 | Defense and cost to legitimate operation                                                  | Residual risk                                       |
| ---------------------------------------------------------------------- | --------------------------------------- | ---------------------------------------------------------------------------- | ---------------------------------- | ----------------------------------------------------------------------------------------- | --------------------------------------------------- |
| Trust score checked against committed RFC-0860 composite (§9.2)        | Malicious gateway                       | Must obtain an eligible gateway entry or compromise the RFC-0860 trust state | Route advertising at maximum trust | `TrustState` lookup and normalization check; negligible cost, one map lookup and division | Compromise of the upstream trust state              |
| Domain bound into route id and signature (§3.5, §4.2)                  | Mission adversary                       | Must control the signing key of another domain's source gateway              | Cross-mission route acceptance     | Domain comparison and preimage binding; negligible cost                                   | A source deliberately advertising in its own domain |
| Canonical best-first ordering (§7.1)                                   | Node seeking a different selected route | Cannot alter inputs without failing signature/trust checks                   | Divergent best route               | Total order with `route_id` tie-break; negligible cost                                    | None for identical inputs                           |
| Signed, domain-bound, monotonic revocations (§14)                      | Compromised gateway or replay attacker  | Signature forgery or finding an older accepted epoch                         | Keep a revoked route alive         | Signature check and epoch monotonic registry; small state per gateway/domain              | Gateway key compromise until revocation is issued   |
| Local failover input separated from consensus selection (§10.2, §12.2) | Node or observer                        | Local observation cannot change signed state                                 | Local misrouting only              | Pure mapping given `primary_failed`; consensus inputs unchanged                           | Local availability choice remains local             |

## Economic Analysis

### Route Market Dynamics

DRS creates a market for overlay routing:

- **Supply:** gateways providing relay bandwidth;
- **Demand:** missions requiring cross-platform routing;
- **Price:** advertised total `route_cost` in micro OCTO-B, with quality signaled by committed trust and transport classes.

### Route Pricing Model

DRS does not mandate a pricing formula. A gateway prices its own advertisement; `route_cost` is signed and bound into `route_id` and enters scoring via `cost_weight` (§6.1). The local `RouteCostBreakdown` helper may suggest a price from hop count, bandwidth class, geographic penalty and trust discount, but the signed field is authoritative (§17.2). Settlement and relay rewards follow RFC-0860 and the role-token design; DRS defines no new token.

### Token Economics Reference

> Participants MUST satisfy the scope-specific dual-stake requirements of RFC-0851 §11.1 and the dual-stake model described in `docs/04-tokenomics/token-design.md` §10–§11. DRS re-checks no stake claim; eligibility is enforced upstream.

## Compatibility

**The tree is pre-production.** There is no deployment, no testnet, no generated DID, no stored DID, and no artifact in the tree that holds an identity. Nothing is owed a compatibility guarantee, and this RFC states **a clean break**: version 2.0.0 replaces version 1.5.1's route shape, identifier preimage, ordering, trust model, cache, revocation, mission policy and error surface, and those old shapes are deleted in the same change. No compatibility window, dual-write period, deprecation schedule or rollback analysis is specified for a fleet that does not exist.

**Wire discipline.** Route advertisements and revocations use RFC-0852's existing `GossipObjectType::RouteUpdate = 0x0002` with the one-byte kind discriminator of §8.2. When a deployment exists and a shape must change under a fleet, the change gets a new kind id; the rollout is chosen by the RFC that introduces it.

**Forward-engineering guidance.** A future deployment that must migrate live route tables should expect: a protocol-version bump bound into `route_id`; a new DRS preimage label; a new DGP payload kind; and a transition period that would have to specify how nodes holding old route ids admit the new version — none of which this pre-production revision specifies.

## Test Vectors

### Route Scoring

```text
Input:
  route.trust_score = 800000
  route.bandwidth_class = 50000
  route.latency_class = 30000
  route.censorship_resistance_class = 60000
  route.route_cost = 1000

  weights.trust_weight = 500000
  weights.bandwidth_weight = 250000
  weights.latency_weight = 100000
  weights.censorship_weight = 100000
  weights.cost_weight = 50000
  (sum = 1000000)

Expected:
  trust_component       = 800000 × 500000 = 400000000000
  bandwidth_component   = 50000 × 250000  = 12500000000
  latency_component     = 30000 × 100000  = 3000000000
  censorship_component  = 60000 × 100000  = 6000000000
  cost_component        = 1000 × 50000    = 50000000

  score = 400000000000 + 12500000000 + 3000000000 + 6000000000 - 50000000
        = 421450000000
```

### Route Ordering

```text
Route A: score=100, epoch=10, route_id=[0x01; 32]
Route B: score=100, epoch=10, route_id=[0x02; 32]
Route C: score=100, epoch=11, route_id=[0x03; 32]
Route D: score=200, epoch=9,  route_id=[0x04; 32]

Canonical order (best first): D, C, A, B
Reason: D has the highest score;
        C has the highest route_epoch among the score-100 routes;
        A and B share score and epoch, so the lower route_id sorts first.
```

### Trust Normalization

```text
composite = 4_750_000
trust_score = 4_750_000 × 1_000_000 / 9_500_000 = 500_000

composite = 9_500_000
trust_score = 1_000_000

composite = 9_500_001
result = Err(TrustScoreOutOfRange { composite: 9_500_001, max: 9_500_000 })
```

### Domain Encoding

```text
Input:
  network_id = 0x01020304
  mission_id = [0xAB; 32]
  scope_flags = 0x0000000000000004 (Mission)

Expected encoding (44 bytes):
  01 02 03 04 || AB × 32 || 00 00 00 00 00 00 00 04
```

### Independent Wire Vectors

The digests below were computed independently of the Rust implementation with
BLAKE3-256 over the exact byte strings this specification defines. They pin the
labels, field order, big-endian widths and length prefixes in §4.2, §4.3, §5.3,
§9.2 and §14.2, and are asserted by `test_independent_wire_vectors`.

```text
AlgorithmId (ed25519): ca2694013a675a39986f60270097d5b9

Domain global(1) encoding (44 bytes):
  00000001 || 00 × 32 || 0000000000000001
domain_hash = BLAKE3-256("octo:drs:domain:v1" || encoding)
            = 0c29b80157b54e895531e407fc1ce9231bcd24513796f982d533ff4834df5d75

Transport vector (one hop; 16 bytes):
  transport_type = 1
  transport_class = 1
  reliability_score = 900000
  censorship_score = 700000
  cost_class = 3

Route:
  domain = global(1)
  source_gateway = [0x11; 32]
  destination_gateway = [0x33; 32]
  hop_count = 3
  hop 0: hop_index = 0, gateway_id = [0x21; 32], transport = above
  hop 1: hop_index = 1, gateway_id = [0x22; 32], transport = above
  hop 2: hop_index = 2, gateway_id = [0x23; 32], transport = above
  trust_score = 500000
  trust_epoch = 7
  bandwidth_class = 50000
  latency_class = 30000
  censorship_resistance_class = 60000
  route_cost = 1500
  route_epoch = 42
  valid_until_epoch = 100

transport_vector_root = 00ef8a2deecd9057b238c3a7b66ca0f372857ecc8eff8c2d144fec6488cd3ab7
transport_vector_root (empty hop list) = 788e5c9decd6def5ab75a3e5e89160f2ca0092503ecd01c2fc5925af2b2b74b6

route-id input length = 359 bytes
route_id = faa532b87a924ed6f1f70afdfc4f3fc24333c8358cfb0fe3aee80a42f7619697

signing bytes length = 412 bytes
BLAKE3-256(signing bytes) = c61563f4d954a6bbb1fdc73830861fccac8387e8816f5eeab3a5e6fe18a42815

Trust state entries (epoch 7), sorted by gateway_id:
  [0x21; 32] composite 4750000
  [0x22; 32] composite 1000000
  [0x23; 32] composite 9500000
trust_root = 135b59d0e5304f1635e98b6c3df02b0856724f63641508e90a1d16605e95ea20
trust_root (empty entry list) = b71a8b8f95791d3ed3cf497cf6a2a28bc47f8afa782770836bf520a1f5fc2649

Revocation:
  version = 1
  gateway_id = [0x11; 32]
  domain = global(1)
  route_ids = [[0x01; 32], [0x02; 32]]
  revocation_epoch = 50
  signing_algorithm = ed25519 AlgorithmId
signing bytes length = 196 bytes
BLAKE3-256(signing bytes) = 010ecea1c906e06acf83825284b7ab3ae26f6627d8bec7bf1fd20bafe100da31
```

## Alternatives Considered

| Approach                         | Pros             | Cons                                        | Decision                                        |
| -------------------------------- | ---------------- | ------------------------------------------- | ----------------------------------------------- |
| Latency-based routing (OSPF/BGP) | Proven, simple   | Non-deterministic, no censorship resistance | Rejected                                        |
| Random routing                   | Simple           | No optimization, no trust                   | Rejected                                        |
| Centralized routing              | Optimal          | Single point of failure                     | Rejected                                        |
| Pure trust routing               | Security-focused | Ignores bandwidth, latency, cost            | Insufficient                                    |
| Self-declared trust scores       | Simple           | Trivially forged                            | Rejected; committed RFC-0860 composite required |
| AI-determined routing            | Adaptive         | Non-deterministic, consensus risk           | Advisory only                                   |

**Decision:** Deterministic integer scoring with epoch-scheduled weights, committed trust verification, canonical ordering, and advisory-only AI.

## Implementation Phases

### Phase 1: Core Route Engine (Months 1–3)

**Goal:** Deterministic route object, scoring, ordering, and cache.

| Task | Description                                             | RFC Dependency |
| ---- | ------------------------------------------------------- | -------------- |
| 1.1  | Implement `RouteDomain` and validation                  | RFC-0851       |
| 1.2  | Implement `DeterministicRoute` and `route_id`           | RFC-0126       |
| 1.3  | Implement `RouteHop`, `TransportVector`, transport root | —              |
| 1.4  | Implement `compute_route_score` and weight schedule     | —              |
| 1.5  | Implement `compare_routes` and `select_best_route`      | —              |
| 1.6  | Implement `RouteCache` with total eviction order        | —              |
| 1.7  | Unit and integration tests for determinism              | —              |

**Deliverables:** route scoring, ordering, cache, determinism tests.

### Phase 2: Trust and Admission (Months 3–6)

**Goal:** Committed trust verification and route admission.

| Task | Description                                                  | RFC Dependency     |
| ---- | ------------------------------------------------------------ | ------------------ |
| 2.1  | Implement `compute_trust_score` and `TrustState`             | RFC-0860           |
| 2.2  | Implement `TrustRoot` Merkle commitment                      | —                  |
| 2.3  | Implement signature dispatch and `signing_algorithm` binding | RFC-0009           |
| 2.4  | Implement admission pipeline and `ReplayGuard`               | RFC-0851, RFC-0852 |
| 2.5  | Implement DGP `RouteUpdate` carriage                         | RFC-0852           |
| 2.6  | Integration tests with GDP/DGP                               | RFC-0851, RFC-0852 |

**Deliverables:** trust model, admission, propagation.

### Phase 3: Mission Routing and Revocation (Months 6–9)

**Goal:** Mission-scoped policies, revocation, and multi-path.

| Task | Description                                              | RFC Dependency |
| ---- | -------------------------------------------------------- | -------------- |
| 3.1  | Implement `MissionRoutePolicy` validation and evaluation | RFC-0855       |
| 3.2  | Implement `RouteRevocation` and `RevocationRegistry`     | —              |
| 3.3  | Implement `MultiPathRoute` policies and mapping          | —              |
| 3.4  | Implement local partition diagnostics                    | —              |
| 3.5  | Integration tests for policy, revocation, multipath      | —              |

**Deliverables:** mission routing, revocation, multi-path, partition diagnostics.

### Phase 4: Privacy and Economics (Months 9–12)

**Goal:** Onion consumption boundary, pricing helper, and adversarial tests.

| Task | Description                                                   | RFC Dependency |
| ---- | ------------------------------------------------------------- | -------------- |
| 4.1  | Document RFC-0858 consumer boundary and test candidate output | RFC-0858       |
| 4.2  | Implement local route-cost helper (§17.2)                     | —              |
| 4.3  | Implement advisory-only AI proposal boundary test             | RFC-0008       |
| 4.4  | Adversarial and performance test suite                        | —              |

**Deliverables:** consumer integration, pricing helper, adversarial tests.

## Key Files to Modify

| File                                             | Change                                                                                |
| ------------------------------------------------ | ------------------------------------------------------------------------------------- |
| `crates/octo-network/src/drs/mod.rs`             | Module exports, constants, integration tests                                          |
| `crates/octo-network/src/drs/domain.rs`          | `RouteDomain`, `RouteScopeFlag`, validation, mapping                                  |
| `crates/octo-network/src/drs/error.rs`           | `DrsError`                                                                            |
| `crates/octo-network/src/drs/admission.rs`       | `admit_route`, `apply_revocation`, `AdmissionInput`, `AdmittedRoute`, `RelayMetadata` |
| `crates/octo-network/src/drs/route.rs`           | `DeterministicRoute`, `RouteHop`, `TransportVector`, `compare_routes`, `ReplayGuard`  |
| `crates/octo-network/src/drs/scoring.rs`         | `ScoringWeights`, schedule lookup, route score                                        |
| `crates/octo-network/src/drs/trust.rs`           | normalization, `TrustRoot`, `TrustState`                                              |
| `crates/octo-network/src/drs/cache.rs`           | `RouteCache`, eviction, expiry                                                        |
| `crates/octo-network/src/drs/revocation.rs`      | `RouteRevocation`, `RevocationRegistry`                                               |
| `crates/octo-network/src/drs/mission_routing.rs` | `MissionRoutePolicy`, `StealthConfig`, partition diagnostics, pricing helper          |
| `crates/octo-network/src/drs/multipath.rs`       | `MultiPathRoute`, packet mapping                                                      |
| `crates/octo-network/tests/drs_routing.rs`       | Route lifecycle integration tests                                                     |
| `crates/octo-network/tests/drs_deep.rs`          | Deep coverage tests                                                                   |

## Future Work

- F1: Route attestation proofs (RFC-0854 integration)
- F2: Proof-of-Relay trust-pipeline integration (RFC-0860)
- F3: Recursive route aggregation for large overlays
- F4: Machine-learning route optimization (advisory)
- F5: Cross-chain route bridging
- F6: Satellite link route optimization
- F7: Mesh radio route discovery
- F8: Durable `ReplayGuard` and `RevocationRegistry` persistence
- F9: Secret route-selection input for unlinkability (not specified here)
- F10: Cross-domain bridge policy specification

## Rationale

### Why deterministic scoring instead of adaptive?

Adaptive scoring (latency-based, ML-optimized) is non-deterministic. Different nodes would select different routes, breaking consensus. DRS uses integer scoring with epoch-scheduled weights, allowing proposals through governance without making AI output authoritative.

### Why integer arithmetic instead of floating point?

Floating point is non-deterministic across architectures (x86 vs ARM vs RISC-V). Integer arithmetic with scaled values (6 decimal precision via ×1,000,000) yields identical results on all platforms.

### Why a committed trust state instead of the advertised score?

A `trust_score` field alone is a gateway's claim. Verifying it against the normalized committed RFC-0860 composite for the route's `trust_epoch` makes self-declaration insufficient while keeping one trust formula, owned by RFC-0860.

### Why one ordering definition?

The route identifier binds content, the weight schedule fixes scores, and a single best-first order with a `route_id` tie-break guarantees that two implementations holding the same inputs select the same route. Multiple order statements are a correctness defect.

### Why no compatibility window?

The tree is pre-production: no DID exists, no route table is deployed, and no artifact depends on v1.5.1 shapes. A clean break removes the old shapes in the same change and states the forward-engineering guidance without inventing a fleet.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1.0.0   | 2026-05-25 | Initial draft — scoring, trust, mission routing, phases                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.0   | 2026-11-22 | **Amendment — ORR integration points corrected against RFC-0858 as it stood when this revision was made.** §11.1's relay-knowledge list now states RFC-0858 §2.3's partition and says the route length is not hidden; §11.3 no longer calls onion encryption probabilistic; §4.2's `route_id` is marked as different from RFC-0858 §2.1's. No DRS scoring, weighting or selection rule changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.2.0   | 2026-11-22 | **Amendment — §11.1's partition now agrees with RFC-0858 §2.3.** The previous text said a relay learns the previous hop's gateway id; RFC-0858 was amended so §2.3 states the property §11.1 describes. No envelope field, byte count, size, platform identifier or protocol version changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 1.3.0   | 2026-11-22 | **Amendment — §11.1's partition now agrees with RFC-0858 §2.3 as it stood at that revision.** RFC-0858 added a third public fact (per-route message ordering via `freshness_witness`); §11.1 names it and scopes the correction. No DRS scoring, weighting or selection rule changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.4.0   | 2026-11-22 | **Amendment — the Related Use Cases links now resolve.** They pointed at `../../docs/use-cases/…`; the prefix is now `../../../docs/use-cases/…`, and every link resolves. Documentation correction only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.5.0   | 2026-11-25 | **Amendment — the Topology Leakage participant-enumeration row is corrected, and `MissionRoutePolicy::stealth_mode` is given a statement of what it is.** The row credited a stealth mode this RFC does not define; it now says so. No field, weight, route, byte or wire format changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.5.1   | 2026-11-25 | **Amendment — the Version History is put back in order and a stale version pin is unpinned.** Rows are ordered by version; the revision-1.1.0 entry's version pin is replaced by "as it stood when this revision was made". No DRS scoring, weighting or selection rule changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 2.0.0   | 2026-12-23 | **Clean break — DRS specification corrected end to end.** Adds `RouteDomain::validate`; replaces `next_hop`/`ttl_hops` with an ordered `RouteHop` list, `hop_count`, `signing_algorithm` and `trust_epoch`; binds domain, every route field and the algorithm into a labelled `route_id` and signing preimage; defines the labelled transport-vector root with hop-ordered leaves; makes route ordering single and best-first (score DESC, epoch DESC, route id ASC) with `select_best_route`; makes trust the normalized committed RFC-0860 `RelayScore.composite` verified against the labelled `TrustRoot`/`TrustState` (no self-declared trust); validates weights to sum `1_000_000` with an epoch schedule; specifies admission order, replay window and accepted-set; defines revocation on RFC-0852 `RouteUpdate` with a distinct signing preimage and monotonic `RevocationRegistry`; fixes cache eviction to a total key with full-key refusal and `valid_until_epoch = 0` semantics; defines `MultiPathRoute` policy mappings and class consistency; replaces bitmask mission constraints with a validated domain-bound `MissionRoutePolicy` and no weight override; corrects RFC-0858/0860/0851/0852 alignment and privacy claims (six public facts, no concealment claim); updates error variants, test vectors, frontmatter and all template sections. No compatibility window; v1.5.1 shapes are deleted. |
| 2.1.0   | 2026-12-23 | **Admission, trust-root provenance, revocation gating and error-surface amendment.** Adds the single `admit_route` enforcement pipeline (`admission.rs`) whose replay commit happens only after every step passes; `ReplayGuard::check` no longer commits and `commit`/`admit` are explicit; adds `Session`-free `apply_revocation` receipt gating (signature, receiving domain, then `apply_verified`); adds `TrustState::from_entries_with_root`/`verify_commitment` against the consensus-carried `TrustRoot`; validates the receiving domain on revocations and makes route-level scoring classes and `route_cost` an explicit signed gateway claim; enforces `MissionRoutePolicy.max_hops` and invalid-policy refusal in `relay_permitted`; makes `RouteCache::insert` validate structure and refuse zero capacity, with `insert_admitted` accepting only an `AdmittedRoute`; expands the error enum so every refusal names a reachable variant; adds independently computed wire vectors; corrects RFC-0860 alignment to read `RelayScore.composite` (RFC-0860 v1.6.0).                                                                                                                                                                                                                                                                                                                                            |
| 2.2.0   | 2026-12-23 | **Admission binding, trust provenance and cache amendment.** Binds the signer key to `source_gateway`/`gateway_id` via `GatewayIdentity::derive_gateway_id` at `signing_identity_creation_epoch` (`GatewayIdMismatch`); binds `MissionRoutePolicy.domain` to the route/receiving domain and refuses a policy on a non-mission domain; adds `RelayMetadata.gateway_id` bound to the hop gateway; marks `TrustState` verified only by `verify_commitment`/`from_entries_with_root` (`TrustRootUnverified`) and splits root/epoch/entry-count mismatches (`TrustRootMismatch`, `TrustRootEpochMismatch`, `TrustRootEntryCountMismatch`); bounds `trust_epoch` by the replay window (`TrustStateStale`); fixes revocation id lookup on unvalidated input and `PartitionMetrics` arithmetic; makes `RouteCache::get` remove an expired entry and `RouteCache::insert` check zero capacity before structural validation; adds the admission module to Key Files and the bridge's non-test admission, trust and revocation entry points; corrects the AI-boundary wording, Route Ordering vector, `TrustRootUnavailable` row and weight-schedule error row.                                                                                                                                                                                                                                                                     |

## Related RFCs

- RFC-0001 (Process): Mission Lifecycle — mission lifecycle reference
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution classes
- RFC-0009 (Process): Identity Evolution — identity keys, algorithm dispatch
- RFC-0102 (Numeric): Wallet Cryptography — key format
- RFC-0126 (Numeric): Deterministic Serialization — canonical encoding
- RFC-0843 (Networking): OCTO-Network Protocol — native P2P
- RFC-0850 (Networking): Deterministic Overlay Transport — transport layer
- RFC-0851 (Networking): Gateway Discovery Protocol — gateway discovery
- RFC-0852 (Networking): Deterministic Gossip Protocol — propagation
- RFC-0853 (Networking): Overlay Cryptography — encryption, onion routing
- RFC-0854 (Networking): Deterministic Proof Substrate — route attestation
- RFC-0855 (Networking): Mission Overlay Networks — mission overlays
- RFC-0858 (Networking): Onion Relay Routing — onion route consumer
- RFC-0860 (Networking): Proof-of-Relay — relay scoring

## Related Use Cases

- [Decentralized Mission Execution](../../../docs/use-cases/decentralized-mission-execution.md)
- [Privacy-Preserving Query Routing](../../../docs/use-cases/privacy-preserving-query-routing.md)
- [Provable Quality of Service](../../../docs/use-cases/provable-quality-of-service.md)
- [Hybrid AI-Blockchain Runtime](../../../docs/use-cases/hybrid-ai-blockchain-runtime.md)
