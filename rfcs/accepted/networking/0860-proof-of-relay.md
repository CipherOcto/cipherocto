---
title: "RFC-0860: Proof-of-Relay (PoRelay)"
status: Accepted
version: 1.6.1
created: 2026-05-25
updated: 2026-12-23
authors:
  - CipherOcto Core Team
related:
  - RFC-0008 (Process): Deterministic AI Execution Boundary
  - RFC-0104 (Numeric): Deterministic Floating Point
  - RFC-0105 (Numeric): Deterministic Quant Arithmetic
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0630 (Proof Systems): Proof-of-Inference Consensus
  - RFC-0650 (Proof Systems): Proof Aggregation Protocol
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0856 (Networking): Deterministic Route Selection
  - RFC-0858 (Networking): Onion Relay Routing
---

# RFC-0860: Proof-of-Relay (PoRelay)

## Status

Accepted (2026-12-19) — Amended v1.6.1 (2026-12-23)

Promoted from Draft after the adversarial review and the follow-up verification lens
returned PASS with no CRITICAL, HIGH or MEDIUM substantive finding. This revision records
only the acceptance; no proof, score, aggregation, registry, field, byte, wire-format or
rule changed.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

Proof-of-Relay (PoRelay) defines how CipherOcto overlay gateways cryptographically prove their relay participation for economic validation, trust scoring, and Sybil resistance.

PoRelay provides:

- Cryptographic proof of message forwarding
- Availability attestation via heartbeats
- Bandwidth proof through envelope accounting
- Uptime proof via continuous participation
- Recursive aggregation from local to global proofs
- Trust-scored relay weighting for deterministic routing
- Economic validation for OCTO-B and OCTO-N reward distribution
- Anti-Sybil resistance through stake-gated proof generation

The key innovation: **gateways earn rewards proportional to cryptographically verified relay work, not self-reported claims.** All proofs are verifiable without revealing payload contents.

## Dependencies

**Requires:**

- RFC-0008: deterministic execution classes for every PoRelay operation
- RFC-0850 (Networking): DOT — envelope format, gateway identity
- RFC-0851 (Networking): GDP — gateway discovery, capability advertisement
- RFC-0853 (Networking): OCrypt — signatures, commitments
- RFC-0854 (Networking): DPS — proof substrate abstraction
- RFC-0105 (Numeric): DQA — deterministic quant arithmetic for trust score and reward computation

**Optional:**

- RFC-0630 (Proof Systems): Proof-of-Inference — related proof mechanism
- RFC-0650 (Proof Systems): Proof Aggregation — recursive aggregation primitives
- RFC-0104 (Numeric): DFP — deterministic floating point; NOT used on consensus-critical paths (Class A arithmetic is integer/DQA)
- RFC-0126 (Numeric): DCS — deterministic canonical serialization

## Design Goals

| Goal                       | Target               | Metric                            |
| -------------------------- | -------------------- | --------------------------------- |
| G1: Proof Compactness      | <1KB per relay proof | Serialized proof size             |
| G2: Verification Speed     | <5ms per proof       | Ed25519 + hash verification       |
| G3: Aggregation Efficiency | 1000:1 compression   | Proofs per aggregated proof       |
| G4: Trust Accuracy         | >95% correlation     | Trust score vs actual reliability |
| G5: Sybil Resistance       | >99% detection       | Fake gateway identification       |
| G6: Privacy                | Zero payload leakage | Proofs reveal no message content  |
| G7: Economic Fairness      | Proportional rewards | Reward ∝ verified work            |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can gateways prove relay work without revealing message contents?**

Research confirms feasibility through:

- **Hash commitments** allow proving knowledge of data without revealing it
- **Merkle trees** enable efficient proof of inclusion for relay chains
- **Recursive STARK aggregation** (RFC-0854) compresses thousands of relay proofs into one
- **Heartbeat signatures** provide continuous availability attestation
- **Bandwidth accounting** with signed envelope receipts creates verifiable relay counts

The existing CipherOcto proof stack (RFC-0630 Proof-of-Inference, RFC-0650 Proof Aggregation) provides the cryptographic primitives. PoRelay adapts them for networking relay verification.

### WHY? — Why This Matters

Without PoRelay:

- Gateway rewards require trusted self-reporting — easily gamed
- Trust scoring depends on reputation history — cold-start problem
- Sybil attacks are cheap — spinning up fake gateways costs nothing
- Route selection lacks verifiable quality metrics
- Economic incentives misaligned — gateways rewarded for claiming, not proving

PoRelay creates a **verifiable relay economy** where rewards flow to gateways that provably forward messages correctly.

### Relationship to Existing Proofs

| Proof System           | What It Proves              | Domain      |
| ---------------------- | --------------------------- | ----------- |
| RFC-0630 (PoI)         | AI inference correctness    | Computation |
| RFC-0650 (Aggregation) | Recursive proof composition | Meta-proof  |
| RFC-0860 (PoRelay)     | Message relay correctness   | Networking  |

PoRelay is the networking complement to Proof-of-Inference. Together they cover the two primary resource types in CipherOcto: compute and bandwidth.

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer):** Every actor that
> affects correctness, security, accountability, or consensus MUST be named with a
> stable identifier, a defined authority scope, and a typed lifecycle.

### Role/Authority Coverage Table

| Role                   | Identifier                            | Authority Scope                                                    | Lifecycle                                 | Source/Ref                               |
| ---------------------- | ------------------------------------- | ------------------------------------------------------------------ | ----------------------------------------- | ---------------------------------------- |
| Gateway Node           | RFC-0850 `gateway_id`                 | Relays envelopes; generates anchored proofs; stakes OCTO-B         | Node identity lifecycle                   | RFC-0850 §3.2 Overlay Gateway Node (OGN) |
| Peer Attester          | RFC-0850 `gateway_id`                 | Signs heartbeat receipts; attests peer availability                | Per epoch                                 | §3.2                                     |
| Next-Hop Destination   | RFC-0850 `gateway_id`                 | Signs forwarding receipts; attests receipt of an envelope          | Per envelope                              | §3.1                                     |
| Proof Verifier         | node consuming the PoRelay verifier   | Read-only over signed proofs, receipts and the trust registry      | Accepted replay set per gateway and epoch | §2                                       |
| Aggregator             | node holding a signing key            | Produces `AggregatedRelayProof` at L1–L3                           | Per epoch                                 | RFC-0854                                 |
| Trust Registry Updater | RFC-0850 `gateway_id` set (consensus) | Computes `RelayScore`, decays scores, updates the ordered registry | Per epoch                                 | §6                                       |
| Reward Distributor     | protocol (economic layer)             | Pays OCTO-B/OCTO-N proportional to verified work                   | Per reward epoch                          | §8                                       |
| Stake Manager          | protocol (economic layer)             | Holds stakes; enforces `MINIMUM_STAKE`; executes slashing          | Per stake event                           | §7, §8.2                                 |

**Out-of-scope roles.** Mission sponsors' pricing policy and wallet custody policy are not addressed here; this amendment changes no authority and adds no privileged actor.

## Specification

### 1. System Architecture

```mermaid
flowchart TB
    subgraph Gateway["Gateway Node"]
        HEART[Heartbeat Generator]
        RELAY[Relay Engine]
        PROOF[Proof Generator]
        SCORE[Trust Scorer]
    end

    subgraph Proofs["Proof Types"]
        FP[Forwarding Proof]
        AP[Availability Proof]
        BP[Bandwidth Proof]
        UP[Uptime Proof]
    end

    subgraph Verification["Verification Layer"]
        VERIFY[Proof Verifier]
        AGG[Recursive Aggregator]
        TRUST[Trust Registry]
    end

    subgraph Economics["Economic Layer"]
        REWARD[OCTO-B / OCTO-N Distributor]
        STAKE[Stake Manager]
    end

    HEART --> AP
    RELAY --> FP
    RELAY --> BP
    HEART --> UP

    FP --> PROOF
    AP --> PROOF
    BP --> PROOF
    UP --> PROOF

    PROOF --> VERIFY
    VERIFY --> AGG
    AGG --> TRUST
    TRUST --> SCORE

    SCORE --> REWARD
    STAKE --> REWARD
```

### 2. Determinism Requirements (RFC-0008 Execution Classes)

All PoRelay operations MUST be explicitly mapped to RFC-0008 execution classes:

| Operation                       | Class   | Rationale                                                          |
| ------------------------------- | ------- | ------------------------------------------------------------------ |
| Forwarding proof generation     | Class C | Depends on relay runtime state                                     |
| Availability proof generation   | Class C | Depends on heartbeat timing                                        |
| Bandwidth proof generation      | Class C | Depends on relay I/O                                               |
| Uptime proof generation         | Class C | Depends on continuous operation                                    |
| Forwarding proof verification   | Class A | Ed25519 + hash verification, deterministic                         |
| Availability proof verification | Class A | Signature + Merkle verification, deterministic                     |
| Bandwidth proof verification    | Class A | Signature + Merkle verification, deterministic                     |
| Uptime proof verification       | Class A | Signature + Merkle verification, deterministic                     |
| Trust score computation         | Class A | Composite formula, deterministic arithmetic                        |
| Gateway heartbeat verification  | Class A | Ed25519 + accepted-set replay check, deterministic                 |
| Score decay computation         | Class A | Per-epoch integer decay formula, deterministic                     |
| Stake multiplier computation    | Class A | Integer arithmetic, deterministic                                  |
| Proof archival                  | Class B | Storage operations, configurable timeouts                          |
| Reward distribution             | Class A | Proportional allocation with defined remainder rule, deterministic |

**Critical invariant:** Trust score computation MUST be Class A. All nodes MUST derive identical trust scores from identical proof sets. Use RFC-0105 DQA integer arithmetic for all consensus-critical arithmetic in score computation; RFC-0104 DFP (floating point) MUST NOT be used on consensus paths.

### Lifecycle Requirements

PoRelay introduces stateful actors in the Trust Registry, the verifier replay set and the reward pipeline:

| Actor                | States                                          | Transition trigger                              | Determinism / side effects                                                               |
| -------------------- | ----------------------------------------------- | ----------------------------------------------- | ---------------------------------------------------------------------------------------- |
| Gateway Node         | Unstaked → Staked → Eligible → Slashed → Banned | Stake deposit, proof acceptance, slashing event | Stake events are Class B storage writes; eligibility reads the registry                  |
| Trust Registry entry | Absent → Present → Decayed → Pruned             | Epoch boundary, proof acceptance, decay epoch   | Class A: ordered maps and integer arithmetic yield one state per proof set               |
| Proof record         | Generated → Verified → Aggregated → Archived    | Verification, aggregation, archival             | Verification is Class A; the verifier keeps the accepted replay set; archival is Class B |
| Reward epoch         | Open → Allocated → Paid                         | Epoch boundary                                  | Class A allocation with floor division and deterministic remainder assignment            |

**Recovery semantics:** a failed proof never changes registry state; a missing epoch simply decays the score once. **Time bounds:** the epoch is network-defined and resets replay scope; decay advances one step per inactive epoch (§6).

### 3. Proof Types

**Merkle construction and witness (shared by all roots in this section).** Leaves are sorted lexicographically; an internal node is `BLAKE3-256("ocrelay:merkle:node" || left || right)`; an unpaired leaf is promoted unchanged; an empty tree has the 32-zero-byte root. The verifier is given the witness (with the proof, or fetched from the proof store by commitment): the leaf records plus the underlying signed objects — for availability, the heartbeat leaf records `(heartbeat_hash, peer_id, peer_signature)`, each `GatewayHeartbeat` body (hash-checked against `heartbeat_hash`) and the peer public keys resolved from `peer_id`; for bandwidth, each leaf plus the destination receipt bytes and the receipt-preimage fields; for uptime, each `AvailabilityProof` body (hash-checked against its commit leaf) together with that proof's complete §3.2 witness (its heartbeat leaf records, heartbeat bodies and peer public keys). The verifier recomputes every hash and root, checks each object's `gateway_id`, window and receipt preimage fields against the proof, verifies every outer proof signature against the gateway identity named by the proof, every heartbeat signature against its gateway identity, every peer receipt signature against its peer identity and every destination receipt signature against the leaf's destination identity, and recomputes every derived count; a mismatch, invalid signature or duplicate leaf is a refusal. Leaves in a window MUST be distinct: a duplicate leaf, `(heartbeat_hash)`, `(envelope_hash, destination_receipt)` or window is rejected as `ReplayDetected`.

#### 3.1 Forwarding Proof

Proves that a gateway correctly forwarded an envelope to the next hop. A proof is valid only when it is **anchored to the next hop's receipt**: the destination signs a receipt over the envelope hash and the forwarding fields, and the forwarding proof carries that receipt. A self-signed forwarding claim with no destination receipt is not a valid proof and earns no reward.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct ForwardingProof {
    /// Gateway that performed the relay
    relay_gateway: [u8; 32],
    /// BLAKE3-256 of the forwarded envelope (NOT the payload)
    envelope_hash: [u8; 32],
    /// Next-hop gateway identity
    destination: [u8; 32],
    /// Envelope source identity (RFC-0850 gateway identity)
    source_peer: [u8; 32],
    /// Canonical envelope byte length
    byte_count: u64,
    /// Epoch of the forwarding action (replay scope)
    epoch: u64,
    /// Timestamp of forwarding (logical, per RFC-0850)
    logical_timestamp: u64,
    /// Sequence number (monotonic per gateway)
    sequence: u64,
    /// BLAKE3-256("ocrelay:forward:commit" || destination || epoch_be || logical_timestamp_be || sequence_be)
    commitment: [u8; 32],
    /// Ed25519 receipt by `destination` over
    /// BLAKE3-256("ocrelay:forward:receipt" || envelope_hash || relay_gateway ||
    ///             byte_count_be || source_peer || epoch_be || logical_timestamp_be || sequence_be)
    destination_receipt: [u8; 64],
    /// Ed25519 signature by `relay_gateway` over
    /// BLAKE3-256("ocrelay:forward:proof" || canonical_bytes(all fields preceding signature))
    signature: [u8; 64],
}
```

**Canonical encoding.** Every integer field is big-endian fixed width (`u64` = 8 bytes). Hash and signature preimages are domain-separated by the quoted ASCII tag, and fields are concatenated in struct order; this follows RFC-0126 DCS (no bare concatenation of differently typed values without the domain tag).

The destination receipt preimage binds the envelope's canonical byte length and source identity, so neither `byte_count` nor `source_peer` can be chosen independently of the receipt. The proof signature covers every field preceding `signature`, including `destination_receipt`.

**Generation Algorithm:**

```text
1. Receive envelope E from the upstream source gateway
2. Compute envelope_hash = BLAKE3-256(canonical_bytes(E))
3. Select next-hop destination D (per RFC-0856 deterministic route selection)
4. Forward envelope to D; D checks the canonical envelope length and source identity and returns
   destination_receipt = Ed25519_sign(BLAKE3-256("ocrelay:forward:receipt" || envelope_hash ||
                         relay_gateway || byte_count_be || source_peer || epoch_be ||
                         logical_timestamp_be || sequence_be), D_private_key)
5. Compute commitment = BLAKE3-256("ocrelay:forward:commit" || D || epoch_be || logical_timestamp_be || sequence_be)
6. Sign: signature = Ed25519_sign(BLAKE3-256("ocrelay:forward:proof" || canonical_bytes(all fields
   preceding signature)), relay_private_key)
7. Store ForwardingProof locally for aggregation only after step 4 succeeds
```

**Verification Algorithm:**

```text
1. Parse ForwardingProof P
2. Resolve the Ed25519 public keys of P.relay_gateway and P.destination from their RFC-0850 gateway identities; reject if either cannot be resolved
3. Verify P.destination_receipt as an Ed25519 signature by P.destination over the receipt preimage; reject if absent or invalid (InvalidAnchor)
4. Verify P.signature as an Ed25519 signature by P.relay_gateway over the proof preimage; reject as InvalidSignature if it fails
5. Recompute commitment and compare with P.commitment
6. Verify P.epoch is the current epoch or the immediately preceding epoch and that (P.epoch, P.sequence) is not in the accepted set; reject a duplicate as ReplayDetected
7. Verify P.logical_timestamp lies in the epoch span [P.epoch * EPOCH_seconds, (P.epoch + 1) * EPOCH_seconds)
8. If all checks pass: proof is VALID; otherwise REFUSED and earns no reward
```

Verifier replay state is per gateway and per epoch: the accepted `(epoch, sequence)` set for the current and immediately preceding epoch. Verification checks membership only, so proofs arriving or verified out of order accept the same set and a duplicate is `ReplayDetected`; a proof from the immediately preceding epoch is not rejected by a later epoch's higher sequence.

**Privacy Property:** The proof reveals `envelope_hash` (a hash, not the envelope itself), `destination` and `source_peer` (gateway IDs), and `byte_count` (envelope length, not payload content). Message contents are never exposed.

#### 3.2 Availability Proof

Proves that a gateway was online and attested by peers during a time window. Heartbeats are self-signed, so they are not accepted on their own: the `heartbeat_root` commits to peer-attested heartbeat receipts, and `heartbeat_count`/`peer_diversity` MUST be recomputed from those verified leaves.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct AvailabilityProof {
    /// Gateway being attested
    gateway_id: [u8; 32],
    /// Time window start (logical seconds, per RFC-0850)
    window_start: u64,
    /// Time window end (logical seconds, per RFC-0850)
    window_end: u64,
    /// Number of peer-attested heartbeats in this window
    heartbeat_count: u32,
    /// Merkle root of peer-attested heartbeat leaves
    /// (heartbeat_hash, peer_id, peer_signature)
    heartbeat_root: [u8; 32],
    /// Number of distinct peers in verified heartbeat leaves
    peer_diversity: u16,
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:availability:proof" || canonical_bytes(all fields preceding signature))
    signature: [u8; 64],
}
```

**Heartbeat Structure:**

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct GatewayHeartbeat {
    /// Gateway sending the heartbeat
    gateway_id: [u8; 32],
    /// Epoch of this heartbeat (replay scope)
    epoch: u64,
    /// Monotonically increasing sequence
    sequence: u64,
    /// Number of active relay routes
    active_routes: u32,
    /// Load class (0-255, where 0 = idle, 255 = saturated)
    load_class: u8,
    /// Uptime class (0-255, where 0 = just started, 255 = maximum uptime)
    uptime_class: u8,
    /// Logical timestamp (logical seconds, per RFC-0850)
    logical_timestamp: u64,
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:heartbeat" || canonical_bytes(all fields preceding signature))
    signature: [u8; 64],
}
```

**Heartbeat Generation:**

```text
Every HEARTBEAT_INTERVAL (network-configured, default 30 logical seconds):
1. Collect current metrics (active_routes, load_class, uptime_class, epoch)
2. Increment sequence (strictly monotonic)
3. Set logical_timestamp from the overlay sequence model
4. Sign: signature = Ed25519_sign(BLAKE3-256("ocrelay:heartbeat" || canonical_bytes(all fields preceding signature)), private_key)
5. Broadcast to connected peers
6. Each peer returns peer_signature = Ed25519_sign(BLAKE3-256("ocrelay:heartbeat:receipt" ||
   heartbeat_hash || peer_id), peer_key); store the leaf
   (heartbeat_hash, peer_id, peer_signature) in the local Merkle tree

heartbeat_hash = BLAKE3-256("ocrelay:heartbeat:hash" || canonical_bytes(heartbeat))
availability_leaf = BLAKE3-256("ocrelay:availability:leaf" || heartbeat_hash || peer_id || peer_signature)
```

**Availability Score:**

```text
availability_score = 0                                           if window_end <= window_start or expected == 0
availability_score = min(heartbeat_count * 1000 / expected, 1000) otherwise
expected_heartbeat_count = (window_end - window_start) / HEARTBEAT_INTERVAL
```

Integer floor division; window fields are logical seconds. A GatewayHeartbeat is accepted at most once per `(gateway_id, epoch, sequence)`: the verifier keeps the accepted `(gateway_id, epoch, sequence)` heartbeat set and rejects a duplicate as `ReplayDetected`. Membership alone decides replay, so windows of an epoch may be verified in any order; witness leaves are sorted by leaf hash, not chronologically, and a later window does not reject an earlier window's heartbeats. Verification verifies the proof's Ed25519 `signature` (by `gateway_id`) over the `ocrelay:availability:proof` preimage, recomputes `heartbeat_root` from the supplied witness (leaf records plus the heartbeat bodies) using the shared Merkle construction, requires every leaf to carry a valid peer signature and a heartbeat timestamp inside `[window_start, window_end)`, requires leaves to be distinct per `heartbeat_hash`, and recomputes `heartbeat_count` and `peer_diversity` from the verified leaves. Availability windows use the fixed grid `[k * WINDOW_SECONDS, (k+1) * WINDOW_SECONDS)` from §3.4, so `window_start` is a multiple of `WINDOW_SECONDS` and `window_end - window_start = WINDOW_SECONDS`; an off-grid or differently sized window is refused. With disjoint grid windows a heartbeat with a fixed timestamp can lie in at most one accepted window. An AvailabilityProof is accepted at most once per `(gateway_id, window_start, window_end)`; a duplicate is `ReplayDetected`. A proof whose grid window does not lie wholly inside the current epoch or the immediately preceding epoch is refused as `InvalidEpoch`. A gateway with `availability_score >= 950` (basis points) is considered "highly available."

#### 3.3 Bandwidth Proof

Proves the volume of data a gateway relayed during a time window. The Merkle leaves are anchored to per-envelope destination receipts, and the diversity fields are derived from verified leaves rather than from self-chosen counters.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct BandwidthProof {
    /// Gateway being attested
    gateway_id: [u8; 32],
    /// Time window (logical seconds)
    window_start: u64,
    window_end: u64,
    /// Number of envelopes relayed
    envelope_count: u64,
    /// Total bytes relayed (sum of canonical envelope sizes)
    bytes_relayed: u64,
    /// Number of distinct source peers in verified leaves
    source_diversity: u32,
    /// Number of distinct destinations in verified leaves
    destination_diversity: u32,
    /// Merkle root of canonical anchored leaf records
    /// (envelope_hash, byte_count, source_peer, destination, destination_receipt_hash)
    relay_merkle_root: [u8; 32],
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:bandwidth:proof" || canonical_bytes(all fields preceding signature))
    signature: [u8; 64],
}
```

**Bandwidth Accounting:**

```text
For each envelope E relayed:
1. Compute envelope_hash = BLAKE3-256(canonical_bytes(E))
2. Record (envelope_hash, byte_count, source_peer, destination,
   destination_receipt_hash = BLAKE3-256("ocrelay:bw:receipt" || destination_receipt));
   byte_count is the canonical envelope byte length and source_peer is the envelope
   source identity, both covered by the destination receipt
3. Compute leaf = BLAKE3-256("ocrelay:bw:leaf" || envelope_hash || byte_count_be ||
                   source_peer || destination || destination_receipt_hash)
   and add leaf to the window Merkle tree

At window end:
4. Sort leaves lexicographically and compute relay_merkle_root using the shared Merkle construction
5. Compute source_diversity = |distinct source_peers in verified leaves|
6. Compute destination_diversity = |distinct destinations in verified leaves|
7. Sign bandwidth proof with the domain tag above
```

A `BandwidthProof` is valid only when every leaf is anchored to a valid destination receipt; aggregation proves the same condition per leaf in the STARK circuit (§5.3). Each leaf's `destination_receipt` is the §3.1 receipt over `(envelope_hash, relay_gateway, byte_count, source_peer, epoch, logical_timestamp, sequence)`; the verifier requires `relay_gateway == gateway_id`, resolves the leaf's `destination` public key per §3.1 step 2, verifies the receipt signature with that key, and checks that the receipt binds the same `envelope_hash`, `byte_count` and `source_peer` as the leaf. Bandwidth windows use the fixed grid `[k * WINDOW_SECONDS, (k+1) * WINDOW_SECONDS)` (the same `WINDOW_SECONDS` as §3.4); a proof's window MUST be one grid window, and every leaf's receipt `logical_timestamp` MUST lie in `[window_start, window_end)`. A receipt timestamp outside the window is refused, and because grid windows are disjoint an anchored leaf cannot be counted in two bandwidth proofs. Verification also verifies the proof's Ed25519 `signature` (by `gateway_id`) over the `ocrelay:bandwidth:proof` preimage. The verifier recomputes `relay_merkle_root` from the supplied witness (leaf records plus the destination receipt bytes and the receipt-preimage fields), recomputes each `destination_receipt_hash` and verifies the destination receipt signature and its preimage, requires leaves to be distinct per `(envelope_hash, destination_receipt)`, recomputes `envelope_count` and `bytes_relayed` from the verified leaves, rejects any proof whose fields disagree with the leaves, and accepts at most one BandwidthProof per `(gateway_id, window_start, window_end)`. A proof whose grid window does not lie wholly inside the current epoch or the immediately preceding epoch is refused as `InvalidEpoch`. An implementation that computes the root over `(envelope_hash, byte_count)` pairs without the anchoring fields is non-conformant.

#### 3.4 Uptime Proof

Proves continuous gateway operation over an extended period.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct UptimeProof {
    /// Gateway being attested
    gateway_id: [u8; 32],
    /// Start of uptime period (epoch)
    start_epoch: u64,
    /// Current epoch (end of attested period)
    current_epoch: u64,
    /// Number of availability windows with availability_score >= 950
    compliant_windows: u32,
    /// Total number of windows in period
    total_windows: u32,
    /// Merkle root of valid AvailabilityProof commitments
    availability_root: [u8; 32],
    /// Ed25519 signature over
    /// BLAKE3-256("ocrelay:uptime:proof" || canonical_bytes(all fields preceding signature))
    signature: [u8; 64],
}
```

**Uptime Score:**

```text
uptime_score = 0                                          if total_windows == 0
uptime_score = min(compliant_windows * 1000 / total_windows, 1000) otherwise
```

Integer floor division, clamped to 0–1000. A proof with `start_epoch > current_epoch` is refused as `InvalidEpoch`. Availability windows use a fixed grid: `WINDOW_SECONDS` is a network parameter that divides `EPOCH_seconds`, is at least 3600 and a multiple of 3600, and window `k` is `[k * WINDOW_SECONDS, (k+1) * WINDOW_SECONDS)`. Epoch `E` spans `[E * EPOCH_seconds, (E + 1) * EPOCH_seconds)` in logical seconds. For `[start_epoch, current_epoch]`, the expected window count is `(current_epoch - start_epoch + 1) * (EPOCH_seconds / WINDOW_SECONDS)`. `availability_root` commits to exactly one leaf per expected window (leaf = `BLAKE3-256("ocrelay:availability:commit" || canonical_bytes(AvailabilityProof))`, shared Merkle construction). `total_windows` MUST equal that expected count and the number of leaves; the leaf set MUST cover the span contiguously with no duplicates; non-compliant windows MUST be included as leaves with their verified score below 950; `compliant_windows` counts only verified leaves with `availability_score >= 950`. Verification verifies the proof's Ed25519 `signature` (by `gateway_id`) over the `ocrelay:uptime:proof` preimage, recomputes the root and leaf count, checks contiguous span coverage, recomputes `total_windows` and `compliant_windows` from `AvailabilityProof` bodies whose complete §3.2 peer-attestation witness verifies (every heartbeat leaf carries a valid peer signature and every `availability_score` is recomputed before it is counted as compliant); this re-verification checks signatures, hashes and counts without inserting into the live heartbeat accepted set, so an already-accepted window verifies in any order, and any mismatch or omission is rejected. An UptimeProof is accepted at most once per `(gateway_id, start_epoch, current_epoch)`, and accepted spans MUST be disjoint per gateway: the verifier records accepted `(gateway_id, window_start, window_end)` availability windows and refuses any leaf window already accepted in an earlier UptimeProof as `ReplayDetected`. A proof whose `current_epoch` is not the current epoch or the immediately preceding epoch is refused as `InvalidEpoch`.

### 4. Relay Score Model

The RelayScore combines all proof types into a single trust metric.

```rust
#[derive(Clone, Debug)]
#[repr(C)]
struct RelayScore {
    /// Gateway being scored
    gateway_id: [u8; 32],
    /// Computation epoch
    epoch: u64,
    /// Forwarding score (0-1000)
    forwarding_score: u16,
    /// Availability score (0-1000)
    availability_score: u16,
    /// Bandwidth score (0-1000)
    bandwidth_score: u16,
    /// Uptime score (0-1000)
    uptime_score: u16,
    /// Diversity bonus (0-500)
    diversity_bonus: u16,
    /// Stake multiplier (1000 = 1.0x, 10000 = 10.0x maximum)
    stake_multiplier: u32,
    /// Composite score (computed and stored)
    /// composite = (forwarding * 300 + availability * 250 + bandwidth * 200 + uptime * 150 + diversity * 100) * stake_multiplier / 1000
    composite: u64,
}
```

**Component score derivation.** Every component is integer-only (Class A), floor-divided, and clamped to its declared range. `availability_score` uses the §3.2 formula and `uptime_score` the §3.4 formula. The remaining components are:

```text
forwarding_score = min(anchored_forwarding_proofs * 1000 / TARGET_ENVELOPES_PER_EPOCH, 1000)
bandwidth_score  = min(bytes_relayed * 1000 / TARGET_BYTES_PER_EPOCH, 1000)
diversity_bonus  = min(min(source_diversity, destination_diversity, peer_diversity) * 100, 500)
```

Only verified, anchored proofs contribute; `TARGET_ENVELOPES_PER_EPOCH` and `TARGET_BYTES_PER_EPOCH` are network parameters and MUST be greater than zero (a zero target is invalid configuration and rejects scoring).

**Score Weights (fixed protocol constants):**

| Weight            | Value (basis points) | Rationale                         |
| ----------------- | -------------------- | --------------------------------- |
| WF (forwarding)   | 300                  | Core relay function               |
| WA (availability) | 250                  | Must be online to relay           |
| WB (bandwidth)    | 200                  | Volume of useful work             |
| WU (uptime)       | 150                  | Long-term reliability             |
| WD (diversity)    | 100                  | Anti-Sybil, anti-eclipse          |
| **Total**         | **1000**             | Integer-only arithmetic (Class A) |

The weights are fixed protocol constants (300/250/200/150/100); the composite formula and the test vector use these values. Changing them is a new version of the score contract, not a runtime configuration knob.

**Composite Score Calculation:**

```text
raw_score = forwarding_score * 300
          + availability_score * 250
          + bandwidth_score * 200
          + uptime_score * 150
          + diversity_bonus * 100

composite = raw_score * stake_multiplier / 1000
```

For the worked example in §Test Vectors the composite evaluates to 1188750.

All weights are integer basis points (total=1000). No floating-point arithmetic (RFC-0008 Class A); arithmetic is RFC-0105 DQA integer arithmetic.

**Stake Multiplier:**

```text
stake_multiplier = 1000 + min(staked_OCTO_B / STAKE_UNIT, MAX_STAKE_BOOST)
```

`STAKE_UNIT` is a network parameter (greater than zero); `MAX_STAKE_BOOST` is bounded so the multiplier never exceeds `MAX_STAKE_MULTIPLIER = 10000` (10.0x). This ensures staking provides bounded benefit — sufficient to incentivize commitment, insufficient to allow wealth alone to dominate routing.

**Protocol constants and parameter bounds:**

| Constant                     | Value / bound                                                         | Meaning                                     |
| ---------------------------- | --------------------------------------------------------------------- | ------------------------------------------- |
| `HEARTBEAT_INTERVAL`         | default 30 logical seconds, > 0                                       | Heartbeat period (§3.2)                     |
| `EPOCH`                      | network-defined                                                       | Score and decay epoch                       |
| `EPOCH_seconds`              | network parameter, > 0                                                | Logical seconds per epoch                   |
| `WINDOW_SECONDS`             | network parameter, divides `EPOCH_seconds`, multiple of 3600, >= 3600 | Availability and bandwidth window grid      |
| `MINIMUM_STAKE`              | 1000 OCTO-B                                                           | Minimum stake for reward eligibility (§7.1) |
| `MIN_SOURCE_DIVERSITY`       | 2                                                                     | Minimum distinct sources (§7.2)             |
| `MIN_DEST_DIVERSITY`         | 2                                                                     | Minimum distinct destinations (§7.2)        |
| `MIN_PEER_DIVERSITY`         | 3                                                                     | Minimum distinct peers (§7.2)               |
| `STAKE_UNIT`                 | network parameter, > 0                                                | OCTO-B per boost step                       |
| `MAX_STAKE_BOOST`            | network parameter, <= 9000                                            | Maximum multiplier boost                    |
| `TARGET_ENVELOPES_PER_EPOCH` | network parameter, > 0                                                | Forwarding score normalizer                 |
| `TARGET_BYTES_PER_EPOCH`     | network parameter, > 0                                                | Bandwidth score normalizer                  |

### 5. Recursive Proof Aggregation

Individual relay proofs are expensive to verify at scale. PoRelay uses recursive aggregation (per RFC-0854 DPS) to compress proofs.

#### 5.1 Aggregation Hierarchy

```mermaid
flowchart BT
    L0["Level 0: Individual per-type proofs (forwarding, availability, bandwidth, uptime)"] -->|aggregate per gateway per epoch| L1["Level 1: Gateway-epoch proof aggregate"]
    L1 -->|aggregate per region| L2["Level 2: Regional proofs (per-region per-epoch)"]
    L2 -->|aggregate globally| L3["Level 3: Global relay proof (per-epoch)"]
```

#### 5.2 Aggregation Structure

```rust
#[derive(Clone, Debug)]
struct AggregatedRelayProof {
    /// Aggregation level (0 = leaf, 3 = global)
    level: u8,
    /// Epoch this aggregation covers; L1 child membership is checked per §5.3
    epoch: u64,
    /// Scope identifier (gateway_id for L1, region_id for L2, network_id for L3)
    scope: [u8; 32],
    /// Number of individual proofs aggregated
    proof_count: u32,
    /// Aggregate metrics
    total_envelopes: u64,
    total_bytes: u64,
    average_availability: u16,
    /// Flat domain-separated commitment over sorted child proofs (not a §3 Merkle tree)
    children_root: [u8; 32],
    /// STARK proof (via RFC-0854 DPS) proving all children are valid
    proof_blob: Vec<u8>,
    /// Ed25519 signature by aggregator
    signature: [u8; 64],
}
```

#### 5.3 Aggregation Algorithm

```text
Input: Set of child proofs {P1, P2, ..., Pn} at level L

1. Verify each child proof individually. L1 inputs are the gateway's anchored
   per-type proofs for one epoch E, with per-type membership and sort keys:
   - ForwardingProof: gateway = relay_gateway, member when epoch == E,
     sort key (1, relay_gateway, epoch, logical_timestamp, commitment(P))
   - AvailabilityProof: gateway = gateway_id, member when its window lies in
     [E * EPOCH_seconds, (E+1) * EPOCH_seconds),
     sort key (2, gateway_id, window_start, window_end, commitment(P))
   - BandwidthProof: gateway = gateway_id, member when its window lies in the
     epoch range, sort key (3, gateway_id, window_start, window_end, commitment(P))
   - UptimeProof: gateway = gateway_id, member when start_epoch <= E <= current_epoch,
     sort key (4, gateway_id, start_epoch, current_epoch, commitment(P))
   L2/L3 inputs are AggregatedRelayProof at level L-1.
2. Sort children and compute children_root:
   - L1 inputs sort by their per-type sort key above (type tag first); L2/L3
     inputs sort by (level, epoch, scope, commitment(P))
   - commitment(P) = BLAKE3-256("ocrelay:agg:child" || canonical_bytes(P)); this is
     the aggregate child hash used in the sort keys above, not the
     `commitment` field of ForwardingProof. Here canonical_bytes(P) covers
     every field of P preceding `signature` (including carried child proof
     bytes); the signature field is excluded
   - children_root = BLAKE3-256("ocrelay:agg:children" ||
                   commitment(P1) || ... || commitment(Pn))
     This is a flat domain-separated hash over the sorted child commitments,
     NOT the §3 Merkle construction; no internal nodes are created
3. Compute aggregate metrics and proof_count:
   - proof_count = n (the number of inputs) for an L1 aggregate; for L2/L3
     proof_count = sum(child.proof_count)
   - L1: total_envelopes = sum over verified BandwidthProof children of envelope_count;
         total_bytes = sum over verified BandwidthProof children of bytes_relayed;
         average_availability = mean over verified AvailabilityProof children of
         availability_score (round half up, clamped to 0-1000; 0 if none).
         ForwardingProof and UptimeProof children contribute validity only, not metrics.
   - L2/L3: total_envelopes = sum(child.total_envelopes)
            total_bytes = sum(child.total_bytes)
            average_availability = (sum(child.average_availability) + n / 2) / n
            (round half up, clamped to 0-1000; 0 if n == 0)
   - Aggregation levels MUST NOT mix inputs from different levels: an L1
     aggregate combines only proofs of the four per-type proof types for one
     gateway and one epoch, and an L2/L3 aggregate combines only
     AggregatedRelayProof children at level L-1
4. Generate STARK proof:
   - Public inputs: children_root, aggregate_metrics
   - Private witness: individual child proofs
   - Circuit: "all children are valid AND every leaf proof is anchored to a
     destination receipt or peer attestation AND L1 windows lie in the aggregate
     epoch AND metrics are correctly aggregated"
5. Sign canonical fields with Ed25519 using domain tag "ocrelay:agg:proof"
```

**Verification:** O(1) regardless of `proof_count` — verifier checks the STARK proof and signature, not individual children.

### 6. Trust Registry

The Trust Registry maintains composite scores for all known gateways. Ordered maps are normative: iteration, serialization and state roots MUST be deterministic (RFC-0008 Class A).

```rust
struct TrustRegistry {
    /// Ordered map of gateway_id -> current RelayScore
    scores: BTreeMap<[u8; 32], RelayScore>,
    /// Ordered map of gateway_id -> stake amount (OCTO-B)
    stakes: BTreeMap<[u8; 32], u64>,
    /// Ordered map of gateway_id -> epoch of the last accepted proof
    last_proof_epoch: BTreeMap<[u8; 32], u64>,
    /// Ordered score history per gateway, bounded by history_depth
    history: BTreeMap<[u8; 32], Vec<RelayScore>>,
    /// Current epoch
    current_epoch: u64,
    /// Score history depth (number of epochs retained)
    history_depth: u32,
}
```

**Registry Update Cycle:**

```text
Every EPOCH (network-configured):
1. Collect all anchored ForwardingProofs, peer-attested AvailabilityProofs,
   anchored BandwidthProofs and anchored UptimeProofs
2. Verify each proof (unanchored proofs are refused and earn no reward)
3. Compute RelayScore per gateway
4. Update TrustRegistry (scores, history, last_proof_epoch)
5. Publish aggregated scores via GDP (RFC-0851) capability advertisement
```

**Score Decay:**

Scores decay over time to prevent stale reputation. The decay is applied one epoch at a time with integer floor division; it is NOT a single-round power formula:

```text
epochs_since_last_proof = current_epoch - last_proof_epoch   (0 if proof in current epoch)
for each inactive epoch:
    score = score * 950 / 1000      (floor division; saturating arithmetic)
```

Integer-only decay computation (RFC-0008 Class A). Each epoch retains 95% of the score, rounded down, so the per-epoch sequence is the normative rule and differs from evaluating `score * 950^n / 1000^n` with one final floor. After 60 inactive epochs about 4.6% of the initial score remains; a gateway that stops providing proofs gradually loses trust score. Decay never increases a score and a score never underflows below zero.

### 7. Anti-Sybil Mechanisms

#### 7.1 Stake-Gated Proof Generation

Proofs are only economically valuable if the gateway has staked at least `MINIMUM_STAKE` (1000 OCTO-B) and the proof is anchored:

```text
reward = 0            if staked_amount < MINIMUM_STAKE
reward = base_reward  otherwise
```

A gateway with zero stake generates proofs that verify but earn no rewards; unanchored proofs are refused before this formula is reached. Eligibility is binary at `MINIMUM_STAKE`: there is no partial ramp between 0 and `MINIMUM_STAKE`.

#### 7.2 Diversity Constraints

Sybil detection via diversity analysis over **verified leaf data**, not self-reported counters:

```text
If source_diversity < MIN_SOURCE_DIVERSITY:      (default 2)
    flag as potential Sybil (receiving from single source)

If destination_diversity < MIN_DEST_DIVERSITY:   (default 2)
    flag as potential Sybil (forwarding to single destination)

If peer_diversity < MIN_PEER_DIVERSITY:          (default 3)
    flag as potential Sybil (connected to few peers)
```

`source_diversity`, `destination_diversity` and `peer_diversity` are recomputed from anchored leaves and peer-attested heartbeat leaves; a signed counter that disagrees with the verified leaves is ignored.

#### 7.3 Stake-Proportional Routing

Route selection (RFC-0856 §9.1) reads `RelayScore.composite` (§4) as its trust input; RFC-0856 does not read `TrustScore.proof_of_relay`. `proof_of_relay` remains the count of verified, anchored proof attestations accepted for the gateway in the current epoch (each accepted forwarding, availability, bandwidth or uptime proof counts once), published in the GDP advertisement (§10) as a capped discovery **count**. `RelayScore.composite` is bounded by DRS at `9_500_000` (950,000 raw × 10,000 maximum stake multiplier / 1,000) and normalized to `0..=1_000_000` by RFC-0856 §9.1; §4 of this document is the single home for constructing `composite`. A document or implementation MUST NOT claim RFC-0856 weights gateways by `proof_of_relay`.

The stake multiplier `1000 + min(staked / STAKE_UNIT, MAX_STAKE_BOOST)` is additive per gateway: splitting stake `S` across `N` gateways yields `N * 1000 + sum(min terms)`, which is greater than one gateway's `1000 + min(S / STAKE_UNIT, MAX_STAKE_BOOST)`. Splitting is therefore **not** penalised by the stake multiplier itself. PoRelay's Sybil resistance rests on the per-identity `MINIMUM_STAKE`, anchored diversity constraints, score decay, and the bounded multiplier; aggregating stake across a controller's identities is future work (F7).

### 8. Economic Integration

#### 8.1 Reward Distribution

| Proof Type               | Token  | Reward Formula                                               |
| ------------------------ | ------ | ------------------------------------------------------------ |
| Forwarding Proof         | OCTO-B | `envelope_count * OCTO_B_PER_ENVELOPE`                       |
| Availability Proof       | OCTO-N | `uptime_hours * OCTO_N_PER_HOUR * availability_score / 1000` |
| Bandwidth Proof          | OCTO-B | `bytes_relayed * OCTO_B_PER_BYTE`                            |
| Uptime Proof             | OCTO-N | `compliant_windows * OCTO_N_PER_WINDOW`                      |
| Proof Archival           | OCTO-S | Long-term storage of proof history for audit and replay      |
| Aggregated Proof Storage | OCTO-S | Storage of recursive aggregation artifacts                   |

In the formulas above, `envelope_count` is the number of verified, anchored `ForwardingProof`s; `bytes_relayed` is from the verified anchored `BandwidthProof`; `uptime_hours` is the availability window duration in hours (`(window_end - window_start) / 3600`, floor division over logical seconds); `availability_score` is the §3.2 score of the verified proof. Unanchored or unverified proofs contribute zero. Each availability window and each compliant-window leaf is rewarded at most once; the §3.4 disjoint-span rule prevents paying the same window in two UptimeProofs.

#### 8.2 Penalty Conditions

| Condition                         | Penalty                                  |
| --------------------------------- | ---------------------------------------- |
| Invalid proof submitted           | Stake slashing (10%)                     |
| Proof replay attempt              | Stake slashing (25%)                     |
| Consensus violation detected      | Stake slashing (50%) + gateway ban       |
| Sustained low availability (<50%) | Reward reduction proportional to deficit |

Integer form for the sustained-low-availability row: `multiplier = min(availability_score * 2, 1000)` and `reward = reward * multiplier / 1000` (floor division; the multiplier is clamped to 0–1000). When `availability_score < 500`, `multiplier = availability_score * 2`; at `availability_score >= 500`, `multiplier = 1000` and no reduction applies.

#### 8.3 Economic Flow

```mermaid
flowchart TD
    M["Mission pays OCTO-B for relay bandwidth"] --> A["Per-gateway rewards from the §8.1 linear formulas over verified, anchored forwarding and bandwidth work (envelope_count, bytes_relayed)"]
    A --> B["RelayScore composite does not enter the linear OCTO-B formulas; shares use verified envelope_count and bytes_relayed only"]
    B --> C["Per-gateway shares floor-divided; integer remainder to the eligible gateway with the lexicographically smallest gateway_id (Class A)"]
    N["Network pays OCTO-N for gateway uptime"] --> U["Uptime hours and availability score of verified availability proofs weight the share"]
    U --> V["Uptime proof required for eligibility"]
```

### 9. Error Types

The wire discriminants below are normative; variant payloads are diagnostic fields carried by the error record.

```rust
#[repr(u16)]
enum PoRelayError {
    /// Proof signature verification failed
    InvalidSignature = 0x0001,
    /// Proof epoch is stale or future
    InvalidEpoch = 0x0002,
    /// Gateway not found in trust registry
    GatewayNotFound = 0x0003,
    /// Proof replay detected
    ReplayDetected = 0x0004,
    /// Insufficient stake for proof generation
    InsufficientStake = 0x0005,
    /// Diversity constraint violation
    DiversityViolation = 0x0006,
    /// Slashing threshold exceeded
    SlashingTriggered { reason: String } = 0x0007,
    /// Required external anchor (destination receipt or peer attestation) absent or its signature fails verification
    InvalidAnchor = 0x0008,
}
```

### Error Handling

| Condition                                                 | Error                | Recovery                                                                                                   |
| --------------------------------------------------------- | -------------------- | ---------------------------------------------------------------------------------------------------------- |
| Proof signature fails                                     | `InvalidSignature`   | Refuse the proof; no reward; a forged or malformed proof counts toward the §8.2 invalid-proof penalty      |
| Proof epoch stale or future                               | `InvalidEpoch`       | Refuse; the gateway resubmits in the current epoch                                                         |
| Gateway absent from the trust registry                    | `GatewayNotFound`    | Refuse; gateway must register and stake                                                                    |
| Sequence or epoch replay                                  | `ReplayDetected`     | Refuse; apply the §8.2 replay penalty                                                                      |
| Stake below `MINIMUM_STAKE`                               | `InsufficientStake`  | Refuse reward eligibility; proof may still verify for non-reward use                                       |
| Diversity below a minimum                                 | `DiversityViolation` | Flag the gateway; refuse reward eligibility until corrected                                                |
| Destination receipt or peer attestation absent or invalid | `InvalidAnchor`      | Refuse the proof; no reward; aggregation MUST also reject it; counts toward the §8.2 invalid-proof penalty |
| Slashing condition met                                    | `SlashingTriggered`  | Execute the §8.2 slash deterministically and record the reason                                             |

### 10. Integration with DOT

PoRelay integrates with RFC-0850 (DOT) as follows:

- **ForwardingProof** is generated per `DeterministicEnvelope` relay
- **GatewayHeartbeat** is a DOT `MessageType::Heartbeat` envelope
- **BandwidthProof** accounts DOT canonical envelope sizes
- **PoRelay attestations** supply `RelayScore.composite` (§4) to RFC-0856 §9.1 route selection; `TrustScore.proof_of_relay` is published for discovery and is not a DRS input

Gateways include proof commitments in their GDP advertisements (RFC-0851):

```rust
// Extends GatewayAdvertisement from RFC-0851
struct GatewayAdvertisementWithPoR {
    // ... existing fields from RFC-0851 ...
    /// Current relay score (composite, §4) for discovery; RFC-0856 §9.1 reads the epoch trust state, not this field
    relay_score: u64,
    /// Capped proof-of-relay attestation count for discovery; not a DRS input
    proof_of_relay: u64,
    /// Proof commitment: §3 Merkle root over every proof accepted for the
    /// gateway in the current epoch, using §5.3 commitment(P) leaves sorted
    /// lexicographically
    proof_commitment: [u8; 32],
    /// Stake amount (OCTO-B)
    staked_octo_b: u64,
}
```

## Performance Targets

| Metric                        | Target               | Measurement                    |
| ----------------------------- | -------------------- | ------------------------------ |
| Forwarding proof generation   | <1ms                 | Per envelope relay             |
| Forwarding proof verification | <2ms                 | Ed25519 + hash check           |
| Heartbeat generation          | <0.5ms               | Per heartbeat                  |
| Availability proof generation | <10ms                | Per window                     |
| Bandwidth proof generation    | <10ms                | Per window                     |
| Uptime proof generation       | <50ms                | Per epoch                      |
| Aggregated proof verification | <5ms                 | O(1) regardless of child count |
| Trust score computation       | <1ms                 | Per gateway per epoch          |
| Proof storage overhead        | <100KB/gateway/epoch | All proof types combined       |

## Implicit Assumptions Audit

| Assumption                                                                   | Where relied upon | Blast radius if false                                                   | Mitigation / status                                                                         |
| ---------------------------------------------------------------------------- | ----------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| A destination will countersign a forwarding receipt for an accepted envelope | §3.1              | Without receipts every forwarding proof is unanchored and earns nothing | Receipt is part of the proof contract; a destination that does not sign is a protocol fault |
| Connected peers will sign heartbeat receipts                                 | §3.2              | Availability proofs cannot be verified and score 0                      | Peer attestation is required by §3.2; peers are named by RFC-0850 gateway identity          |
| Gateway identities resolve to Ed25519 public keys                            | §3.1, §3.2        | Signatures cannot be checked; every proof fails closed                  | RFC-0850 derives `gateway_id` from the public key, network id and creation epoch            |
| Logical time is in seconds and epochs are network-defined                    | §3.2, §6          | Window arithmetic and decay steps disagree across nodes                 | Epoch and `HEARTBEAT_INTERVAL` are fixed protocol parameters; window fields are seconds     |
| Canonical serialization is unambiguous (RFC-0126 DCS + domain tags)          | §3, §5.3          | Different nodes sign different bytes for the same values                | Domain-tagged preimages and big-endian fixed widths stated per proof                        |
| Ordered maps produce one deterministic registry state                        | §6                | Score roots diverge across nodes                                        | `BTreeMap` is normative; HashMap is forbidden for registry state                            |
| Rewards are computed only from anchored, verified work                       | §7, §8            | Fabricated proofs could mint tokens                                     | Verification rejects unanchored proofs before scoring or reward formulas                    |
| RFC-0856 reads `RelayScore.composite`, not `proof_of_relay`                  | §7.3, §10         | A reader could assume the capped attestation count gates routes         | Recorded explicitly; changing it requires an RFC-0856 amendment                             |
| No floating point on consensus paths                                         | §2, §4, §6        | Cross-node score divergence                                             | Class A arithmetic is integer/DQA; DFP is excluded from consensus                           |

**Categories considered and not applicable here:** operator trust (no new privileged human in the loop), platform trust (no external platform), time source (logical seconds are carried in proofs), network partition (proofs are local and aggregated per epoch), configuration (only bounded integer parameters are listed in §4), identity stability (RFC-0850 gateway identity lifecycle is unchanged), resource availability (proofs are bounded per epoch).

## Security Considerations

### Consensus Attacks

| Attack               | Impact   | Mitigation                                                                                                                                                                                                                                                          |
| -------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Proof forgery        | Critical | Ed25519 verification of the proof signature AND the destination receipt or peer attestation at every verification                                                                                                                                                   |
| Replay of old proofs | High     | ForwardingProof and GatewayHeartbeat carry `epoch` and `sequence`, with an accepted `(epoch, sequence)` set compared by membership; availability, bandwidth and uptime proofs enforce distinct leaves and acceptance at most once per gateway and window/epoch span |
| Metric manipulation  | High     | Metrics recomputed from verified anchored leaves; Merkle roots cover the anchors; unanchored counters are ignored                                                                                                                                                   |

### Economic Exploits

| Attack                                          | Impact | Mitigation                                                                                                                                                    |
| ----------------------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Sybil relaying                                  | Medium | Per-identity `MINIMUM_STAKE` + anchored diversity constraints + score decay                                                                                   |
| Free-riding (claiming relay without forwarding) | High   | `ForwardingProof` requires a valid destination receipt; a self-signed claim with no receipt is refused (`InvalidAnchor`) and earns nothing                    |
| Bandwidth inflation                             | Medium | Merkle commitment over anchored leaf records `(envelope_hash, byte_count, source_peer, destination, receipt_hash)`; diversity recomputed from verified leaves |
| Stake grinding                                  | Low    | Bounded stake multiplier (`MAX_STAKE_MULTIPLIER = 10000`)                                                                                                     |
| Stake splitting                                 | High   | Not prevented by the additive stake multiplier alone; documented in §7.3; controller-level aggregation is future work F7                                      |

### Privacy

| Concern          | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Payload leakage  | Proofs contain only hashes, never content                                                                                                                                                                                                                                                                                                                                                                                                            |
| Topology leakage | Raw proofs expose `relay_gateway`, `source_peer` and `destination` (plus envelope hashes and lengths) to the verifier and reward distributor; published GDP advertisements expose `relay_score`, `proof_of_relay` (a per-epoch count), `proof_commitment` (a Merkle root) and `staked_octo_b` but no per-hop records. Per-hop links are therefore visible to the verifier and to anyone given raw proofs, and are not claimed to be hidden from them |
| Traffic analysis | **Not mitigated by ORR.** RFC-0858's cover traffic is a rate with no timing model and no jitter; its volume ratio is source-configurable via `COVER_RATIO` (default 0/off), and it does not resist traffic analysis (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3). A deployment that needs traffic-analysis resistance needs a mechanism RFC-0858 does not provide                                                                   |

### Determinism Violations

None introduced. Proof generation is Class C (relay runtime I/O); verification, score computation, decay, aggregation and reward allocation are Class A and use integer/DQA arithmetic, domain-tagged canonical serialization, and ordered maps for registry iteration. Wall-clock time is never read by a Class A operation: logical seconds and the epoch carried in proofs are the inputs.

## Adversarial Review

| Threat                            | Impact   | Mitigation                                                                                 | Verification                    |
| --------------------------------- | -------- | ------------------------------------------------------------------------------------------ | ------------------------------- |
| Forged forwarding proof           | Critical | Ed25519 proof signature + destination receipt verification                                 | Signature and receipt fuzz test |
| Heartbeat replay                  | High     | Epoch field + per-gateway accepted-set replay state (sequence increments at generation)    | Replay detection test           |
| Bandwidth inflation               | Medium   | Merkle root over anchored leaf records with receipt hashes; diversity from verified leaves | Accounting audit test           |
| Sybil attack (1000 fake gateways) | High     | Per-identity stake + anchored diversity constraints + decay                                | Sybil simulation test           |
| Score manipulation                | Medium   | Fixed-weight deterministic composite formula over verified proofs                          | Score computation test          |
| Proof aggregation forgery         | Critical | STARK proof via DPS over anchored children                                                 | Aggregation verification test   |
| Stake flash attack                | Medium   | Stake unbonding period                                                                     | Economic simulation test        |
| Stake splitting                   | High     | Documented as not mitigated by the additive multiplier; controller aggregation in F7       | Recorded design limitation      |
| Eclipse via selective relay       | High     | Diversity requirements recomputed from anchored leaves in GDP                              | Eclipse resistance test         |

## Adversary Analysis

> **The 5-Question Adversary Test.**

1. **Who benefits from breaking it?** A gateway claiming reward for relay work it did not perform, or a Sybil operator manufacturing reputation. Anchored proofs (destination receipts, peer-attested heartbeats) make fabricated work detectable and refused.
2. **What does it cost them?** Producing a valid anchored proof requires an actual destination that signs a receipt, peers that sign heartbeats, and a stake above `MINIMUM_STAKE`; a forged proof risks the §8.2 slashing penalties.
3. **What do they gain if successful?** Reward tokens (OCTO-B/OCTO-N) and higher discovery priority through the published score.
4. **What is our defense and its cost to legitimate operation?** One destination receipt per envelope, one peer receipt per heartbeat, Ed25519 verification, and deterministic integer scoring; cost is one extra signature per hop and per heartbeat, both bounded and already on the message path.
5. **What is the residual risk, and is it acceptable?** A coalition of real destinations and peers can still attest for each other (Sybil collusion); the diversity constraints, stake floor, decay and bounded multiplier raise its cost but do not eliminate it. Stake splitting and collusion are named limitations, with controller-level aggregation in F7. Acceptable for a pre-production specification because the residual is explicit and measured by the diversity surface.

## Economic Analysis

### Gateway Economics (Monthly)

```text
Revenue (per gateway):
  Forwarding: 100K envelopes * 0.001 OCTO-B = 100 OCTO-B
  Bandwidth: 1000 GB relayed * 0.1 OCTO-B/GB = 100 OCTO-B
  Uptime: 720 hours * 0.01 OCTO-N/hour = 7.2 OCTO-N

Gross: 200 OCTO-B + 7.2 OCTO-N

Costs:
  Platform API: ~10 OCTO-B (rate limit costs)
  Bandwidth: ~5 OCTO-B (infrastructure)
  Stake opportunity cost: variable

Net: ~185 OCTO-B + 7.2 OCTO-N per month (after listed costs, before stake opportunity cost)
```

### Market Dynamics

- **Supply:** Gateways providing relay services
- **Demand:** Missions requiring cross-platform communication
- **Equilibrium:** Price stabilizes where marginal gateway cost = marginal relay reward
- **Premium:** Censorship-resistant carriers command 2.5x premium (per RFC-0850)

## Compatibility

**Clean break, pre-production.** The tree is pre-production and PoRelay v1 is its initial wire contract: this RFC specifies no compatibility window, no dual-write period and no dated retirement. A future proof-type or payload-shape change gets a new kind id — the kind is the version — by the RFC that introduces it; discovery additions remain additive.

- Proofs use RFC-0850 envelope format and RFC-0126 DCS serialization.
- Trust Registry entries are additive: new proof types can be added without breaking existing score fields, but changing a score formula or a signed field encoding is a new signed kind, not a dual-read of the old shape.

### Integration with RFC-0630 (Proof-of-Inference)

PoRelay and PoI are complementary:

| Aspect      | PoRelay             | PoI                      |
| ----------- | ------------------- | ------------------------ |
| Domain      | Networking          | Computation              |
| Proves      | Message forwarding  | AI inference correctness |
| Token       | OCTO-B / OCTO-N     | OCTO-A                   |
| Aggregation | Same DPS (RFC-0854) | Same DPS (RFC-0854)      |

Both use the same Deterministic Proof Substrate for recursive aggregation, enabling unified proof verification infrastructure.

## Test Vectors

### Forwarding Proof

```text
Input:
  relay_gateway = [0xAA; 32]
  envelope_hash = BLAKE3-256(envelope_bytes)
  destination = [0xBB; 32]
  source_peer = [0xCC; 32]
  byte_count = canonical envelope length (big-endian u64)
  epoch = 7
  EPOCH_seconds = 3600 (epoch 7 spans [25200, 28800))
  logical_timestamp = 25500
  sequence = 42

  commitment = BLAKE3-256("ocrelay:forward:commit" || [0xBB; 32] || epoch_be ||
                 logical_timestamp_be || sequence_be)
  destination_receipt = Ed25519_sign(BLAKE3-256("ocrelay:forward:receipt" ||
                       envelope_hash || [0xAA; 32] || byte_count_be || source_peer ||
                       epoch_be || logical_timestamp_be || sequence_be), destination_private_key)
  signature = Ed25519_sign(BLAKE3-256("ocrelay:forward:proof" ||
                canonical_bytes(all fields preceding signature)), relay_gateway_private_key)

Expected verification:
  destination_receipt verifies with destination public key == true
  signature verifies with relay_gateway public key == true
  commitment recomputation matches == true
  (7, 42) not in the accepted set == true, epoch 7 accepted == true
  logical_timestamp 25500 lies in [7 * 3600, 8 * 3600) == true
```

### Relay Score

```text
Input:
  forwarding_score = 800
  availability_score = 950
  bandwidth_score = 700
  uptime_score = 900
  diversity_bonus = 400
  stake_multiplier = 1500 (1.5x)
  WF=300, WA=250, WB=200, WU=150, WD=100 (basis points, total=1000)

  raw = 800*300 + 950*250 + 700*200 + 900*150 + 400*100
      = 240000 + 237500 + 140000 + 135000 + 40000
      = 792500

  composite = 792500 * 1500 / 1000 = 1188750000 / 1000 = 1188750
```

## Alternatives Considered

| Approach                             | Pros                         | Cons                                       | Decision     |
| ------------------------------------ | ---------------------------- | ------------------------------------------ | ------------ |
| Self-reported metrics                | Simple                       | Trivially gamed                            | Rejected     |
| Centralized oracle                   | Accurate                     | Single point of failure, not decentralized | Rejected     |
| Full message replay for verification | Complete proof               | Privacy violation, bandwidth explosion     | Rejected     |
| Probabilistic spot-checks            | Low overhead                 | Probabilistic, not deterministic           | Rejected     |
| Hash-based commitment proofs         | Compact, private, verifiable | Requires careful design                    | **Selected** |

## Implementation Phases

### Phase 1: Core Proofs (Months 1-3)

| Task | Description                                              | RFC Dependency |
| ---- | -------------------------------------------------------- | -------------- |
| 1.1  | Implement `ForwardingProof` generation and verification  | RFC-0850       |
| 1.2  | Implement `GatewayHeartbeat` generation and broadcasting | RFC-0850       |
| 1.3  | Implement `AvailabilityProof` window computation         | —              |
| 1.4  | Implement `BandwidthProof` accounting                    | —              |
| 1.5  | Implement `UptimeProof` aggregation                      | —              |
| 1.6  | Write unit tests for all proof types                     | —              |
| 1.7  | Write verification benchmark suite                       | —              |

### Phase 2: Trust Scoring (Months 3-5)

| Task | Description                                  | RFC Dependency |
| ---- | -------------------------------------------- | -------------- |
| 2.1  | Implement `RelayScore` composite computation | —              |
| 2.2  | Implement `TrustRegistry` with score history | —              |
| 2.3  | Implement score decay mechanism              | —              |
| 2.4  | Integrate with GDP capability advertisement  | RFC-0851       |
| 2.5  | Integrate with DOT route selection           | RFC-0856       |
| 2.6  | Write trust scoring integration tests        | —              |

### Phase 3: Aggregation (Months 5-8)

| Task | Description                                  | RFC Dependency |
| ---- | -------------------------------------------- | -------------- |
| 3.1  | Implement L1 per-gateway window aggregation  | RFC-0854       |
| 3.2  | Implement L2 regional aggregation            | RFC-0854       |
| 3.3  | Implement L3 global aggregation              | RFC-0854       |
| 3.4  | Implement O(1) aggregated proof verification | RFC-0854       |
| 3.5  | Write aggregation integration tests          | —              |

### Phase 4: Economics and Anti-Sybil (Months 8-12)

| Task | Description                                     | RFC Dependency |
| ---- | ----------------------------------------------- | -------------- |
| 4.1  | Implement OCTO-B reward distribution            | —              |
| 4.2  | Implement OCTO-N reward distribution            | —              |
| 4.3  | Implement penalty conditions and stake slashing | —              |
| 4.4  | Implement diversity constraint enforcement      | —              |
| 4.5  | Implement stake-proportional routing            | RFC-0856       |
| 4.6  | Write adversarial test suite                    | —              |
| 4.7  | Write economic simulation tests                 | —              |

## Key Files to Modify

| File                                              | Change                                            |
| ------------------------------------------------- | ------------------------------------------------- |
| `crates/octo-network/src/porelay/mod.rs`          | PoRelay module root                               |
| `crates/octo-network/src/porelay/forwarding.rs`   | ForwardingProof                                   |
| `crates/octo-network/src/porelay/heartbeat.rs`    | GatewayHeartbeat                                  |
| `crates/octo-network/src/porelay/availability.rs` | AvailabilityProof                                 |
| `crates/octo-network/src/porelay/bandwidth.rs`    | BandwidthProof                                    |
| `crates/octo-network/src/porelay/uptime.rs`       | UptimeProof                                       |
| `crates/octo-network/src/porelay/score.rs`        | RelayScore computation                            |
| `crates/octo-network/src/porelay/registry.rs`     | TrustRegistry                                     |
| `crates/octo-network/src/porelay/aggregation.rs`  | Recursive aggregation                             |
| `crates/octo-network/src/porelay/economics.rs`    | Reward distribution                               |
| `crates/octo-network/src/porelay/anti_sybil.rs`   | Diversity constraints                             |
| `crates/octo-network/src/porelay/error.rs`        | `PoRelayError` discriminants and recovery mapping |

## Future Work

- F1: Zero-knowledge relay proofs (prove relay without revealing envelope_hash)
- F2: Cross-chain relay proof verification
- F3: Machine-learning-based anomaly detection for Sybil identification
- F4: Proof-of-Relay markets (relay futures)
- F5: Integration with Proof-of-Bandwidth for end-to-end QoS
- F6: Decentralized relay insurance (stake-backed SLA guarantees)
- F7: Controller-level stake aggregation across a gateway's identities, so split stake cannot multiply the additive multiplier base (§7.3)

## Rationale

### Why hash-based proofs instead of full message verification?

Full message verification would require storing and replaying all relayed messages — a privacy violation and bandwidth explosion. Hash-based commitments prove the gateway processed a specific envelope without revealing contents.

### Why stake-gating?

Without economic friction, Sybil attacks are free. Stake-gating ensures that gaming the relay system has real economic cost, and that honest behavior is more profitable than dishonest behavior.

### Why recursive aggregation?

Verifying individual proofs for 1000 gateways × 100 epochs × 1000 envelopes = 100M proofs per epoch is infeasible. Recursive aggregation compresses this to O(1) verification regardless of scale, using the DPS (RFC-0854).

### Why diversity constraints?

A Sybil attacker creating 1000 gateways that all forward to the same destination has high bandwidth but zero diversity. Diversity constraints detect this pattern and penalize it.

## Review Rounds and Findings

### Final fresh round (2026-12-19)

Independent read-only lens on the draft as it stood before this round: FAIL on one CRITICAL, four HIGH, eleven MEDIUM and three LOW substantive findings, all fixed in this document; Drift findings recorded for follow-up.

| Finding                                                                                                                                                                                                      | Class       | Severity   | Disposition                                                                                                                                                                                                |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Proofs were self-attested (no destination receipt, no peer-attested heartbeats, self-chosen Merkle leaves and diversity counters)                                                                            | Substantive | CRITICAL   | **Fixed** — destination receipts on `ForwardingProof`, peer-attested heartbeat leaves on `AvailabilityProof`, receipt-anchored bandwidth leaves, anchored diversity recomputation, `InvalidAnchor` refusal |
| Relay Score test vector arithmetic off by 1000×                                                                                                                                                              | Substantive | HIGH       | **Fixed** — corrected to `792500 * 1500 / 1000 = 1188750000 / 1000 = 1188750`                                                                                                                              |
| Aggregation algorithm used fields absent from child types                                                                                                                                                    | Substantive | HIGH       | **Fixed** — L1/L2-L3 child schemas, commitment definition, sorting and rounding defined in §5.3                                                                                                            |
| Score decay formula overflows u64 and differs from iterative implementation                                                                                                                                  | Substantive | HIGH       | **Fixed** — per-epoch integer step, floor rounding, saturation and 4.6% residual after 60 epochs stated                                                                                                    |
| Stake-splitting claim contradicted the additive stake multiplier                                                                                                                                             | Substantive | HIGH       | **Fixed** — §7.3 now states splitting is not penalised by the multiplier; F7 adds controller aggregation                                                                                                   |
| §7.3 said RFC-0856 weights gateways by `composite`                                                                                                                                                           | Substantive | MEDIUM     | **Fixed at that revision (superseded by v1.6.0)** — the round changed the text to a capped `proof_of_relay` count; v1.6.0 restores `composite` as RFC-0856's trust input                                   |
| Score components undefined and ranges/rounding not enforced                                                                                                                                                  | Substantive | MEDIUM     | **Fixed** — component formulas, clamps, zero-denominator and target rules defined in §4                                                                                                                    |
| Availability/uptime arithmetic mixed epochs and seconds                                                                                                                                                      | Substantive | MEDIUM     | **Fixed** — window fields are logical seconds; zero-duration rules stated; reward `uptime_hours` conversion defined                                                                                        |
| Privacy row repeated RFC-0858's withdrawn "no volume equality" claim                                                                                                                                         | Substantive | MEDIUM     | **Fixed** — table and version-history wording aligned with RFC-0858's current cover-traffic statement                                                                                                      |
| Monthly gateway economics arithmetic wrong                                                                                                                                                                   | Substantive | MEDIUM     | **Fixed** — bandwidth quantity corrected to 1000 GB; gross and after-cost net stated                                                                                                                       |
| Bandwidth leaf definition contradicted the accounting algorithm                                                                                                                                              | Substantive | MEDIUM     | **Fixed** — leaf record and Merkle root defined once with receipt hash                                                                                                                                     |
| Preimages lacked domain tags, canonical encoding and key binding                                                                                                                                             | Substantive | MEDIUM     | **Fixed** — domain tags, big-endian fixed widths, RFC-0126 DCS and gateway-identity key resolution stated                                                                                                  |
| Replay mitigation claimed epoch scope but proofs had no epoch field                                                                                                                                          | Substantive | MEDIUM     | **Fixed** — `epoch` added to `ForwardingProof` and `GatewayHeartbeat`; verifier replay state defined                                                                                                       |
| TrustRegistry used HashMap and lacked history/last-proof state                                                                                                                                               | Substantive | MEDIUM     | **Fixed** — `BTreeMap` maps, `last_proof_epoch`, bounded `history` declared                                                                                                                                |
| DFP/DQA listed Optional while §2 mandated them and forbade floats                                                                                                                                            | Substantive | MEDIUM     | **Fixed** — DQA is Required; DFP is Optional and excluded from consensus paths                                                                                                                             |
| Key Files named nonexistent `src/por/` tree                                                                                                                                                                  | Substantive | MEDIUM     | **Fixed** — paths corrected to `porelay/` and `error.rs` added                                                                                                                                             |
| Composite "not stored", weights "network-configured", constants without values                                                                                                                               | Substantive | LOW        | **Fixed** — composite stored, weights fixed constants, constants table added                                                                                                                               |
| Topology-leakage mitigation unsupported by proof format                                                                                                                                                      | Substantive | LOW        | **Fixed** — Privacy row states what raw proofs and advertisements expose                                                                                                                                   |
| Reward-flow narrative did not match §8.1 formulas                                                                                                                                                            | Substantive | LOW        | **Fixed** — §8.3 aligned with linear formulas and remainder rule                                                                                                                                           |
| RFC-0851 cites RFC-0860 §2.2 and a 0–1000 composite scale; RFC-0858 repeats 1188; stale mission records; code `PoRelayError` differs                                                                         | Drift       | MEDIUM/LOW | **Recorded** — outside this RFC; follow-up amendments/missions named in the round note                                                                                                                     |
| Missing template sections (Roles and Authorities, Lifecycle Requirements, Implicit Assumptions Audit, Error Handling, Adversary Analysis, Determinism Violations), no review record, incomplete Related RFCs | Meta        | MEDIUM/LOW | **Fixed** — sections added, this record added, Related RFCs and frontmatter updated                                                                                                                        |
| ASCII flow diagrams; initial version-row date mismatch                                                                                                                                                       | Sweep       | LOW        | **Fixed** — Mermaid diagrams; date aligned to commit date                                                                                                                                                  |

### Verification round (2026-12-19)

A second independent read-only lens on the same draft returned FAIL on three HIGH and five MEDIUM substantive findings; fixed before commit.

| Finding                                                                                                    | Class       | Severity | Disposition                                                                                                                                            |
| ---------------------------------------------------------------------------------------------------------- | ----------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Forwarding Proof test vector still used pre-revision preimages (no epoch, receipt or domain tags)          | Substantive | HIGH     | **Fixed** — vector rewritten to the current preimages with epoch, destination receipt and canonical signature                                          |
| §5.3 sort key undefined for L1 children; window-to-epoch mapping unstated                                  | Substantive | HIGH     | **Fixed** — L1 child tag, sort key and window-in-epoch rule defined                                                                                    |
| Bandwidth receipt did not bind byte_count or source_peer                                                   | Substantive | HIGH     | **Fixed** — destination receipt preimage binds envelope byte length and envelope source identity                                                       |
| Uptime total_windows not bound to availability_root                                                        | Substantive | MEDIUM   | **Fixed** — span coverage, leaf count and non-compliant leaf inclusion required                                                                        |
| §7.1 partial reward ramp contradicted the MINIMUM_STAKE refusal                                            | Substantive | MEDIUM   | **Fixed** — reward is 0 below MINIMUM_STAKE; the dead partial-ramp expression was replaced by a binary gate in the third pass                          |
| Replay rule inconsistent across proof types                                                                | Substantive | MEDIUM   | **Fixed** — per-epoch sequence semantics and per-type acceptance-once rules stated                                                                     |
| §10 retained the stale RFC-0856 composite claim                                                            | Substantive | MEDIUM   | **Fixed at that revision (superseded by v1.6.0)** — the round changed §10 to the capped proof_of_relay count; v1.6.0 states RFC-0856 reads `composite` |
| Availability/uptime Merkle leaves, ordering and witness transport undefined                                | Substantive | MEDIUM   | **Fixed** — shared Merkle construction, leaf domain tags and verifier recomputation defined                                                            |
| Fix-record quote accuracy, closure omission of §10, review count wording, privacy row advertisement fields | Meta/Sweep  | LOW      | **Fixed** — record claims and closure updated; wording aligned                                                                                         |

### Second verification round (2026-12-19)

A third independent read-only lens on the draft returned FAIL on two HIGH and four MEDIUM substantive findings, all fixed before commit.

| Finding                                                                                                                 | Class       | Severity | Disposition                                                                                                                                    |
| ----------------------------------------------------------------------------------------------------------------------- | ----------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Receipt preimage bound `byte_count`/`source_peer` not carried by `ForwardingProof` and not reproducible by the verifier | Substantive | HIGH     | **Fixed** — fields added to the proof, signed preimage stated explicitly, receipt-binding sentence added                                       |
| §5.3 L1 sort key and epoch membership not computable for ForwardingProof/UptimeProof; L1 cardinality unstated           | Substantive | HIGH     | **Fixed** — per-type membership and sort keys defined; metrics summed over BandwidthProof/AvailabilityProof children with stated contribution  |
| Witness transport for availability and uptime leaf witnesses undefined                                                  | Substantive | MEDIUM   | **Fixed** — shared witness definition carries heartbeat bodies and AvailabilityProof bodies; verifier checks gateway/window                    |
| Bandwidth leaf held only receipt hash, not receipt bytes or preimage fields                                             | Substantive | MEDIUM   | **Fixed** — witness supplies receipt bytes and receipt-preimage fields; verifier checks each receipt signature                                 |
| Uptime window count undefined against the epoch span                                                                    | Substantive | MEDIUM   | **Fixed** — `EPOCH_seconds` and `WINDOW_SECONDS` defined; expected window count, contiguous coverage and compliant-window recomputation stated |
| Leaves not required distinct; heartbeat replay state missing                                                            | Substantive | MEDIUM   | **Fixed** — distinct-leaf rules for all roots and per-epoch heartbeat sequence state stated                                                    |

### Third verification round (2026-12-19)

A fourth independent read-only lens on the draft returned FAIL on one HIGH, three MEDIUM and two LOW substantive findings, all fixed before commit.

| Finding                                                                                                                   | Class       | Severity   | Disposition                                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------- | ----------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| Uptime and availability witness did not carry heartbeat leaf records, heartbeat bodies and peer receipts                  | Substantive | HIGH       | **Fixed** — shared witness supplies heartbeat leaf records, bodies and peer public keys; uptime witness includes the full §3.2 witness |
| §5.3 L1 sort key used `commitment`, undefined for non-forwarding proofs and ambiguous with `ForwardingProof.commitment`   | Substantive | MEDIUM     | **Fixed** — sort keys use `commitment(P)` and the text states it is the aggregate child hash, not the proof field                      |
| Missing or invalid receipt mapped to `InvalidAnchor` while `InvalidSignature` also claimed receipt failures               | Substantive | MEDIUM     | **Fixed** — `InvalidSignature` covers proof signatures; `InvalidAnchor` covers absent or unverifiable receipts/peer attestations       |
| §8.3 claimed an availability weight on OCTO-B formulas that §8.1 does not contain                                         | Substantive | MEDIUM     | **Fixed** — the flow states RelayScore composite does not enter the linear OCTO-B formulas                                             |
| `start_epoch > current_epoch` underflow; §8.2 deficit reduction had no integer formula; §7.1 ramp was dead                | Substantive | LOW        | **Fixed** — `InvalidEpoch` guard; integer deficit multiplier with named clamp; dead ramp replaced by a binary gate                     |
| `proof_of_relay` count undefined and not published; privacy row omitted `source_peer`; bandwidth receipt binding implicit | Substantive | LOW        | **Fixed** — count defined and added to the advertisement, privacy row corrected, receipt equality stated                               |
| Implementation drift in `aggregation.rs` and `registry.rs`; architecture pins-read prose for other RFCs                   | Drift       | MEDIUM/LOW | **Recorded** — outside this RFC's edit scope; follow-up implementation update named in the round note                                  |
| Fix-record divergence evidence overstated code agreement; closure named one review-round subsection; stray spaces         | Meta/Sweep  | LOW        | **Fixed** — record evidence, closure and row formatting corrected                                                                      |

### Fourth verification round (2026-12-19)

A fifth independent read-only lens on the draft returned FAIL on one MEDIUM and two LOW substantive findings, fixed before commit.

| Finding                                                                                                        | Class       | Severity | Disposition                                                                                       |
| -------------------------------------------------------------------------------------------------------------- | ----------- | -------- | ------------------------------------------------------------------------------------------------- |
| `children_root` described as a Merkle root but defined as a flat hash                                          | Substantive | MEDIUM   | **Fixed** — §5.2 and §5.3 define it as a flat domain-separated commitment, not the §3 Merkle tree |
| §5.3 level terminology inverted relative to §5.1/§5.2; §8.2 clamp ambiguous; dead RFC-0850 §Identity reference | Substantive | LOW      | **Fixed** — level labels aligned, multiplier clamp named, RFC-0850 heading corrected              |
| §8.3 flow narrative did not match the §8.1 linear formulas                                                     | Substantive | LOW      | **Fixed** — flow nodes name the §8.1 linear formulas and their inputs                             |
| Fix-record closure and round-account wording                                                                   | Meta/Sweep  | LOW      | **Fixed** — review subsections named in closure and sweep; ramp history reconciled                |

### Fifth verification round (2026-12-19)

A sixth independent read-only lens on the draft returned FAIL on one HIGH and one LOW substantive finding, fixed before commit.

| Finding                                                                                                              | Class       | Severity   | Disposition                                                                                                                                                 |
| -------------------------------------------------------------------------------------------------------------------- | ----------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Bandwidth receipt check bound `byte_count` and `source_peer` but not the leaf `envelope_hash` or the destination key | Substantive | HIGH       | **Fixed** — verifier resolves the leaf destination key, verifies the receipt with it, and requires `envelope_hash`, `byte_count` and `source_peer` equality |
| Level vocabulary still mixed in §5.1/§5.3; §10 `proof_commitment` construction undefined                             | Substantive | LOW        | **Fixed** — diagram and algorithm use one vocabulary; `proof_commitment` defined as a §3 Merkle root over §5.3 `commitment(P)` leaves                       |
| Implementation decay semantics in `registry.rs` and comment divergence in `score.rs` not yet recorded as drift       | Drift       | MEDIUM/LOW | **Recorded** — added to the fix record's out-of-scope drift list                                                                                            |
| Fix-record case wording used the old level names; review subsections carried draft version labels in prose           | Meta        | LOW        | **Fixed** — case rule aligned; version labels removed from prose                                                                                            |

### Sixth verification round (2026-12-19)

A seventh independent read-only lens on the draft returned FAIL on one MEDIUM and one LOW substantive finding, fixed before commit.

| Finding                                                                                                                       | Class       | Severity | Disposition                                                                                                                     |
| ----------------------------------------------------------------------------------------------------------------------------- | ----------- | -------- | ------------------------------------------------------------------------------------------------------------------------------- |
| Bandwidth windows had no grid, timestamp binding or cross-window uniqueness, so overlapping windows could double-count leaves | Substantive | MEDIUM   | **Fixed** — fixed window grid, receipt `logical_timestamp` inside the window, disjoint windows prevent leaf reuse across proofs |
| Proof-signature verification was numbered only in §3.1, implicit in §3.2/§3.3/§3.4                                            | Substantive | LOW      | **Fixed** — each proof type verifies its own proof signature over its domain-tagged preimage                                    |
| Fix-record stale pass text, sweep assertions and closure unrecorded formatting-only sections                                  | Meta/Sweep  | LOW      | **Fixed** — record text and closure updated                                                                                     |

### Seventh verification round (2026-12-19)

An eighth independent read-only lens on the draft returned FAIL on one MEDIUM and two LOW substantive findings, fixed before commit.

| Finding                                                                                                                    | Class       | Severity | Disposition                                                                                                                      |
| -------------------------------------------------------------------------------------------------------------------------- | ----------- | -------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Availability windows were not fixed to the §3.4 grid and used a closed interval, contradicting §3.4 half-open grid windows | Substantive | MEDIUM   | **Fixed** — §3.2 requires grid windows and half-open `[window_start, window_end)` heartbeat timestamps; off-grid windows refused |
| Proof-signature signer key implicit in §3.2–§3.4; shared witness omitted outer proof signatures                            | Substantive | LOW      | **Fixed** — signature checks name `gateway_id` as signer and the shared witness verifies outer proof signatures                  |
| `proof_count` had no computation rule; `proof_commitment` input set undefined; L1 cardinality wording ambiguous            | Substantive | LOW      | **Fixed** — proof_count rule per level, epoch-scoped proof_commitment leaves, and per-type L1 membership wording                 |
| Fix-record drift entry for the `score.rs` decay comment, second-round tally and closure formatting-only sections           | Meta/Sweep  | LOW      | **Fixed** — recorded drift comment, corrected tally, added formatting-only sections to `non_members`                             |

### Eighth verification round (2026-12-19)

A ninth independent read-only lens on the draft returned FAIL on one HIGH, one MEDIUM and one LOW substantive finding, fixed before commit.

| Finding                                                                                                                                                | Class       | Severity | Disposition                                                                                                                                     |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Monotonic replay state made acceptance order-dependent and rejected valid multi-window proofs                                                          | Substantive | HIGH     | **Fixed** — forwarding and heartbeat replay compare `(epoch, sequence)` set membership; windows may verify in any order                         |
| Availability reward floored sub-hour windows to zero because `uptime_hours` divides by 3600                                                            | Substantive | MEDIUM   | **Fixed** — `WINDOW_SECONDS` is at least 3600 and a multiple of 3600, so `uptime_hours` is exact                                                |
| §3.4 epoch span not mapped to seconds; §5.3 L2/L3 zero-input guard missing; `commitment(P)` canonical bytes unqualified; `acceptable window` undefined | Substantive | LOW      | **Fixed** — epoch span and timestamp span stated in seconds, zero-input guard added, canonical bytes excludes signature, timestamp span defined |
| Seventh-round tally; fix-record pass count and round-7 coverage gaps                                                                                   | Meta/Sweep  | LOW      | **Fixed** — tally corrected, record pass count updated, round-7 witness and cardinality coverage added                                          |

### Ninth verification round (2026-12-19)

A tenth independent read-only lens on the draft returned FAIL on one MEDIUM and one LOW substantive finding, fixed before commit.

| Finding                                                                                                         | Class       | Severity | Disposition                                                                                                     |
| --------------------------------------------------------------------------------------------------------------- | ----------- | -------- | --------------------------------------------------------------------------------------------------------------- |
| Forwarding test vector `logical_timestamp = 5000` falls outside epoch 7 once `WINDOW_SECONDS >= 3600`           | Substantive | MEDIUM   | **Fixed** — vector states `EPOCH_seconds = 3600` and `logical_timestamp = 25500`, inside `[25200, 28800)`       |
| Heartbeat verification rationale still said "sequence monotonicity"; "accepted previous epoch" was unquantified | Substantive | LOW      | **Fixed** — §2 and §Adversarial Review use accepted-set replay; "current or immediately preceding epoch" stated |
| Fix-record pass count, eighth-round tally, eighth-case timestamp coverage                                       | Meta/Sweep  | LOW      | **Fixed** — record updated                                                                                      |
| Unrecorded implementation drift in `heartbeat.rs`, `availability.rs` and `uptime.rs`                            | Drift       | LOW      | **Recorded** — added to the fix record's out-of-scope drift list                                                |

### Tenth verification round (2026-12-19)

An eleventh independent read-only lens on the draft returned FAIL on one MEDIUM and one LOW substantive finding, fixed before commit.

| Finding                                                                                                                                                                                                 | Class       | Severity | Disposition                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| Overlapping `UptimeProof` spans could pay OCTO-N more than once for the same availability windows                                                                                                       | Substantive | MEDIUM   | **Fixed** — accepted uptime spans are disjoint per gateway and a window already accepted in an earlier UptimeProof is refused as `ReplayDetected` |
| `HEARTBEAT_INTERVAL` had no positivity bound; verifier state contradicted Roles/Lifecycle; availability/bandwidth/uptime had no freshness bound; uptime witness re-verification vs replay set ambiguous | Substantive | LOW      | **Fixed** — interval bound, replay-set roles/lifecycle wording, current/preceding epoch bounds and re-verification carve-out stated               |
| Eighth and Ninth round tallies miscounted non-substantive rows as substantive                                                                                                                           | Meta/Sweep  | LOW      | **Fixed** — tallies corrected to match their tables                                                                                               |

### Acceptance verification (2026-12-19)

An independent read-only verification lens on this document and the `porelay`
implementation returned PASS: **0 CRITICAL, 0 HIGH and 0 MEDIUM** substantive findings.
The nine LOW/Meta/Drift/Sweep items recorded by the preceding lens were addressed before
acceptance, and the verification run re-checked the final-review and drift-closure fix
records, the document lints and the targeted `octo-network` tests. No proof, score,
aggregation or wire rule changed.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft — proof types, trust scoring, aggregation, economics                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.1.0   | 2026-05-27 | Adversarial review fixes: RFC-0008 execution class mapping, OCTO-S proof archival, deterministic numerics                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.2.0   | 2026-11-22 | **Amendment — the privacy table's traffic-analysis row no longer credits RFC-0858's cover traffic as a mitigation.** RFC-0858's cover traffic is a toggleable rate with no timing model and no jitter; its volume ratio is source-configurable via `COVER_RATIO` (default 0/off), and it does not resist traffic analysis (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3). **No proof, score or aggregation rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.3.0   | 2026-11-22 | **Amendment — the `§Related Use Cases` links now resolve.** They pointed at `../../docs/use-cases/…`, which from `rfcs/<status>/<category>/` resolves to `rfcs/docs/use-cases/…` — a directory that does not exist — so **every** use-case link in this document was broken. The prefix is now `../../../docs/use-cases/…`, and every link resolves. **No rule, field, byte, version or wire format changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.4.0   | 2026-12-19 | **Adversarial review round fixes.** Anchored proofs (destination receipts, peer-attested heartbeats, receipt-anchored bandwidth leaves, epoch fields and verifier replay state); aggregation child schemas and rounding defined; score components, constants and fixed weights defined; iterative integer decay; stake-splitting claim corrected; trust registry ordered maps plus history/last-proof state; DFP/DQA dependency alignment; gateway economics arithmetic corrected; Key Files paths corrected to `porelay/`; new Roles and Authorities, Lifecycle Requirements, Implicit Assumptions Audit, Error Handling, Determinism Violations and Adversary Analysis sections; privacy row and version-history traffic-analysis wording aligned with RFC-0858; verification pass fixed the forwarding vector, L1 sort key, receipt binding, uptime leaf coverage, reward eligibility below MINIMUM_STAKE, per-type replay scope, §10 RFC-0856 statement and Merkle construction; second verification pass added the forwarding fields, per-type L1 keys, witness contents, window grid, distinct-leaf and replay rules; third verification pass added the complete uptime/availability witness, the `commitment(P)` child-hash definition, the anchor-versus-signature error split, the binary reward gate, the integer deficit-reduction formula and §8.3 flow wording, the `proof_of_relay` definition and publication, the bandwidth receipt binding, the privacy `source_peer` wording, the `InvalidEpoch` span guard and the corrected RFC-0850 role reference; fourth and fifth verification passes defined `children_root` as a flat commitment, aligned the level vocabulary, named the §8.2 multiplier clamp, defined `proof_commitment` and bound the bandwidth receipt to `envelope_hash` and the destination key; sixth verification pass fixed the bandwidth window grid, receipt timestamp binding and proof-signature verification in §3.2–§3.4; seventh verification pass aligned the availability window grid and half-open interval, named the signature signer key, defined `proof_count` and the `proof_commitment` input set, and clarified L1 cardinality; eighth verification pass made replay state membership-based and order-independent, constrained `WINDOW_SECONDS` to a multiple of 3600, mapped the epoch span to seconds in §3.4, guarded zero-input L2/L3 averages, excluded the signature from `commitment(P)` bytes and defined the forwarding timestamp span; ninth verification pass aligned the forwarding test vector with the epoch span, replaced the monotonic verification rationale with accepted-set replay, quantified the accepted epoch window and recorded additional code drift; tenth verification pass made uptime spans disjoint, scoped availability and bandwidth windows to the current or preceding epoch, bounded `HEARTBEAT_INTERVAL`, corrected verifier-state wording and repaired the review tallies |
| 1.5.0   | 2026-12-19 | **Promoted from Draft to Accepted — Ratified v1.5.0.** An independent read-only verification lens returned PASS with 0 CRITICAL, 0 HIGH and 0 MEDIUM substantive findings; the preceding lens's nine LOW/Meta/Drift/Sweep items were addressed first. **No rule, proof field, score, aggregation formula, size or wire format changed** — this revision records the status change and the acceptance verification.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.6.0   | 2026-12-23 | **Amendment — route-selection trust input aligned with RFC-0856.** RFC-0856 §9.1 reads `RelayScore.composite` (§4), not the capped `proof_of_relay` count; §7.3, §10 and the Implicit Assumptions row now say so, and `proof_of_relay` remains a published discovery count. **No proof field, score formula, weight, aggregation rule, reward formula or wire format changed** — this revision corrects which RFC-0860 value RFC-0856 consumes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.6.1   | 2026-12-23 | **Editorial — historical review rows marked as superseded.** The 2026-12-19 review-round rows that recorded `proof_of_relay` as RFC-0856's trust input now say "Fixed at that revision (superseded by v1.6.0)", so the historical record no longer contradicts §7.3, §10 and the Implicit Assumptions row. **No rule, field, score, formula or wire format changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

## Related RFCs

- RFC-0008: Deterministic AI Execution Boundary
- RFC-0104 (Numeric): DFP — deterministic floating point (excluded from consensus paths)
- RFC-0105 (Numeric): DQA — deterministic quant arithmetic
- RFC-0126 (Numeric): DCS — deterministic canonical serialization
- RFC-0630 (Proof Systems): Proof-of-Inference — complementary compute proof
- RFC-0650 (Proof Systems): Proof Aggregation — recursive aggregation primitives
- RFC-0850 (Networking): DOT — envelope format, gateway identity
- RFC-0851 (Networking): GDP — gateway discovery, capability advertisement
- RFC-0853 (Networking): OCrypt — signatures, commitments
- RFC-0854 (Networking): DPS — proof substrate for recursive aggregation
- RFC-0856 (Networking): DRS — route selection using trust scores
- RFC-0858 (Networking): ORR — onion relay routing (traffic-analysis disclaimer)

## Related Use Cases

- [Decentralized Mission Execution](../../../docs/use-cases/decentralized-mission-execution.md)
- [Agent Marketplace](../../../docs/use-cases/agent-marketplace.md)
- [Provable Quality of Service](../../../docs/use-cases/provable-quality-of-service.md)
- [Node Operations](../../../docs/use-cases/node-operations.md)
