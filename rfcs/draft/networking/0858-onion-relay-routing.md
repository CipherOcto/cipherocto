---
title: "RFC-0858: Onion Relay Routing (ORR)"
status: Draft
version: 1.3.2
created: 2026-05-25
updated: 2026-11-21
authors:
  - CipherOcto Core Team
related:
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0852 (Networking): Deterministic Gossip Protocol
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0856 (Networking): Deterministic Route Selection
  - RFC-0857 (Networking): Deterministic Overlay Mempool
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0860 (Networking): Proof-of-Relay
---

# RFC-0858: Onion Relay Routing (ORR)

## Status

Draft

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

The Onion Relay Routing (ORR) protocol defines the privacy-preserving multi-hop relay architecture for CipherOcto overlays. ORR ensures that no single relay possesses sufficient information to reconstruct the full route of an envelope, providing sender-receiver unlinkability, traffic analysis resistance, and mission-scoped anonymity.

ORR provides:

- Multi-hop layered encryption for sender-receiver unlinkability
- Per-relay knowledge isolation (each relay knows only previous/next hop)
- X25519 key agreement with HKDF-BLAKE3 session derivation
- Forward secrecy via ephemeral per-message keys
- Multi-transport onion paths across heterogeneous carriers
- Cover traffic generation for traffic analysis resistance
- Mission-scoped onion domains for isolated anonymity sets
- Integration with DRS (RFC-0856) for deterministic route construction
- Proof-of-Relay (RFC-0860) integration for relay verification

The key innovation: **relays forward encrypted envelopes without knowing the source, destination, or payload contents.** Each relay peels one encryption layer, learns only the next hop, and forwards the remainder.

## Dependencies

**Layer:** Layer C (specialized node — overlay relay routing) on a Layer A/B substrate. ORR
consumes the Layer A cryptographic primitives of RFC-0853 (X25519, HKDF-BLAKE3,
ChaCha20-Poly1305) and the Layer B envelope/identity substrate of RFC-0850 and RFC-0853. ORR
defines no new cryptographic primitive; it defines a Layer C routing protocol that composes
existing Layer A primitives.

**Requires:**

- RFC-0850 (Networking): DOT — deterministic envelope format, broadcast domains
- RFC-0853 (Networking): OCrypt — X25519, HKDF-BLAKE3, ChaCha20-Poly1305
- RFC-0856 (Networking): DRS — deterministic route selection
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution class mapping for determinism requirements
- RFC-0008 (Process): Deterministic AI Execution Boundary — execution class definitions (NEW-C1)

**Optional:**

- RFC-0851 (Networking): GDP — gateway discovery for relay selection
- RFC-0852 (Networking): DGP — gossip propagation of onion envelopes
- RFC-0857 (Networking): DOM — onion-wrapped intent submission
- RFC-0854 (Networking): DPS — ZK proof integration for relay verification
- RFC-0860 (Networking): PoRelay — cryptographic relay proof generation
- RFC-0104 (Numeric): DFP — deterministic floating point for consensus-critical arithmetic
- RFC-0105 (Numeric): DQA — deterministic quant arithmetic for fee/trust computation

## Design Goals

| Goal                                 | Target                                              | Metric                                |
| ------------------------------------ | --------------------------------------------------- | ------------------------------------- |
| G1: Sender unlinkability             | No relay knows both source and destination          | Information-theoretic at each hop     |
| G2: Forward secrecy                  | Compromise of one key does not expose past sessions | Ephemeral X25519 per message          |
| G3: Multi-transport paths            | Onion spans 3+ carrier types                        | Telegram → Matrix → QUIC → Bluetooth  |
| G4: Cover traffic                    | Indistinguishable from real traffic                 | Same envelope format, same timing     |
| G5: Deterministic route construction | Identical routes from identical inputs              | DRS-based, integer-only scoring       |
| G6: Hop latency                      | <200ms per relay hop                                | Measured decryption + forwarding time |
| G7: Route diversity                  | Maximum transport/trust/geo diversity               | Diversity score in route selection    |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can we build onion routing over heterogeneous social transport fabrics?**

Research confirms feasibility through:

- **Tor** demonstrates multi-hop onion routing over TCP (but single-transport)
- **Signal** uses forward-secrecy ratchets (but centralized relay)
- **Nostr** demonstrates relay federation (but no onion routing)
- **RFC-0853** provides the cryptographic primitives (X25519, HKDF-BLAKE3, ChaCha20-Poly1305)
- **RFC-0856** provides deterministic route selection compatible with onion construction

ORR extends these by combining onion routing with multi-transport overlay networking — something no existing system provides.

### WHY? — Why This Matters

Without ORR:

- Gateways can observe full source-destination pairs
- Traffic analysis reveals mission structure and participant graph
- Platform operators can correlate overlay traffic patterns
- No plausible deniability for relay participation
- Censorship targets can be identified by route analysis

ORR enables CipherOcto to provide **transport-level privacy** that is independent of carrier platform trustworthiness.

### Threat Model

ORR assumes adversarial capabilities:

| Adversary Capability           | Assumption                                 |
| ------------------------------ | ------------------------------------------ |
| Control of transport carriers  | Yes — platforms may log, censor, or modify |
| Control of some overlay relays | Yes — Sybil gateways are assumed           |
| Passive global observation     | Plausible — timing correlation possible    |
| Active manipulation of routes  | Yes — route poisoning assumed              |
| Compromise of relay keys       | Possible — forward secrecy mitigates       |
| Traffic analysis               | Yes — cover traffic mitigates              |

ORR does NOT protect against:

- Global passive adversary controlling all relays simultaneously
- End-to-end timing correlation with sub-millisecond precision
- Compromise of both source and destination simultaneously

## Specification

### 1. System Architecture

```mermaid
flowchart LR
    subgraph Source["Source Node"]
        S[Construct Onion]
    end

    subgraph EntryRelay["Entry Relay"]
        E1[Peel Layer 1]
        E2[Knows: Source + Next Hop]
    end

    subgraph MiddleRelay["Middle Relay"]
        M1[Peel Layer 2]
        M2[Knows: Prev Hop + Next Hop]
    end

    subgraph ExitRelay["Exit Relay"]
        X1[Peel Layer 3]
        X2[Knows: Prev Hop + Destination]
    end

    subgraph Destination["Destination Node"]
        D[Decrypt Payload]
    end

    S -->|Layer 3 envelope| E1
    E1 -->|Layer 2 envelope| M1
    M1 -->|Layer 1 envelope| X1
    X1 -->|Destination-layer envelope| D
```

### 2. Onion Route Structure

#### 2.1 OnionRoute

The top-level route descriptor:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct OnionRoute {
    /// Unique route identifier (BLAKE3-256 of route construction inputs)
    route_id: [u8; 32],
    /// Mission identifier (zero if not mission-scoped)
    mission_id: [u8; 32],
    /// Network epoch when route was constructed
    route_epoch: u64,
    /// Number of hops in the route
    hop_count: u16,
    /// Entry gateway identifier
    entry_gateway: [u8; 32],
    /// Exit gateway identifier
    exit_gateway: [u8; 32],
    /// Merkle root of layered route data
    layered_route_root: [u8; 32],
    /// Route construction timestamp (logical, not wall-clock)
    construction_timestamp: u64,
    /// Route flags (bitmask)
    flags: u64,
}
```

**Route ID Derivation (revised in v1.2.0):**

The route id preimage MUST bind the **ordered hop list**, every hop, in route order. A route id
that does not bind the middle hops is shared by two different routes, and therefore by two
different sets of derived session keys and nonces — a nonce-reuse path that needs no attacker.

```text
route_id = BLAKE3-256(
    "ocrypt:onion:v2:route_id"    ||   -- 24 bytes, ASCII
    mission_id                    ||   -- 32 bytes
    route_epoch                   ||   -- 8 bytes, big-endian
    hop_count                     ||   -- 2 bytes, big-endian
    entry_gateway                 ||   -- 32 bytes
    exit_gateway                  ||   -- 32 bytes
    construction_timestamp        ||   -- 8 bytes, big-endian
    layered_route_root                   -- 32 bytes, see §2.6 Route Commitment
)
```

Rules:

- The route id MUST be computed **only** from the preimage above.
- The preimage MUST include the layered route root, which commits to the **ordered** hop list
  (§2.6 Route Commitment). A hop list that differs in **any** position MUST produce a different
  `route_id`, and therefore different hop session keys and nonces at every hop index.
- The route id is **public** (§10 Replay Protection places it in the cleartext outer header). It
  MUST NOT be **sufficient** to derive any key: a public value such as the route id MAY be
  bound into a derivation as **context** — the `info` string — but the derivation's input
  keying material MUST be secret (§3 Layered Encryption Protocol, §3.3 Forward Secrecy).

#### 2.2 OnionHop

**Revised in v1.3.0 — the hop record is now a wire structure.** v1.2.0 gave `OnionHop` a
`Vec`-bearing field (`encrypted_payload_fragment`) and left the record's serialized size
undefined, while §3.1 and §10 described a different envelope. v1.3.0 defines exactly one
on-wire hop record, of a fixed size (354 bytes), and §2.7 Wire Format is its normative
definition. The
struct below is the **logical** view of that record: its field widths are normative, and the
**wire** field order is the one in §2.7.2, which is the only place the order is defined.

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
struct OnionHop {
    /// Hop index in the route (0 = entry, hop_count-1 = exit).
    /// **Cleartext and public**: the hop index discloses the relay's position and the route
    /// length to every observer of the envelope. See §2.3 Relay Knowledge Isolation.
    hop_index: u16,
    /// Relay gateway identifier
    relay_gateway: [u8; 32],
    /// Transport vector root of this hop, as published by the source (RFC-0856 §5.3).
    /// The relay recomputes its own hop leaf from this field and its gateway id
    /// (§2.6 Route Commitment); the field is authenticated by the hop MAC.
    transport_vector_root: [u8; 32],
    /// Encrypted next-hop instructions (only decryptable by this relay).
    /// 128 bytes = 96 bytes plaintext instructions + 16 bytes Poly1305 MAC tag +
    /// 16 bytes zero padding. See §2.7.3.
    encrypted_next_hop: [u8; 128],
    /// Hop-level MAC for integrity. Covers the fields of this record and the hop's own
    /// payload blob as received (ciphertext and tag); see §3.1 Encryption Construction
    /// step 2k.
    hop_mac: [u8; 32],
    /// Ephemeral public key for this hop's key derivation
    ephemeral_public_key: [u8; 32],
    /// Merkle inclusion path for this hop's leaf in the layered route root.
    /// Fixed 3 slots of 32 bytes, zero-padded; the number of significant slots is
    /// ceil(log2(hop_count)) and is derived from the public hop_count.
    /// Used by the relay to verify the route commitment (§2.6 Route Commitment) before
    /// forwarding. The path lives **here and nowhere else** — it is not part of the outer
    /// header. See §2.7.2 and §2.6.
    inclusion_path: [u8; 96],
}
```

**Removed in v1.3.0.** The v1.2.0 field `encrypted_payload_fragment: Vec<u8>` is **deleted**.
It was never populated (the shipped code leaves it empty) and it made the record's size
undefined on the wire. The hop's payload blob is not a separate field: it is the layer that
the relay receives and peels, and it is covered by the hop MAC as received — ciphertext and
tag — (§3.1 step 2k).

#### 2.3 Relay Knowledge Isolation

Each relay class has strictly bounded knowledge. **Revised in v1.3.0:** the table now agrees
with §3.2 Decryption at Each Relay on two points that v1.2.0 stated differently — whether the
entry relay learns the source, and whether a relay learns its own position.

| Relay Type   | Knows                                                                                                                                                                       | Does NOT Know                                                              |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Entry Relay  | Its own hop record; the next hop's gateway id; the transport address it received the envelope from (a transport-level peer address, **not** an onion-level source identity) | Destination, payload, route length, source identity, the intermediate hops |
| Middle Relay | Its own hop record; the previous hop; the next hop                                                                                                                          | Source, destination, payload, the route beyond the next hop                |
| Exit Relay   | Its own hop record; the previous hop; the destination gateway id; the destination layer's ephemeral public key                                                              | The payload, the destination's identity keys, the source, the earlier hops |
| Destination  | The payload; the layered route root; the descriptor's copies of the header's fields                                                                                         | The source (if anonymous), the route, the relay identities                 |

**Invariant:** No relay possesses both source and destination information simultaneously.

**What is public, stated once.** Two things in the onion are public by construction and the
tables above say so rather than implying otherwise:

- **The relay's position.** `hop_index` is a cleartext field of the hop record (§2.7.2), so
  every observer of the envelope — and every relay that handles it — learns the hop's index in
  the route and the route length. The v1.2.0 claim that a middle relay does not know its
  position was false as written (it contradicted §2.2). v1.3.0 states the position as public.
  The position is a property of the route, not of the payload, and it is the same fact that
  the route commitment and the `route_id` already bind in the cleartext.
- **The source's transport peer.** A relay sees the transport address it received the envelope
  from. That is a property of the transport, not of the onion: the envelope carries no source
  identity field, so no relay learns the source's identity **from the onion**.

#### 2.4 Error Types

```rust
#[derive(Clone, Debug)]
enum OrrError {
    InvalidHopIndex { index: u16, max: u16 },
    MacVerificationFailed { hop_index: u16 },
    DecryptionFailed { hop_index: u16 },
    ReplayDetected { route_id: [u8; 32], sequence: u64 },
    RouteExpired { route_id: [u8; 32], epoch: u64 },
    InvalidRouteCount { expected: u16, actual: u16 },
    TransportFallbackExhausted { hop_index: u16 },
    CoverTrafficGenerationFailed { reason: String },
    DomainIsolationViolation { source_domain: [u8; 32], target_domain: [u8; 32] },
    ForwardSecrecyViolation { detail: String },
    /// Added in v1.3.0: the envelope's protocol version is not one this peer implements
    UnsupportedProtocolVersion { version: u16 },
    /// Added in v1.3.0: the source detected a repeated message id for a route and refused
    /// to emit (see §10 Replay Protection)
    MessageIdCollision { route_id: [u8; 32], message_id: [u8; 32] },
}
```

#### 2.5 Cover Policy

```rust
#[derive(Clone, Debug)]
#[repr(C)]
enum CoverPolicy {
    /// Constant rate: minimum envelopes per time period
    Constant { min_rate: u32 },
    /// Proportional: cover traffic as ratio of real traffic (basis points, 100 = 1%)
    Proportional { ratio: u16 },
    /// Burst matching: cover traffic during detected bursts
    Burst { sensitivity: u8 },
    /// Disabled: no cover traffic (testing only)
    Disabled,
}
```

#### 2.6 Route Commitment

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct RouteCommitment {
    /// BLAKE3-256 of relay sequence
    relay_hash: [u8; 32],
    /// BLAKE3-256 of transport vectors
    transport_hash: [u8; 32],
    /// BLAKE3-256 of diversity scores
    diversity_hash: [u8; 32],
    /// Merkle root over the ordered hop list (see below)
    layered_route_root: [u8; 32],
    /// Network epoch
    epoch: u64,
    /// Final commitment = BLAKE3-256("ocrypt:onion:v2:route_commitment" ||
    ///                                relay_hash || transport_hash || diversity_hash ||
    ///                                layered_route_root || epoch_be)
    commitment: [u8; 32],
}
```

**Ordered hop commitment (revised in v1.2.0).** The route commitment is only a commitment if it
is checked. This subsection defines the data it commits to and the checks.

Hop leaf (one per hop, in route order — entry first, exit last):

```text
hop_leaf[i] = BLAKE3-256(
    "ocrypt:onion:v2:hop_leaf"  ||   -- 24 bytes, ASCII
    relay_gateway[i]            ||   -- 32 bytes
    transport_vector_root[i]          -- 32 bytes
)
```

Layered route root — a Merkle tree over the ordered hop leaves:

- Level 0 is the list `hop_leaf[0..hop_count-1]`, in route order.
- **Tree shape rule (revised in v1.3.0).** If a level holds an **odd** number of nodes, the
  **last node is duplicated** and the level continues with `n + 1` nodes. Nothing else is
  padded: a level is **not** padded to a power of two. The v1.2.0 wording ("so that every level
  is a power of two") was false for `hop_count` 5 and 6, and two implementations that padded
  differently would compute different roots and different `route_id`s with no internal check
  able to detect it.
- An internal node is `BLAKE3-256(left || right)`.
- The root is the single node of the final level. For `hop_count == 1` the root is the leaf
  itself.
- The tree is **order-sensitive**: the leaf order is the route order.

**Inclusion path (revised in v1.3.0 — the path computation is now exact).**

- The path of leaf `i` is the sequence of sibling hashes collected bottom-up while walking
  from `hop_leaf[i]` to the root.
- **Sibling rule.** At each level, the sibling of the node at index `j` is the node at index
  `j XOR 1` **of that level's padded node array** (the array as it exists after the odd-level
  duplication above). The parent of the node at index `j` is therefore the node at index
  `j >> 1` of the next level up.
- **Direction.** The direction is **encoded in the leaf index**, not in a path byte: whether
  the sibling sits to the left or to the right of the current node is exactly the low bit of
  the node's index at that level. No direction byte is carried on the wire.
- **Significant length.** The number of significant slots is
  `path_length = ceil(log2(hop_count))`, which is **0** for `hop_count == 1`, **1** for
  `hop_count == 2`, **2** for `hop_count == 3` and `4`, **3** for `hop_count` 5 to 8. This
  formula is correct for every permitted hop count (1 to 8). The significant length is
  derived **only** from the public `hop_count`; unused slots of the fixed three-slot field
  (§2.7.2) MUST be ignored by a verifier, and their content MUST be zero on the wire.
- **Recomputation (normative pseudocode).** A relay recomputes the root from its leaf and its
  path as follows:

```text
node   = hop_leaf[i]                  -- recomputed by the relay, see below
index  = i
for each path entry p, bottom-up:
    if (index mod 2) == 0:  node = BLAKE3-256(node || p)   -- sibling is on the right
    else:                  node = BLAKE3-256(p || node)   -- sibling is on the left
    index = index >> 1
root = node
```

The recomputed root MUST equal the `layered_route_root` in the outer header (§2.7.1).

Commitment computation:

```text
relay_hash      = BLAKE3-256(hop_leaf[0] || hop_leaf[1] || ... || hop_leaf[hop_count-1])
transport_hash  = BLAKE3-256(tvr[0] || tvr[1] || ... || tvr[hop_count-1])
diversity_hash  = BLAKE3-256( for each hop in order:
                             transport_score(u64 BE) || geo_score(u64 BE) ||
                             trust_score(u64 BE)   || org_score(u64 BE)   ||
                             temporal_score(u64 BE) )
commitment      = BLAKE3-256(
    "ocrypt:onion:v2:route_commitment" ||   -- 32 bytes, ASCII
    relay_hash || transport_hash || diversity_hash || layered_route_root ||
    epoch (8 bytes, big-endian))
```

**Revised in v1.3.0 — the diversity score width.** The v1.2.0 text said the per-hop diversity
scores are "4-byte big-endian integers", but the value it published for `diversity_hash` was
computed over **8-byte** big-endian integers. Two implementations following the text disagreed
with the document's own vector. v1.3.0 pins the width to **8 bytes, big-endian**, and §Test
Vectors prints the exact preimage bytes so the digest is reproducible from the text.

**The transport hash and the header's transport vector root are the same object.**
`transport_hash` above and the `transport_vector_root` field of the outer header (§2.7.1) are
the **same 32 bytes**: `BLAKE3-256(tvr[0] || ... || tvr[hop_count-1])`. The header carries a
copy so that the route's transport binding can be read before any decryption; the commitment
carries it because the commitment is computed over it. There is exactly one value, not two.

**Verification — who checks, where, and what a mismatch does.** The commitment MUST be
verified by the following parties, at the following points. A relay MUST NOT forward an
envelope whose commitment check fails, and MUST NOT distinguish the failure to the sender.

| Party       | When                                                                                                     | What it checks                                                                                                                                                                                                                                                                                                          | On mismatch                                               |
| ----------- | -------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Source      | At construction, before the envelope is emitted                                                          | It recomputes the `layered_route_root` from the hop list it selected and checks it against the root it places in the outer header, and recomputes `commitment` over that list                                                                                                                                           | Abort construction; do not emit                           |
| Each relay  | At its own hop, **after** the hop MAC verifies and the instructions are decrypted, **before** forwarding | It recomputes its own `hop_leaf` from its own gateway id and the `transport_vector_root` field of its own hop record (§2.7.2, authenticated by the hop MAC), recomputes the root from that leaf and its `inclusion_path` (§2.6 Route Commitment), and compares the result with `layered_route_root` in the outer header | Drop the envelope; do not forward; do not reply           |
| Destination | After the destination layer is opened                                                                    | It compares the descriptor's `route_id`, `message_id`, `dest_ephemeral_public` and `layered_route_root` (§2.7.4) with the outer header's copies                                                                                                                                                                         | Reject the payload; treat the envelope as unauthenticated |

**The route commitment does not travel on the wire in v1.3.0 (added in v1.3.0).** The
commitment is computed by the source over the hop list the source selected, and no party on
the path holds that hop list, so no party could recompute it — a commitment carried in the
envelope would authenticate a value nobody can check. v1.3.0 therefore keeps the commitment
out of the outer header (§2.7.1) and out of the destination descriptor (§2.7.4), and the
destination checks the **layered route root** instead: the root is bound into the `route_id`
(§2.1 OnionRoute), and the `route_id` is an input to every key derivation, so a mismatched
root is a mismatched key and the destination layer does not open.

**What the commitment is, and what it is not (revised in v1.3.0 — stated plainly).** The
v1.2.0 table implied that a successful commitment check meant the route was trustworthy. It
does not, and v1.3.0 says so instead of leaving the impression standing.

- **The source chooses the route**, and therefore chooses the `layered_route_root` and the
  commitment. The commitment is computed _by_ the source over values _it_ selected.
- Consequently a relay's check is a **self-consistency check**: it confirms that the hop
  record it holds, the transport vector root it decrypted and the inclusion path it holds
  agree with the root the source published in the same envelope, and that the root is bound
  into the `route_id` — and hence into the keys the relay just used. It does **not** tell the
  relay that the route is honest, that the next hop is the gateway the source intended, or
  that the source is not colluding with a poisoned route.
- The **destination** can conclude exactly one thing: that the envelope it holds is internally
  consistent — the `route_id`, the `message_id`, the destination ephemeral key and the root
  in the authenticated descriptor (§2.7.4) are the ones in the header it was handed. The
  destination **cannot** recompute the commitment, because it does not hold the hop list, the
  transport vectors or the diversity scores; it does not even receive the commitment, which
  does not travel on the wire (see above); and it **cannot** verify anything it was not told.
- **Route poisoning is therefore not defeated by §2.6.** The controls against it are: the
  deterministic route selection of RFC-0856 (§8 Route Construction via DRS), which any node
  can recompute and audit; the mission-scoped onion domain of §7, which is the destination's
  own policy control; and the AEAD integrity of every layer, which makes a substituted hop
  fail to authenticate rather than pass silently.
- The security properties the onion actually provides come from the layered AEAD, the hop MAC,
  the `route_id` binding the ordered hop list into every key derivation, and the destination
  layer — not from the commitment. The commitment's job is **route consistency**, and it is
  stated as such.

The `inclusion_path` of hop `i` is the sequence of sibling hashes collected bottom-up while
walking from `hop_leaf[i]` to the root, computed by the rules above (§2.6 Route Commitment).
It is transmitted in the fixed three-slot field of the hop record (§2.7.2), unused slots
zero-filled, and the significant length is derived from the public `hop_count` alone. **The
path lives in the hop record and nowhere else** — it is not a field of the outer header, and
the v1.2.0 text that listed it there is removed by this revision.

Because `layered_route_root` is inside the `route_id` preimage (§2.1 OnionRoute) and
`route_id` is an input to every key derivation (§4 Session Key Derivation), substituting a hop,
reordering the hops, or altering a transport vector changes the root, therefore the route id,
therefore the session key — and the envelope fails to authenticate.

### 2.7 Wire Format

**Added in v1.3.0.** v1.2.0 described the envelope in prose, in four places that did not agree:
§2.1 and §2.2 (the structures), §3.1 step 3 (the assembly) and §10 (the replay check). There
was no serialization, no field order, no offset, no size, and no version on the wire. This
subsection is the **single normative definition** of the on-wire form of an ORR envelope.
Every other section refers to it; none of them defines a second one.

**Serialization rule.** All integers are **big-endian**. Every field is fixed width. There is
**no alignment padding**: a structure's serialized length is the sum of its field widths, and a
parser MUST NOT insert or skip alignment bytes. Byte strings are copied verbatim. There are no
length prefixes: every length is implied by the structure the field appears in.

**Three structures and one envelope.**

```mermaid
graph LR
    H["Outer header (172 B, cleartext)"] --> R["Hop record (354 B)"]
    R --> B["Layered payload blob"]
    B --> N["Next hop record + inner blob"]
    N --> D["Destination descriptor (encrypted to the destination)"]
```

#### 2.7.1 Outer header

The outer header is cleartext and travels with the envelope at every hop, including to the
destination. It is **172 bytes**.

| Offset | Length | Field                   | Type       | Description                                                                  |
| ------ | ------ | ----------------------- | ---------- | ---------------------------------------------------------------------------- |
| 0      | 32     | `route_id`              | `[u8; 32]` | Route identifier (§2.1 OnionRoute)                                           |
| 32     | 32     | `message_id`            | `[u8; 32]` | Per-message identifier (§10.1 Message identifier uniqueness)                 |
| 64     | 32     | `layered_route_root`    | `[u8; 32]` | Merkle root of the ordered hop leaves (§2.6 Route Commitment)                |
| 96     | 2      | `protocol_version`      | `u16`      | Onion protocol version (§2.7.6); `0x0103` for this revision                  |
| 98     | 2      | `hop_count`             | `u16`      | Number of relay hops in the route (1 to 8)                                   |
| 100    | 32     | `dest_ephemeral_public` | `[u8; 32]` | Destination layer's ephemeral public key (§3.1 step 1b, §2.7.4)              |
| 132    | 32     | `transport_vector_root` | `[u8; 32]` | Route-level transport vector root; the same bytes as `transport_hash` (§2.6) |
| 164    | 8      | `freshness_witness`     | `u64`      | This message's per-route counter (§10.1); the relay's replay high-water mark |

**The header size is 172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8.

**What the header does not carry, stated once.**

- The **route commitment** does **not** travel on the wire in v1.3.0. It is a construction-time
  artifact of §2.6 Route Commitment, computed by the source over the hop list it selected; no
  party on the path can recompute it, so putting it in the envelope would authenticate a value
  nobody could check. The header carries the `layered_route_root` instead, which the relay and
  the destination **can** check (§2.6, §3.2 step 14).
- The **per-hop inclusion paths** are not header fields. They live in the hop record (§2.7.2)
  and nowhere else.
- The **hop index** is not a header field. It lives in the hop record (§2.7.2) and nowhere else.

**The protocol version is at offset 96, not at offset 0.** The version is the fifth field of
the header, and a peer reads it at a fixed offset (§2.7.6). A peer MUST check that the
envelope is at least 100 bytes long before it reads the version and the hop count.

**The destination layer's ephemeral public key is on the wire (revised in v1.3.0).** The v1.2.0
destination layer was unopenable: the destination derived `dest_shared` from
`dest_ephemeral_public`, and that value was never transmitted, so the destination could not
compute `dest_key` and could not open the layer at all. v1.3.0 puts
`dest_ephemeral_public` in the outer header, where the destination reads it before deriving
anything.

**Who learns it — stated plainly (revised in v1.3.0).** The outer header is cleartext, so
**every** relay and every passive observer of the envelope sees `dest_ephemeral_public`. It is
**not** hidden, and this revision does not claim that it is.

- The value is an ephemeral public key, not the destination's static key. A party that wants to
  derive `dest_key` needs the destination's **static private** key, which no relay holds. So
  the ephemeral key by itself reveals nothing to a relay about the destination's identity
  keys.
- The **exit relay learns the destination's identity anyway**, and it must: it reads the
  destination's gateway id out of its own instruction block in order to forward the envelope
  (§3.2 step 13), and it forwards the envelope to that gateway. The exit therefore knows
  **which gateway the message is for**. The ephemeral public key adds no identity link to the
  exit — the exit already has the stronger fact — and it is a per-message value that is not
  linkable to the destination's static key.
- What the ephemeral key **does** leak, to the exit and to a passive observer alike, is the
  fact that _this envelope carries a destination layer_, and a stable-per-message value that
  lets an observer correlate two envelopes that carry the **same** destination layer (which is
  one envelope). It does not correlate envelopes of different messages, because the value is
  derived per message from the source's per-message ephemeral key (§3.3 Forward Secrecy).
- The **intermediate relays** learn the existence of a destination layer and nothing more: they
  do not learn the destination's gateway id (it is inside the layer they cannot open) and they
  do not learn the destination's identity.

The residual leak is stated in §Security Considerations → Traffic Analysis.

#### 2.7.2 Hop record

The hop record is the cleartext descriptor of one hop. It is **354 bytes**. It is the wire
form of the structure in §2.2 OnionHop; the field order below is normative.

| Offset | Length | Field                   | Type        | Description                                                             |
| ------ | ------ | ----------------------- | ----------- | ----------------------------------------------------------------------- |
| 0      | 2      | `hop_index`             | `u16`       | Hop index in route order; 0 = entry, `hop_count - 1` = exit. **Public** |
| 2      | 32     | `relay_gateway`         | `[u8; 32]`  | Gateway id of this hop                                                  |
| 34     | 32     | `transport_vector_root` | `[u8; 32]`  | Transport vector root of this hop, as published by the source           |
| 66     | 32     | `ephemeral_public_key`  | `[u8; 32]`  | Ephemeral public key for this hop's key agreement                       |
| 98     | 96     | `inclusion_path`        | `[u8; 96]`  | 3 slots of 32 bytes; `ceil(log2(hop_count))` significant, rest zero     |
| 194    | 128    | `encrypted_next_hop`    | `[u8; 128]` | 96-byte instruction ciphertext ‖ 16-byte tag ‖ 16 zero bytes (§2.7.3)   |
| 322    | 32     | `hop_mac`               | `[u8; 32]`  | Hop MAC over this record's fields and this hop's payload blob           |

**The hop record size is 354 bytes**: 2 + 32 + 32 + 32 + 96 + 128 + 32.

**The shipped code and this field.** The shipped code fills
`transport_vector_root` with a **local** computation over the transport vector
(`compute_transport_vector_root` in `crates/octo-network/src/orr/onion.rs`), not with the value
the source published under RFC-0856 §5.3. The byte-level encoding of that published root is
one of the items deferred to the second pass (§Adversarial Review), so the two are not yet
required to agree; the field's width, position and role here are.

**Where each piece of the envelope lives, stated once.**

- The **outer header** (§2.7.1) travels in the cleartext with every envelope.
- The **hop record** of the _current_ hop is the only hop record in the cleartext at any
  time; the records of the later hops are carried **inside** the layered payload blob (§2.7.5),
  each encrypted under the session key of the hop **in front of** it — the record of hop
  `i+1` travels inside hop `i`'s payload blob, so only hop `i` can read it. A relay therefore
  sees its own record and, after peeling, the next hop's record — and no other (§2.3 Relay
  Knowledge Isolation).
- The **inclusion path** lives in the hop record and **nowhere else**. It is not a field of
  the outer header.
- The **hop index** lives in the hop record and **nowhere else**. It is not a field of the
  outer header. A relay learns its own index from its own record; §10 Replay Protection uses
  that index, not an outer-header field.

#### 2.7.3 Next-hop instruction block

The next-hop instruction block is the **plaintext** that is encrypted into
`encrypted_next_hop`. It is **96 bytes**, fixed.

| Offset | Length | Field              | Type       | Description                                                       |
| ------ | ------ | ------------------ | ---------- | ----------------------------------------------------------------- |
| 0      | 32     | `next_gateway`     | `[u8; 32]` | Gateway id of the **next** hop — the **destination** at the exit  |
| 32     | 2      | `transport_type`   | `u16`      | Transport type of this hop's forwarding transport (RFC-0850)      |
| 34     | 32     | `domain_id`        | `[u8; 32]` | Domain id of this hop's forwarding transport                      |
| 66     | 2      | `priority`         | `u16`      | Forwarding priority of this hop's transport                       |
| 68     | 1      | `bandwidth_class`  | `u8`       | Bandwidth class of this hop's transport                           |
| 69     | 1      | `censorship_score` | `u8`       | Censorship-resistance score of this hop's transport               |
| 70     | 26     | `reserved`         | `[u8; 26]` | **MUST** be all zero on the wire and **MUST** be verified as zero |

**What the block carries, stated once (added in v1.3.2).** The block carries **two** things
about the onward hop, and they come from different places:

- `next_gateway` is the **next hop's** gateway id. At the **exit** hop there is no next relay:
  the next hop is the **destination**, and `next_gateway` is the destination's gateway id.
  The exit learns the destination's gateway id from this block and forwards the envelope
  there (§3.2 steps 13 and 16).
- The transport fields are **this hop's own forwarding transport** — the transport this hop
  uses to forward onward, and the same vector the route's hop leaf binds (§2.6). The relay
  does **not** take the next hop's transport from this block; it takes the transport it
  forwards over, and the root it checks its leaf against from its own hop record
  (§2.7.2, §3.2 step 14).

**This layout is the shipped code's layout, and the shipped code's layout is normative for the
corrected design.** The 96-byte block is exactly what
`crates/octo-network/src/orr/onion.rs` builds in `build_next_hop_instructions` and parses in
`parse_next_hop_instructions`, at the constant `NEXT_HOP_INSTRUCTIONS_SIZE = 96`. The fields
above, their order and their widths are those two functions'. The parts of the shipped code
that are **not** normative, and that the code change of §Key Files to Modify must fix, are
stated at the end of this subsection.

**The block does not carry the transport vector root.** §2.6 Route Commitment requires a relay
to recompute its own `hop_leaf`, and the leaf binds the transport vector root of that hop. In
v1.3.0 the relay takes the root from **its own hop record** (`transport_vector_root`, offset
34 of §2.7.2) — a value that the hop MAC authenticates (§3.1 step 2k) — and not from the
decrypted block. This keeps the instruction block at the 96 bytes the code already uses, and
it keeps the root check possible: a relay that rewrites the root in its own record fails the
hop MAC and drops the envelope before the commitment check even runs.

**The reserved region.** The 26 trailing bytes are reserved. On the wire they MUST be zero.
A relay MUST verify that they are zero and MUST drop the envelope if they are not. The bytes
are additionally covered by the hop MAC (§3.1 step 2k), so a non-zero reserved region is a
protocol violation, not merely a malleability. The shipped `parse_next_hop_instructions` does
**not** check the reserved bytes, so the code is not conformant on this point.

**The encrypted form.** `encrypted_next_hop` is **128 bytes**:

| Offset | Length | Content                                                       |
| ------ | ------ | ------------------------------------------------------------- |
| 0      | 96     | ChaCha20-Poly1305 ciphertext of the 96-byte instruction block |
| 96     | 16     | Poly1305 tag                                                  |
| 112    | 16     | **Padding, MUST be zero**                                     |

The tag is the last 16 bytes of the AEAD output; the **16 bytes after the tag are padding**.
They are required: they make the on-wire field a fixed 128 bytes, which is the width the
shipped code uses (`ENCRYPTED_INSTRUCTIONS_SIZE = 128`). They MUST be zero, they MUST be
covered by the hop MAC, and **a relay MUST verify that they are zero and drop the envelope if
they are not** — the padding is part of the field the MAC authenticates, so a non-zero
padding is a protocol violation and not a mere malleability.

**What the shipped code does and does not do (verified against the tree).**

- `crates/octo-network/src/orr/onion.rs` encrypts the 96-byte block, appends the 16-byte tag,
  and pads the result to `ENCRYPTED_INSTRUCTIONS_SIZE = 128` with zeros — the widths above are
  the code's.
- The code's `peel_layer` decrypts only the first 112 bytes (ciphertext ‖ tag) and **ignores the
  16 padding bytes**: it does not verify that they are zero. **The code is not conformant with
  the padding rule above.**
- The code's `parse_next_hop_instructions` returns the next gateway and the transport vector,
  and does not verify the reserved region. **The code is not conformant with the reserved rule
  above.**
- The code's hop MAC (§4.1) is an unkeyed BLAKE3 over a different preimage, and the code's
  MAC comparison is not constant time. **The code is not conformant with §3.1 step 2k or
  §4.1.**

#### 2.7.4 The destination descriptor (`DestinationLayer`)

The destination layer's plaintext is a **descriptor**, not the bare payload. It is
`132 + payload_length` bytes.

| Offset | Length | Field                   | Type       | Description                                             |
| ------ | ------ | ----------------------- | ---------- | ------------------------------------------------------- |
| 0      | 32     | `route_id`              | `[u8; 32]` | Route identifier — cross-checked against the header     |
| 32     | 32     | `message_id`            | `[u8; 32]` | Message identifier — cross-checked against the header   |
| 64     | 32     | `dest_ephemeral_public` | `[u8; 32]` | Ephemeral public key — cross-checked against the header |
| 96     | 32     | `layered_route_root`    | `[u8; 32]` | Layered route root — cross-checked against the header   |
| 128    | 4      | `payload_length`        | `u32`      | Length of the payload in bytes                          |
| 132    | N      | `payload`               | `[u8; N]`  | The application payload                                 |

**Where it travels.** The descriptor is the plaintext of the **destination layer**, the
innermost AEAD operation of the onion, keyed by `dest_key` and nonce
`nonce_destination` (§3.1 step 1). It therefore travels **encrypted**, at the bottom of the
layered payload blob (§2.7.5). The exit relay peels its own layer, forwards what it peeled,
and never sees the descriptor's plaintext.

**What the destination receives.** Exactly three things:

1. the outer header's `route_id`;
2. the outer header's `message_id`;
3. the descriptor, once it has opened the destination layer.

The destination uses the header's `route_id` and `message_id` to derive `dest_key` and
`nonce_destination` (§3.2), and the header's `dest_ephemeral_public` to compute `dest_shared`.
It then cross-checks the descriptor's copies of `route_id`, `message_id`,
`dest_ephemeral_public` and `layered_route_root` against the header's copies (§3.2). The
descriptor's copies are authenticated — they are inside the AEAD ciphertext under `dest_key` —
so the comparison authenticates the header's copies.

**What the destination does NOT receive (revised in v1.3.0).** The destination is **not**
given the hop descriptors and the inclusion paths:

- the **hop records** of any hop, including the exit hop's, are inside the payload layers,
  which are encrypted to the hop that owns them; the destination opens none of them;
- the **inclusion paths** are a field of the hop records (§2.7.2) and travel nowhere else;
- the destination therefore **cannot** recompute the layered route root, and it does not try:
  the root it receives is the one it cross-checks against the header, not one it recomputes.

This is a deliberate property, not an omission: a destination that could recompute the root
would have to hold the hop list, and holding the hop list is what the onion exists to prevent.

#### 2.7.5 Envelope assembly and sizes

**Assembly (the normative replacement for v1.2.0 §3.1 step 3).** With `H = hop_count`, the
source builds from the inside out:

```text
dest_layer = AEAD_dest(dest_key, nonce_destination, destination_descriptor)   -- §3.1 step 1
blob[H-1]  = AEAD_payload(session_key[H-1], nonce_payload[H-1], dest_layer)
for i = H-2 down to 0:
    blob[i] = AEAD_payload(session_key[i], nonce_payload[i], record[i+1] || blob[i+1])
envelope at hop 0 = outer_header (172 bytes) || record[0] (354 bytes) || blob[0]
```

where `record[i]` is the hop record of §2.7.2 and `blob[i]` is the **payload blob** of
§3.1 step 2j — the two names are the same object. A relay at hop `i` receives
`outer_header || record[i] || blob[i]`, peels `blob[i]` to obtain `record[i+1] || blob[i+1]`,
and forwards `outer_header || record[i+1] || blob[i+1]`.

**Why the next hop's record travels inside the blob.** The envelope carries no length
prefixes (§2.7 Wire Format), and the payload's length is not known to a relay before it
decrypts the innermost layer. A relay therefore cannot know where the next hop's record
starts unless the record is inside the ciphertext it is already able to open. The nesting
above is the only arrangement in which a relay can find the next record, and it is what
§3.1 step 2j now says.

**Sizes.**

```text
blob[H-1] length = 132 + payload_length + 32
blob[i]  length = 354 + blob[i+1] length + 16          (for i < H-1)

envelope length at hop 0
    = 172 + 354 * H + 132 + payload_length + 32 + 16 * (H - 1)
    = 320 + 370 * H + payload_length
```

For the maximum route (`H = 8`) and the maximum payload (65536 bytes) the envelope is
**68816 bytes**, which exceeds the largest carrier ceiling RFC-0850 defines. §2.7.7 states
the bound that keeps an envelope inside its carrier's ceiling and what a source does when the
bound is exceeded.

#### 2.7.6 Protocol version and version gating

The outer header's `protocol_version` field (offset 96, §2.7.1) is the **onion protocol
version**: a `u16`, big-endian, whose value is `0x0103` for this revision (major 1, minor 3).
The encoding is `(major << 8) | minor`.

- A peer MUST read the version **before any decryption**. The field is at a fixed offset, so
  the peer first checks that the envelope is at least 100 bytes long, then reads the two bytes
  at offset 96.
- A peer that does not implement the version MUST drop the envelope and MUST count it as an
  **unsupported-version drop** — a distinct outcome from a MAC failure, a commitment failure
  or an oversize drop.
- The version a peer MUST accept is the one it implements. A v1.3.0 peer accepts
  `0x0103`. It MUST NOT accept a version it does not implement, and MUST NOT attempt to parse
  the rest of the envelope.
- **§Compatibility's version-gated drop keys off exactly this field** — the onion's own
  `protocol_version` at offset 96 of the outer header. No other field, and no other field of
  another envelope, is the onion's version.
- The RFC-0850 carrier envelope has its **own** `version` field, and it is a **different**
  field with a **different** meaning: it versions the DOT envelope, not the onion inside it.
  The onion's version gate MUST NOT key off the carrier's. An implementation MUST NOT use
  `NodeEnvelope::verify_version` (RFC-0871) for this purpose: that check is over the carrier
  envelope, and using it as the onion's gate would accept a v1.2.0 onion inside a current
  carrier envelope and mis-parse it.

#### 2.7.7 Carrier ceiling, the oversize rule, and fragmentation

RFC-0850 §3.3 defines a per-carrier maximum payload (`max_payload_bytes`), from 512 bytes
(IRC, BLE) through 4096 (Telegram) to 65536 (Matrix, Nostr, Signal, WhatsApp, WebRTC). The
DOT envelope itself occupies a fixed **282 bytes** of that budget (the serialized RFC-0850
`DeterministicEnvelope` without its payload).

**The bound.**

```text
DOT_OVERHEAD      = 282 bytes
ONION_OVERHEAD(H) = 320 + 370 * H                              -- everything but the payload

MAX_PLAINTEXT(route) = min over the route's hops i of
                       ( carrier_max_payload(i) - DOT_OVERHEAD - ONION_OVERHEAD(H) )
```

`carrier_max_payload(i)` is the ceiling of the transport named by hop `i`'s transport vector,
from the RFC-0850 §3.3 table. For the largest carrier RFC-0850 defines (65536 bytes) and the
longest permitted route (`H = 8`), `MAX_PLAINTEXT` is **61974 bytes**.

**What a source MUST do (drop, never truncate, never fragment silently).**

- A source MUST compute `MAX_PLAINTEXT` for the route before constructing an envelope.
- If the payload exceeds `MAX_PLAINTEXT`, the source **MUST drop the message**: it MUST NOT
  truncate the payload, MUST NOT emit a partial onion, MUST NOT shorten the route to make it
  fit without the route being re-selected and re-committed, and MUST NOT fragment the onion
  itself.
- A source MUST NOT select a hop whose carrier cannot carry the onion at all: a carrier whose
  ceiling is below `DOT_OVERHEAD + ONION_OVERHEAD(1) = 282 + 690 = 972` bytes cannot carry a
  one-hop onion, and such a transport MUST be excluded from onion routes by route selection
  (RFC-0856).

**What a relay MUST do.**

- A relay MUST drop an envelope whose measured size exceeds the ceiling of the carrier it was
  received on, **before any decryption**, and MUST count it as an **oversize drop** — not as
  an attack, and not as a MAC failure.
- A relay MUST drop an envelope whose declared `hop_count` is 0 or greater than 8 (§3.4
  Protocol Bounds), before any decryption.

**Fragmentation.**

- The onion blob itself **MUST NOT** be fragmented by ORR. There is no onion-level
  fragmentation, no onion-level reassembly, and no onion-level fragment header.
- The **DOT envelope** that carries the onion MAY be fragmented by the transport layer per
  RFC-0850 §9 Envelope Fragmentation. Reassembly MUST complete before the onion is handed to
  a relay, so that a relay always sees a whole envelope and the bounds above are checkable.

### 3. Layered Encryption Protocol

#### 3.1 Encryption Construction (Source Side)

**Revised in v1.2.0.** This subsection replaces the v1.1.0 construction, which encrypted the
payload fragment and the next-hop instructions with the **same session key and the same
nonce**. Under ChaCha20-Poly1305 a reused `(key, nonce)` pair reuses the keystream and the
Poly1305 one-time key, so the entry relay could recover the first bytes of the destination
payload from the two ciphertexts it holds. The construction below therefore uses **one AEAD
per message purpose** with **domain-separated nonces**.

The onion is built from the innermost layer outward. There are `hop_count + 1` layers: one
destination layer plus one layer per relay hop.

```text
0. Preconditions
   a. The source holds source_onion_secret (32 bytes, secret, source-local; see §3.3 Forward Secrecy)
   b. The source holds the destination's advertised static X25519 public key
   c. message_id is a fresh 32-byte identifier for this message on this route (§10 Replay Protection)
   d. route_id is computed as in §2.1 OnionRoute (it binds the ordered hop list)

1. Destination layer (innermost)
   a. dest_ephemeral_private = HKDF-BLAKE3(salt="ocrypt:onion:v2:ephemeral",
                                ikm=source_onion_secret,
                                info="ocrypt:onion:v2:ephemeral" || 0xFFFF(u16 BE) ||
                                     route_id || message_id, length=32)
   b. dest_ephemeral_public = X25519_base(dest_ephemeral_private)
      The value MUST be placed in the outer header (§2.7.1, offset 100). Without it the
      destination cannot compute dest_shared and the layer is unopenable — the v1.2.0 defect.
   c. dest_shared = X25519(dest_ephemeral_private, destination_static_public)
      The source MUST reject a dest_shared that is all zero (small-order point check,
      §3.3 Forward Secrecy).
   d. dest_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:destination", ikm=dest_shared,
                             info="ocrypt:onion:v2:destination" || route_id || message_id, length=32)
   e. nonce_destination = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination", ikm=dest_key,
                             info="ocrypt:onion:v2:nonce:destination" || route_id || message_id, length=12)
   f. destination_descriptor = route_id(32) || message_id(32) || dest_ephemeral_public(32) ||
                               layered_route_root(32) || payload_length(u32 BE) || payload
                                                                          -- §2.7.4
      The descriptor carries no hop descriptor and no inclusion path: the destination is
      never given the route (§2.7.4). The route commitment does not travel on the wire.
   g. destination_layer = ChaCha20-Poly1305(dest_key, nonce_destination, destination_descriptor,
                             aad = "ocrypt:onion:v2:aad" || 0xFFFF(u16 BE) || route_id ||
                                   message_id || 0x02)
   h. The destination layer is the INNERMOST layer: it is the only layer the destination can
      open. The exit relay peels its own layer and forwards the still-encrypted destination
      layer onward; it never sees the plaintext.
      The exit relay MUST forward the outer header together with the destination layer: the
      destination needs the header's route_id and message_id to derive dest_key and to build
      the AAD, and the header's values are what the destination cross-checks the descriptor
      against (§2.7.4).

2. For each hop i = hop_count-1 down to 0 (exit first, entry last):
   (`inner_layer` is defined by step 2j below; it is the destination layer at the exit and
   the next hop's record concatenated with the next hop's payload blob everywhere else)
   a. ephemeral_private[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:ephemeral",
                                ikm=source_onion_secret,
                                info="ocrypt:onion:v2:ephemeral" || i(u16 BE) || route_id ||
                                     message_id, length=32)
      The ephemeral private key MUST be fresh for every message and MUST NOT be derivable
      from public data. `route_id` and `message_id` are public and are bound into this
      derivation as **context only**: the derivation's input keying material is the secret
      `source_onion_secret`, so public values are never **sufficient** to produce the key
      (§3.3 Forward Secrecy).
   b. ephemeral_public[i] = X25519_base(ephemeral_private[i])
   c. shared_secret = X25519(ephemeral_private[i], relay_public[i])
      The source MUST reject a shared_secret that is all zero (small-order point check).
   d. session_key[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:session", ikm=shared_secret,
                             info="ocrypt:onion:v2:session" || i(u16 BE) || route_id ||
                                  message_id, length=32)
   e. nonce_payload[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:payload", ikm=session_key[i],
                             info="ocrypt:onion:v2:nonce:payload" || i(u16 BE) || route_id ||
                                  message_id, length=12)
   f. nonce_instructions[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:instructions",
                             ikm=session_key[i],
                             info="ocrypt:onion:v2:nonce:instructions" || i(u16 BE) || route_id ||
                                  message_id, length=12)
   g. mac_key[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:mac", ikm=session_key[i],
                             info="ocrypt:onion:v2:mac" || i(u16 BE) || route_id || message_id,
                             length=32)
      The MAC key is SEPARATED from the AEAD key. It MUST NOT equal session_key[i].
   h. instructions = the 96-byte next-hop instruction block (§2.7.3): next_gateway(32) ||
                             transport_type(u16 BE) || domain_id(32) || priority(u16 BE) ||
                             bandwidth_class(1) || censorship_score(1) ||
                             reserved(26 zero bytes)
      The block is the layout the shipped code builds and parses; the transport vector root
      is NOT in the block — the relay takes it from its own hop record (§2.7.2).
   i. encrypted_instructions[i] = ChaCha20-Poly1305(session_key[i], nonce_instructions[i],
                             instructions,
                             aad = "ocrypt:onion:v2:aad" || i(u16 BE) || route_id || message_id || 0x01)
      The on-wire field `encrypted_next_hop` is encrypted_instructions[i] (96-byte
      ciphertext + 16-byte tag) followed by 16 zero bytes (§2.7.3).
   j. payload_blob[i] = ChaCha20-Poly1305(session_key[i], nonce_payload[i], inner_layer,
                             aad = "ocrypt:onion:v2:aad" || i(u16 BE) || route_id || message_id || 0x00)
      `inner_layer` is the plaintext this hop's payload blob encrypts, and it is **not** the
      bare payload. §2.7.5 Envelope assembly and sizes is the normative definition of the
      layering, and it nests each hop's record inside the next hop's ciphertext:

          inner_layer = destination_layer                   if i == hop_count - 1 (the exit)
                      = record[i+1] || payload_blob[i+1]     otherwise

      where `destination_layer` is the output of step 1g, `record[i+1]` is the next hop's
      hop record (§2.7.2) and `payload_blob[i+1]` is the next hop's payload blob as
      constructed by this step. The hop's payload blob is the AEAD ciphertext followed by
      its 16-byte Poly1305 tag.

      The v1.3.1 text said `inner_layer = destination_payload` for every hop and named the
      ciphertext `encrypted_payload[i]`, a field that does not exist in the hop record
      (§2.7.2). Under that wording the records of hops 1 to `hop_count - 1` were never
      transmitted at all, and the relay had nothing to forward. v1.3.2 adopts §2.7.5's
      nesting: the hop record of the next hop travels **inside** the current hop's payload
      blob, and the relay learns it only by opening that blob (§3.2 step 15).
   k. hop_mac[i] = BLAKE3-keyed(mac_key[i], PREIMAGE), where PREIMAGE is the exact byte
      sequence below. The MAC covers the cleartext fields of this hop's record, the outer
      header's message-scoped fields, the hop's own payload blob as received (ciphertext
      **and** tag), and the whole 128-byte encrypted_next_hop field (ciphertext, tag and
      the zero padding).

      PREIMAGE = "ocrypt:onion:v2:mac"        -- 19 bytes, ASCII
              || i(u16 BE)                    -- 2 bytes, this hop's index
              || route_id                     -- 32 bytes, the outer header's field
              || message_id                   -- 32 bytes, the outer header's field
              || freshness_witness            -- 8 bytes, the outer header's field (§10.1)
              || relay_gateway[i]             -- 32 bytes, this hop's record field
              || transport_vector_root[i]     -- 32 bytes, this hop's record field
              || ephemeral_public_key[i]      -- 32 bytes, this hop's record field
              || inclusion_path[i]            -- 96 bytes, this hop's record field
              || payload_blob[i]              -- this hop's payload blob, as received:
                                                -- the AEAD ciphertext followed by its
                                                -- 16-byte tag
              || encrypted_next_hop[i]        -- 128 bytes, the whole on-wire field

      The tag is inside the MAC's coverage. A relay that truncates the tag fails the MAC and
      drops the envelope before the AEAD does.

      The inclusion path is covered by the MAC, so it is authenticated: a relay that rewrites
      a path fails the MAC and drops the envelope, rather than failing the commitment check
      later. This closes the v1.2.0 gap in which the path was unauthenticated.

      The freshness witness is covered by the MAC for the same reason: an attacker that
      rewrites the witness to a large value fails the MAC, and the relay therefore does not
      advance its replay high-water mark (§10.2).
   l. The next hop's plaintext is `record[i+1] || payload_blob[i+1]` (or the destination
      layer at the exit), and the source MUST build the onion **inside out**: the exit
      first, the entry last, so that `record[i+1]` and `payload_blob[i+1]` already exist
      when step j runs for hop `i`. The assembly of §2.7.5 is the normative form of this.

3. Assemble the envelope exactly as §2.7.5 Envelope assembly and sizes specifies: the
   destination layer at the bottom, one payload layer per hop, the hop records carried inside
   the layers of the hop before them, and the cleartext outer header at the front. The v1.2.0
   text that listed the outer header's contents here — including "the per-hop inclusion paths",
   which are not outer-header fields — is replaced by that section.
```

**Nonce separation — normative.**

- An implementation MUST perform **one AEAD encryption per message purpose**. The next-hop
  instructions and the inner payload fragment of a layer are two distinct AEAD operations and
  MUST NOT share a `(key, nonce)` pair.
- The payload nonce and the instructions nonce MUST be derived from **distinct** HKDF info
  strings and distinct salts, as given above. The chosen separation is
  _one nonce per purpose, each derived from its own label_, rather than a single AEAD over a
  structured plaintext, because the relay must be able to open **only** its instruction block:
  the instruction plaintext and the inner layer are separate ciphertexts on the wire, so two
  AEAD instances — and therefore two nonces — are structurally required.
- The destination layer uses a third label and a key that is not a hop session key, so it
  shares neither key nor nonce with any hop layer.
- A `(key, nonce)` pair MUST NOT be used for more than one encryption anywhere in the onion
  construction.
- The AAD of every encryption MUST bind the purpose byte, the hop index, the route id and the
  message id, so a ciphertext cannot be moved between purposes, hops, routes or messages.

#### 3.2 Decryption at Each Relay

Each relay peels one layer:

```text
1. Receive the onion envelope. It arrives as: outer header || this hop's record ||
   this hop's payload layer (§2.7.5).
2. Read the protocol version from the outer header's `protocol_version` field, at offset 96
   (§2.7.1, §2.7.6). If the envelope is shorter than 100 bytes, DROP it. If the peer does
   not implement the version, DROP the envelope and count an unsupported-version drop. Do
   not parse the rest of the envelope.
3. Read route_id, message_id, layered_route_root, protocol_version, hop_count,
   dest_ephemeral_public, transport_vector_root and freshness_witness from the outer
   header (§2.7.1).
4. Reject the envelope if it exceeds the protocol bounds (§3.4 Protocol Bounds) or the
   carrier ceiling of the transport it arrived on (§2.7.7). This MUST happen BEFORE any
   decryption.
5. Locate this hop's record: it is the hop record carried in the cleartext with the
   envelope. If its relay_gateway is not this relay's own gateway id, DROP the envelope.
   This hop's hop_index is the index field of that record; it is not an outer-header field.
6. REPLAY CHECK, in two parts. Both MUST happen before any decryption, so that a replay
   costs the relay no cryptographic work.
   a. FRESHNESS-WITNESS CHECK. The header's `freshness_witness` is this message's per-route
      counter (§10.1). If the relay holds a high-water mark for this `route_id` and that
      mark is greater than or equal to the witness, DROP the envelope as a replay (§10.2).
      A route the relay has no mark for is **not** a replay — the mark is absent, not zero
      (§10.2). The high-water mark is one counter per route, not a cache entry per message,
      so this check does not weaken when the cache is evicted.
   b. REPLAY-KEY CHECK. Compute
        replay_key = BLAKE3-256("ocrypt:onion:v2:replay" || route_id || message_id ||
                               hop_index(u16 BE))
      and check it against the relay's replay cache (§10 Replay Protection). If it is
      present, DROP the envelope as a replay and do not decrypt.
7. shared_secret = X25519(relay_private, ephemeral_public_key from this hop's record).
   If shared_secret is all zero (a small-order point), DROP the envelope.
8. session_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:session", ikm=shared_secret,
                              info="ocrypt:onion:v2:session" || hop_index(u16 BE) || route_id ||
                                   message_id, length=32)
9. Derive nonce_payload, nonce_instructions and mac_key exactly as in §3.1 Encryption Construction
10. VERIFY THE HOP MAC. Recompute hop_mac over the PREIMAGE of §3.1 step 2k — the fields of
    this hop's record, the header's route_id, message_id and freshness_witness, this hop's
    payload blob as received (the AEAD ciphertext **and** its 16-byte tag), and the whole
    128-byte encrypted_next_hop field — and compare it with the received hop_mac.
    The comparison MUST be CONSTANT TIME over all 32 bytes. On mismatch, DROP the envelope.
11. INSERT THE REPLAY KEY AND ADVANCE THE HIGH-WATER MARK. Now that the hop MAC has
    verified, insert replay_key into the relay's replay cache (§10 Replay Protection) and
    advance the relay's freshness high-water mark for this `route_id` to the envelope's
    `freshness_witness` (§10.2). Neither MUST happen before the MAC verifies, or an
    unauthenticated peer could fill the relay's cache with entries of its choosing, or
    poison the high-water mark and make the relay drop honest envelopes.
12. Decrypt encrypted_next_hop with nonce_instructions → the 96-byte instruction block
    (§2.7.3). On failure, DROP the envelope.
    Check that the 16 padding bytes of the field are zero; if they are not, DROP the
    envelope. (The MAC already covers them; this is a protocol-violation check.)
    Check that the 26 reserved bytes of the instruction block are zero; if they are not,
    DROP the envelope.
13. From the instruction block, read next_gateway and the transport vector. `next_gateway`
    is the next hop's gateway id — at the exit hop, the destination's. The transport vector
    is this hop's own forwarding transport, the one the relay forwards over. The transport
    vector root of this hop is the `transport_vector_root` field of this hop's own record
    (§2.7.2), which the hop MAC has authenticated; the instruction block does not carry a
    root (§2.7.3).
14. Recompute this hop's leaf (BLAKE3-256("ocrypt:onion:v2:hop_leaf" || relay_gateway ||
    transport_vector_root)) from the two fields of this hop's own record, and verify the
    route commitment inclusion against layered_route_root (§2.6 Route Commitment); on
    mismatch, drop the envelope and do not forward.
15. Decrypt this hop's payload blob with nonce_payload → the next hop's record followed by
    the next hop's payload blob (§3.1 step 2j). The blob is the AEAD ciphertext followed by
    its 16-byte tag; the plaintext length follows from the structure, and the relay MUST
    treat a plaintext that is not a whole hop record plus a well-formed blob as a malformed
    envelope and DROP it.
16. Forward outer_header || next hop's record || inner layer to the next hop via the
    transport vector from step 13.
```

**The relay's own hop index.** Step 5 is where the v1.2.0 contradiction is resolved: the hop
index is a field of the hop record (§2.7.2) and of nothing else. §10 Replay Protection keys
the replay check on that index, and the outer header carries no index.

**The destination layer.** The exit relay performs steps 1–11 exactly as above. What it
recovers in step 10 is the **destination layer**, still encrypted for the destination — not the
payload. The exit relay therefore knows the destination's gateway id (it is the next hop in the
instruction block) and the payload **contents** remain unknown to it.

The **destination** opens the destination layer with its own static private key. It receives
the outer header together with the destination layer (§3.1 step 1h):

```text
route_id, message_id = the outer header's route_id and message_id
dest_ephemeral_public = the outer header's dest_ephemeral_public       -- §2.7.1
dest_shared = X25519(destination_static_private, dest_ephemeral_public)
   If dest_shared is all zero (a small-order point), REJECT the envelope.
dest_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:destination", ikm=dest_shared,
                       info="ocrypt:onion:v2:destination" || route_id || message_id, length=32)
nonce_destination = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination", ikm=dest_key,
                       info="ocrypt:onion:v2:nonce:destination" || route_id || message_id, length=12)
descriptor = ChaCha20-Poly1305-open(dest_key, nonce_destination, destination_layer,
                         aad = "ocrypt:onion:v2:aad" || 0xFFFF(u16 BE) || route_id || message_id || 0x02)
```

The destination MUST then, before accepting the payload:

1. Check that the descriptor's `route_id` and `message_id` equal the header's. A mismatch means
   the header was tampered with.
2. Check that the descriptor's `dest_ephemeral_public` equals the header's.
3. Check that the descriptor's `layered_route_root` equals the header's (§2.7.4). This is the
   destination's consistency check: the descriptor's copy is authenticated, and the
   comparison authenticates the header's copy. The route commitment does not travel on the
   wire and the destination cannot recompute it (§2.6 Route Commitment).
4. Check that the descriptor's `payload_length` is the length of the remaining descriptor
   bytes.
5. Reject the envelope if it has already accepted this `(route_id, message_id)` pair
   (§10 Replay Protection).

**What the destination is not given.** The destination receives the header's `route_id`, the
header's `message_id` and the descriptor — nothing else. It is **not** given the hop
descriptors and **not** given the inclusion paths (§2.7.4), and it therefore cannot learn
the route, the relay identities or the route commitment.

**What the destination still cannot do.** It cannot recompute the route commitment, because
it does not hold the hop list, and it cannot learn the route. §2.6 Route Commitment states
what the commitment is and is not, and this list is the destination-side statement of it.

**Resulting per-hop knowledge property.** With the destination layer present:

| Party        | Learns                                                                                                         | Does not learn                                                             |
| ------------ | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Entry relay  | its own hop record, the next hop, the transport peer address it received it from                               | the source's identity, the destination, the payload, the route length      |
| Middle relay | its own hop record, the previous hop, the next hop                                                             | the source, the destination, the payload, the route beyond the next hop    |
| Exit relay   | its own hop record, the previous hop, the destination gateway id, the destination layer's ephemeral public key | the payload, the destination's identity keys, the source, the earlier hops |
| Destination  | the payload, the layered route root, the destination descriptor                                                | the source (unless it is the source), the route, the relay identities      |

The property that holds at every hop is: **no relay learns the payload contents, and no relay
holds both the source and the destination**. The exit relay learns the destination's _gateway
id_ — it must, to forward — and nothing of the payload.

#### 3.3 Forward Secrecy

**Revised in v1.2.0.** The v1.1.0 text claimed "each message uses fresh X25519 ephemeral keys"
and "session keys are zeroed after use" while the implementation derived the ephemeral private
key from the **public** route id and zeroized nothing. The requirements below are the ones an
implementation can actually meet.

- **Freshness.** The ephemeral private key of every hop and of the destination layer MUST be
  fresh for every message. It is obtained as
  `HKDF-BLAKE3(salt="ocrypt:onion:v2:ephemeral", ikm=source_onion_secret, info=label || hop_index || route_id || message_id, 32)`,
  where `source_onion_secret` is a 32-byte secret held only by the source, and `message_id`
  MUST NOT repeat for a given route.
- **Not derivable from public data.** The ephemeral private key MUST NOT be derivable from any
  value that is observable outside the source. The route id, the hop count, the entry and exit
  gateway ids and the hop index are all public and MUST NOT be sufficient inputs. Binding a
  public value into a derivation's `info` string does **not** make that derivation public:
  the requirement is that public values are never **sufficient**. The source
  MUST NOT derive the ephemeral private key from the route id, from the relay public key, or
  from any unkeyed hash of public fields.
- **Zeroization.** The ephemeral private key, the shared secret, the session key, the MAC key,
  the destination key and the destination shared secret MUST be zeroized after use, on every
  path including error paths.
- **Per-message isolation.** Because `message_id` is fresh (§10 Replay Protection), the
  session key, the MAC key and the nonces of a hop are fresh per message: no `(key, nonce)`
  pair is reused across messages on a route. The freshness of `message_id` is not a wish: it
  is a MUST with an enforceable mechanism (§10 Replay Protection, message identifier
  uniqueness).
- **Contributory behaviour (added in v1.3.0).** Both sides of every key agreement MUST reject
  an all-zero shared secret before deriving keys from it. A small-order X25519 point yields
  an all-zero shared secret, and a peer that forces one learns the session key for that hop.
  The source MUST reject it in step 2c of §3.1; a relay MUST reject it in step 7 of §3.2; the
  destination MUST reject it in §3.2. The shipped code uses the shared secret unconditionally
  (`crates/octo-network/src/orr/onion.rs`, `construct_onion` and `peel_layer`), so **the code
  is not conformant** with this requirement.

**The property this yields, stated exactly.**

- Compromise of a **relay's long-term key** does not expose past or future sessions on that
  route: the shared secret depends on the per-message ephemeral private key, which the relay
  does not hold.
- Compromise of the **source's long-term secret** (`source_onion_secret`) DOES allow an
  attacker who also knows the `message_id`s to recompute the ephemeral private keys of past
  messages. This is an explicit limit of the construction, not an oversight: the source MUST
  rotate `source_onion_secret` per route epoch, and an epoch's worth of traffic is exposed if
  the secret is compromised within that epoch. Implementations that require erasure-based
  forward secrecy MUST instead draw the ephemeral private key from a CSPRNG and erase it, which
  is a stricter profile than the one this revision mandates.
- **Per-hop isolation** holds: compromising one hop's key does not expose the other hops'
  layers, because each hop's session key is derived from that hop's own shared secret.

**The destination layer's limits, stated (added in v1.3.0).** The destination layer is a
static-key agreement: the destination's **static** private key and the source's per-message
ephemeral private key. Two consequences follow, and v1.2.0 stated neither:

- **No forward secrecy at the destination.** Compromise of the destination's **static** private
  key exposes every past destination layer of every route the destination has served, because
  `dest_shared` is recomputable from the static key and the (public) `dest_ephemeral_public`
  in the outer header, and `dest_key` follows from `dest_shared` and the public `route_id` and
  `message_id`. The destination layer therefore protects the payload from relays, **not** from
  a later compromise of the destination's own key.
- **The source can steer the ephemeral.** The source derives `dest_ephemeral_private`
  deterministically from `source_onion_secret`, `route_id` and `message_id` (§3.1 step 1a).
  A source that is malicious can therefore choose the destination-layer ephemeral, and with
  the all-zero check of the previous bullet it cannot force a degenerate shared secret. The
  residual limit — that the source holds a key that opens every destination layer it builds —
  is inherent to the construction and is stated here rather than left implicit.

#### 3.4 Protocol Bounds

The bounds below are normative. They exist so that a peer cannot force a relay to spend
unbounded work or to hold unbounded state.

| Bound                          | Value                                     | Rule                                                                                                                                     |
| ------------------------------ | ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| Maximum hop count              | 8                                         | A route with `hop_count > 8` MUST be rejected at construction and MUST be dropped at the relays                                          |
| Maximum payload size           | 65536 bytes                               | The plaintext payload MUST NOT exceed 65536 bytes; a larger payload MUST be rejected                                                     |
| Effective payload size         | `MAX_PLAINTEXT(route)`                    | The payload MUST NOT exceed the carrier-derived bound of §2.7.7; the source MUST drop the message rather than truncate it                |
| Instruction block              | 96 bytes plaintext, 128 bytes on the wire | Fixed, as in §2.7.3                                                                                                                      |
| Outer header                   | 172 bytes                                 | Fixed, as in §2.7.1                                                                                                                      |
| Hop record                     | 354 bytes                                 | Fixed, as in §2.7.2                                                                                                                      |
| Destination descriptor         | 132 + payload bytes                       | Fixed apart from the payload, as in §2.7.4                                                                                               |
| Maximum envelope size          | 320 + 370 × hop_count + payload           | Per §2.7.5; 68816 bytes at the maximum route and payload. This EXCEEDS every carrier ceiling RFC-0850 defines, so §2.7.7's bound governs |
| Maximum inclusion path         | 3 slots (96 bytes)                        | Follows from the maximum hop count (`ceil(log2(8)) = 3`)                                                                                 |
| Maximum replay state per relay | 65536 entries                             | §10 Replay Protection                                                                                                                    |

**Work bound.** A relay performs at most two AEAD operations (one instruction block of 96
bytes, one payload of at most 65536 + 8×16 bytes) plus at most one MAC verification per
envelope, i.e. `O(MAX_PAYLOAD)` work per received envelope, independent of anything the peer
controls. The source performs at most `MAX_HOPS + 1` AEAD encryptions over a payload of at most
`MAX_PAYLOAD` bytes. **Amplification (revised in v1.3.0 — the bound is now in bytes, not in
`sizeof`):** an envelope is at most
`320 + 370 × hop_count + payload_length` bytes (§2.7.5) and is
forwarded essentially unchanged — a relay forwards the header, the next hop's record and the
inner layer — so the forwarded-to-received byte ratio is bounded by a constant close to 1. A
peer cannot use an onion to amplify work or traffic beyond that constant. A relay MUST reject
an envelope whose declared or measured size exceeds the bounds above, or the carrier ceiling of
the transport it arrived on (§2.7.7), **before** any decryption.

### 4. Session Key Derivation

#### 4.1 Key Derivation Function

**Revised in v1.2.0 — one KDF family.** v1.1.0 prescribed the RFC-0853 domains
(`"ocrypt:onion:v1"`, `"ocrypt:nonce:v1"`) while the shipped code used
`"orr:hop_session:v1"` and `"orr:hop_nonce:v1"` with the info bytes in the opposite order, so
no two implementations agreed and the RFC's own test vectors were not reproducible. This
revision specifies **one** family, `ocrypt:onion:v2:*`, and every derivation below MUST use it.
The `"orr:*"` domains and the `"ocrypt:onion:v1"` / `"ocrypt:nonce:v1"` domains MUST NOT be
used by ORR.

**The primitive.** `HKDF-BLAKE3(salt, ikm, info, length)` is the BLAKE3 extract-and-expand
construction used by the overlay substrate, pinned here so that the test vectors are
byte-reproducible:

```text
salt_key = salt padded with 0x00 to 32 bytes (truncated to 32 bytes if longer)
prk      = BLAKE3-keyed(salt_key, ikm)                     -- 32 bytes
T(1)     = BLAKE3-keyed(prk, info || 0x01)                 -- XOF stream
T(2)     = BLAKE3-keyed(prk, info || 0x02)                 -- XOF stream
output   = first `length` bytes of T(1) || T(2) || ...     -- truncated to `length`
```

`length` MUST be 32 or 12 for every derivation in this section, so exactly one output block is
consumed.

**What this construction is, and is not (revised in v1.3.0 — the conformance claim was
false).** v1.2.0 called this "HKDF-BLAKE3 ... per RFC-0853" and RFC-0853 §1.1 in turn
describes its HKDF as RFC 5869 HKDF with HMAC-BLAKE3. The construction specified here is
**not** RFC 5869 HKDF: the extract step is BLAKE3's **keyed mode**, not an HMAC, and the
expand step is BLAKE3's keyed XOF, not an HMAC-based PRF expansion.

- v1.3.0 pins the construction above **byte for byte**, so that two implementations derive
  the same keys, the same nonces and the same MACs. That is the property the protocol needs
  and the property the test vectors check.
- The construction provides: a 32-byte pseudorandom key from the salt and the input keying
  material; separation of the extract and expand steps; and domain separation through the
  distinct salt and info strings of the family.
- It does **not** provide the RFC 5869 security argument, because that argument is stated for
  HMAC-based extract-and-expand. An implementation MUST NOT treat the two as interchangeable,
  and MUST NOT substitute an RFC 5869 HKDF (with HMAC-BLAKE3) for this construction: the
  substitution changes every derived value and every test vector in this RFC.
- **Conformance obligation.** RFC-0853 §1.1 still describes its HKDF as RFC 5869 with
  HMAC-BLAKE3, and RFC-0853 §10 still prescribes the `"ocrypt:onion:v1"` and
  `"ocrypt:nonce:v1"` domains that this section forbids. Those are **cross-RFC divergences
  that MUST be resolved by amending RFC-0853** before RFC-0858 is Accepted; RFC-0858 does not
  amend RFC-0853 itself. Until that amendment lands, an implementation of RFC-0858 MUST
  follow §4.1 of this RFC, which is self-contained.
- **The panic path in the shipped implementation is not reachable from the onion path.** The
  shipped `hkdf_blake3` asserts that the requested output is at most 8160 bytes
  (`crates/octo-network/src/ocrypt/mod.rs`); every derivation in this section requests 12 or
  32 bytes, so the assertion cannot fire on the onion path. The assertion is nonetheless a
  panic inside a Class A function and MUST be replaced by a fallible return in the code
  change (§Key Files to Modify); this is a code-quality obligation, not a live hazard in the
  protocol.

**The family.** Every derivation uses a distinct ASCII label as **both** the salt and the
leading bytes of the info string. `hop_index` is 2 bytes big-endian; `route_id` and
`message_id` are 32 bytes each; `epoch` is 8 bytes big-endian.

**The salt is truncated, the info is not (stated in v1.3.2).** Two labels in the table below
are longer than 32 bytes: `ocrypt:onion:v2:nonce:instructions` (34 bytes) and
`ocrypt:onion:v2:nonce:destination` (33 bytes). The primitive truncates the **salt** to its
first 32 bytes, so those two derivations use a salt that is the label with its last two
bytes, respectively its last one byte, **cut off**. The **info** string is never truncated:
it carries the full label. The two strings therefore differ from the label in the salt
column, and an implementation that used the full 33- or 34-byte label as the salt — or
truncated the info instead — would derive a different key. The rule is the one in the
primitive block above and is not negotiable: `salt_key` is the salt truncated to 32 bytes,
zero-padded to 32 bytes when shorter; the info string is used exactly as given.

| Purpose               | Label (ASCII)                        | Length | salt                    | ikm                        | info                                                        | Output  |
| --------------------- | ------------------------------------ | ------ | ----------------------- | -------------------------- | ----------------------------------------------------------- | ------- |
| Hop session key       | `ocrypt:onion:v2:session`            | 23     | label                   | `shared_secret` (32)       | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Payload nonce         | `ocrypt:onion:v2:nonce:payload`      | 29     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12      |
| Instructions nonce    | `ocrypt:onion:v2:nonce:instructions` | 34     | label truncated to 32 B | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12      |
| Hop MAC key           | `ocrypt:onion:v2:mac`                | 19     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Destination key       | `ocrypt:onion:v2:destination`        | 27     | label                   | `dest_shared` (32)         | label ‖ `route_id` ‖ `message_id`                           | 32      |
| Destination nonce     | `ocrypt:onion:v2:nonce:destination`  | 33     | label truncated to 32 B | `dest_key` (32)            | label ‖ `route_id` ‖ `message_id`                           | 12      |
| Ephemeral private key | `ocrypt:onion:v2:ephemeral`          | 25     | label                   | `source_onion_secret` (32) | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Route id              | `ocrypt:onion:v2:route_id`           | 24     | —                       | —                          | see §2.1 OnionRoute                                         | 32      |
| Route commitment      | `ocrypt:onion:v2:route_commitment`   | 32     | —                       | —                          | see §2.6 Route Commitment                                   | 32      |
| Hop leaf              | `ocrypt:onion:v2:hop_leaf`           | 24     | —                       | —                          | see §2.6 Route Commitment                                   | 32      |
| Replay key            | `ocrypt:onion:v2:replay`             | 22     | —                       | —                          | see §10 Replay Protection                                   | 32      |
| AEAD AAD prefix       | `ocrypt:onion:v2:aad`                | 19     | —                       | —                          | label ‖ `hop_index` ‖ `route_id` ‖ `message_id` ‖ `purpose` | 19 + 68 |

The hop MAC key MUST be **separate** from the AEAD key: `mac_key ≠ session_key`, and the MAC
key MUST NOT be used for any AEAD operation and vice versa.

**The hop MAC is a keyed MAC, and the comparison is a MUST (revised in v1.3.0).** The hop MAC
is `BLAKE3-keyed(mac_key[i], PREIMAGE)` — a **keyed** (secret-prefix) MAC under a key that is
**separate from the AEAD key**. A plain, unkeyed BLAKE3 hash of the session key and the
ciphertexts is **not** conformant: it puts the session key inside the message an attacker can
influence, and it gives the attacker a hash oracle over a value it can vary. The shipped
`crates/octo-network/src/orr/session.rs` uses exactly that unkeyed form and is therefore
**not conformant**.

The comparison of a received MAC against a computed one MUST be **constant time over all 32
bytes**: an implementation MUST NOT use an ordinary byte-by-byte equality test, which
short-circuits on the first differing byte. The shipped `crates/octo-network/src/orr/onion.rs`
compares with `!=` and is therefore **not conformant**. A constant-time comparison function
MUST be used, and the MAC value MUST be compared in full, never truncated to a prefix.

#### 4.2 Nonce Construction

**Revised in v1.2.0.** Nonces are 12 bytes, as ChaCha20-Poly1305 requires, and are derived
deterministically from the layer's own key material with **one nonce per purpose**:

```text
nonce_payload      = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:payload",
                                 ikm=session_key,
                                 info="ocrypt:onion:v2:nonce:payload" || hop_index ||
                                      route_id || message_id, length=12)

nonce_instructions = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:instructions",
                                 ikm=session_key,
                                 info="ocrypt:onion:v2:nonce:instructions" || hop_index ||
                                      route_id || message_id, length=12)

nonce_destination  = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination",
                                 ikm=dest_key,
                                 info="ocrypt:onion:v2:nonce:destination" || route_id ||
                                      message_id, length=12)
```

This ensures:

- **Domain separation.** The payload nonce and the instructions nonce come from **distinct
  salts and distinct info strings**, so they are distinct even for the same `session_key`.
  The destination nonce comes from a third label and a key that is not a hop session key.
- **No reuse.** Because `message_id` is fresh per message and `hop_index` and `route_id`
  distinguish hops and routes, two encryptions in the onion never share a `(key, nonce)` pair.
  The same `(session_key, purpose)` MUST NOT be used for two different plaintexts.
- **Determinism.** The same inputs always produce the same nonce, which is what makes the
  construction reproducible and the test vectors executable.

### 5. Multi-Transport Onion Paths

#### 5.1 Transport Diversity

Onion paths MUST maximize transport diversity per RFC-0856:

```text
Example path:
  Source → Telegram Bridge (Edge Gateway A)
         → Matrix Relay (Relay Gateway B)
         → QUIC Gateway (Consensus Gateway C)
         → Bluetooth Mesh (Edge Gateway D)
         → Destination
```

Each hop uses a different transport carrier, preventing single-carrier observation of the full path.

#### 5.2 Transport Selection

Transport vectors are selected during route construction:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct TransportVector {
    /// Transport type (per RFC-0850 platform types)
    transport_type: u16,
    /// Broadcast domain for this hop (BLAKE3-256 hash, 32 bytes)
    domain_id: [u8; 32],
    /// Priority within transport class
    priority: u16,
    /// Bandwidth class (0-255)
    bandwidth_class: u8,
    /// Censorship resistance score (0-255)
    censorship_score: u8,
}
```

#### 5.3 Fallback Transports

Each hop MAY specify fallback transports:

```text
If primary transport fails:
  Try fallback_1
  If fallback_1 fails:
    Try fallback_2
    If all fail:
      Route reconstruction via DRS
```

### 6. Cover Traffic

#### 6.1 Cover Envelope Format

Cover envelopes use the same format as real envelopes:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct CoverEnvelope {
    /// Same structure as OnionRoute
    route: OnionRoute,
    /// Same layered encryption as real traffic
    layered_payload: Vec<u8>,
    // Note: cover flag is encrypted in the innermost layer, visible only to the destination.
    // Cover envelopes MUST be indistinguishable from real envelopes at every relay.
}
```

#### 6.2 Cover Traffic Generation

Gateways generate cover traffic based on:

- **Constant rate:** Minimum cover envelopes per time period
- **Proportional rate:** Cover traffic proportional to real traffic volume
- **Burst matching:** Cover traffic during detected burst patterns

```text
cover_rate = max(
    MIN_COVER_RATE,
    real_traffic_rate * COVER_RATIO
)
```

#### 6.3 Indistinguishability

Cover envelopes MUST be indistinguishable from real envelopes:

- Same encryption layers
- Same route construction
- Same transport vectors
- Same timing patterns
- Same size distribution

### 7. Mission-Scoped Onion Domains

#### 7.1 Onion Domain Definition

Missions can create isolated anonymity domains:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct OnionDomain {
    /// Mission identifier
    mission_id: [u8; 32],
    /// Domain key (used for domain-scoped route construction)
    domain_key: [u8; 32],
    /// Minimum relay trust score for domain participation
    min_trust_score: u32,
    /// Required transport diversity (minimum distinct transport types)
    min_transport_diversity: u8,
    /// Cover traffic policy
    cover_policy: CoverPolicy,
}
```

#### 7.2 Domain Isolation

Routes within one mission domain MUST NOT be routable from another domain.

### 8. Route Construction via DRS

Onion routes are constructed using RFC-0856 deterministic route selection. Route selection maximizes diversity along multiple dimensions:

| Dimension      | Metric                           | Weight |
| -------------- | -------------------------------- | ------ |
| Transport type | Distinct carrier types           | 0.30   |
| Geographic     | Distinct regions                 | 0.25   |
| Trust source   | Distinct trust authorities       | 0.20   |
| Organizational | Distinct gateway operators       | 0.15   |
| Temporal       | Distinct gateway creation epochs | 0.10   |

**Forbidden dependencies:** local randomness, wall-clock jitter, OS scheduler behavior, transport timing.

### 9. Route Rotation

Onion routes SHOULD rotate periodically. Rotation triggers:

- Elapsed epoch threshold
- Trust degradation of any relay
- Censorship detection at any hop
- Relay compromise suspicion
- Mission policy change

### 10. Replay Protection

**Revised in v1.2.0.** Replay protection is **bound to the onion**: the identifiers of the
session (the route) and of the message (the per-message identifier) together, not the
transport envelope alone.

**Identifiers.**

- `route_id` — the session identifier. It binds the ordered hop list (§2.1 OnionRoute
  Derivation), so two routes are two sessions even when they share an entry and an exit.
- `message_id` — the message identifier: a 32-byte value, fresh for every message on a route,
  carried in the cleartext outer header of the onion (§2.7.1). It MUST be the identifier of
  the DOT envelope that carries the onion (RFC-0850), or a value derived from it.

#### 10.1 Message identifier uniqueness — the enforceable mechanism

**The requirement.** The source MUST NOT reuse a `message_id` within a route. This is not a
recommendation and it is not a bare MUST: v1.2.0 said "a per-route monotonic counter is the
recommended construction" and left the mechanism unenforced, which is a defect, because a
repeated `message_id` on a route reproduces that hop's ephemeral private key, its session key
and both of its nonces — which reintroduces exactly the `(key, nonce)` reuse that the v1.2.0
nonce separation removed, and makes the onion replayable.

**The mechanism (normative).** The source MUST generate `message_id` for a route as follows.

```text
message_id = BLAKE3-256(
    "ocrypt:onion:v2:message_id" ||   -- 22 bytes, ASCII
    route_id                     ||   -- 32 bytes
    counter (8 bytes, big-endian)      -- the per-route message counter
)
```

and it MUST place the **counter itself** on the wire, as the outer header's
`freshness_witness` field (§2.7.1, offset 164, 8 bytes big-endian):

```text
freshness_witness = counter
```

The witness is the freshness handle that a relay can high-water-mark (§10.2); the
`message_id` is the identifier that a relay and the destination use to key their replay
state. The two are the same number in two forms, and the source MUST place the counter of
the message it is emitting — never the counter of another message, and never a counter it
has not yet durably recorded (§10.1, property 2).

and the source MUST maintain, **for each `route_id`**, a message counter with these
properties:

1. **Monotonic.** The counter for a route starts at 0 and increases by exactly 1 for each
   message the source emits on that route. It MUST NOT be reset while the `route_id` is
   unchanged.
2. **Durable.** The source MUST record the counter value in durable storage **before** it
   emits the message that uses it, and MUST NOT emit the message if the durable record
   cannot be written. A source that restarts MUST read the persisted counter and continue
   from the next value. A counter that resets to 0 on restart is a nonce-reuse bug, and the
   v1.2.0 text did not rule it out.
3. **Bounded.** The counter is 64 bits and MUST NOT wrap. A source that would wrap MUST stop
   emitting on that route.
4. **Per route.** The counter is scoped to one `route_id`. When the route's epoch rotates, the
   `route_id` changes — the epoch is inside the `route_id` preimage (§2.1 OnionRoute) — and the
   counter restarts at 0 for the new `route_id`. Because the `message_id` preimage binds the
   `route_id`, identifiers from different epochs cannot collide, and the source MUST also
   invalidate the route's derived keys when the epoch rotates (§3.3 Forward Secrecy).

**The permitted alternative.** A source MAY instead draw `message_id` from a CSPRNG with at
least 128 bits of entropy, provided it keeps a **persistent** used-set of the identifiers it
has used on the route and checks every candidate against it before emitting. The used-set
MUST be durable for the same reason the counter is, MUST be bounded (a route MUST NOT carry
more than 2^32 identifiers), and the check MUST happen before the message is emitted.

**On a suspected collision — refuse, do not re-derive.** If the source detects that the
`message_id` it has generated has already been used on that route — by the counter having
been reused after a restore from backup, by a used-set hit, or by any other means — the
source MUST **refuse to emit the message**, MUST NOT silently re-derive a different
`message_id` for it, and MUST report `OrrError::MessageIdCollision`. Refusing is the only
behaviour that is safe: re-deriving moves the problem to the next derivation and hides it.

**The freshness witness, and what the relay does with it.** The source-side guarantee above
is what makes the nonce-uniqueness argument hold, and it is what the relay's replay defence
is built on. The relay MUST maintain, **per `route_id`**, a **high-water mark**: the largest
`freshness_witness` it has accepted for that route. The rules are in §10.2. The point of the
witness is that replay rejection does **not** depend on an evictable per-message cache: the
mark is one 8-byte counter per route, so evicting cache entries does not, by itself, let a
replayed envelope through.

**How this interacts with the relay-side replay window.** The two defences are one mechanism
seen from two sides, and they are **not** equally strong:

- The **source-side** guarantee above is what makes the nonce-uniqueness argument hold. It is
  global to the route and it does not depend on any relay's memory.
- The **relay-side** defence has two parts (§10.2): the **freshness high-water mark**, which
  is per route and survives cache eviction, and the **replay cache**, which is a bounded,
  evictable per-message cache. When a relay evicts a cache entry, the cache no longer
  recognises that replay — but the high-water mark still rejects any envelope whose witness
  is not newer than the mark. A replayed envelope carries the same `(key, nonce)` pairs as
  the original message, so it cannot be used to encrypt a **different** plaintext — the
  nonce-uniqueness argument survives the eviction — but the replayed message may still be
  delivered a second time to a destination that has evicted its own record of it.
- The **destination** therefore MUST also keep a **bounded, persistent set** of the
  `(route_id, message_id)` pairs it has accepted, and MUST reject a destination layer whose
  pair is already in that set. The destination's set is the last line of defence against
  delivery duplication, and it MUST be persistent across restarts for the same reason the
  source's counter is.

**Replay key.**

```text
replay_key = BLAKE3-256(
    "ocrypt:onion:v2:replay"  ||   -- 22 bytes, ASCII
    route_id (32)             ||
    message_id (32)           ||
    hop_index (2, big-endian)
)
```

The replay key is bound to the **hop** as well as to the session and the message: a relay
remembers that it has already seen this message on this route at this hop.

#### 10.2 What a relay keeps, and when it checks

```text
on receiving an envelope:
   if replay_key in replay_cache: drop the envelope (replay)
   ... verify the hop MAC ...
   if the hop MAC verifies: insert replay_key into replay_cache
```

This is **step 6** and **step 11** of the numbered relay procedure in §3.2 Decryption at Each
Relay, in that order: the check happens before any decryption, and the insert happens only
after the hop MAC has verified. The `hop_index` in the replay key is the index of the relay's
own hop record (§2.7.2); it is not an outer-header field.

- The check MUST happen **before** any decryption, so that a replay costs the relay no
  cryptographic work.
- The insert MUST happen **only after** the hop MAC has verified. An unauthenticated peer MUST
  NOT be able to fill the relay's cache with entries of its choosing, which would let a peer
  evict honest entries and then replay the evicted envelopes.

**The freshness high-water mark (added in v1.3.0).** This is the relay-side half of the
source-side mechanism of §10.1, and it is the part that does not depend on an evictable
cache.

- A relay MUST keep, for each `route_id` it has seen, a **high-water mark**: the largest
  `freshness_witness` it has accepted for that route.
- A route the relay has **not yet accepted an envelope for has no mark**. The mark is
  **absent**, not zero. A relay MUST NOT initialize the mark to zero: the first message a
  source emits on a route carries `freshness_witness = 0` (§10.1), and a mark of zero would
  make the rule below drop that first message as a replay. The comparison below applies
  **only when a mark exists** for the `route_id`.
- On receiving an envelope, the relay MUST compare the header's `freshness_witness` with the
  mark for that `route_id`. If a mark exists and the witness is **less than or equal to** the
  mark, the relay MUST drop the envelope as a replay, before any decryption (§3.2 step 6a).
- The relay MUST advance the mark **only after the hop MAC has verified** (§3.2 step 11),
  and then only to `max(mark, witness)`. A relay MUST NOT advance the mark for an envelope
  it dropped, and MUST NOT advance it on the strength of an unauthenticated witness: the
  witness is covered by the hop MAC (§3.1 step 2k), so a rewritten witness fails the MAC and
  the mark is left alone.
- The mark is **per route**: at most one 8-byte counter plus the 32-byte `route_id` per known
  route. A relay MUST bound the number of routes it remembers (at most 65536 routes, i.e. at
  most 2 MiB of high-water state) and MUST evict the least recently used route's mark when
  the bound is reached. Evicting a route's mark lowers the relay back to the cache-only
  defence for that route, which is why the two are used together.
- **The cost of a high-water mark, stated honestly.** A relay that accepts envelopes out of
  order on the same route — a reordering transport — will drop the older envelope, because
  its witness is not newer than the mark. This is a deliberate trade: the mark buys replay
  rejection that survives cache eviction, and it costs tolerance of reordering. A relay that
  must tolerate reordering MUST keep the replay cache as well (§10.2), and MUST treat a
  dropped older envelope as dropped, not as failed.

**State and its bound.** A relay's replay cache holds at most **65536** replay keys of 32
bytes each, i.e. at most **2 MiB** of replay state per relay, plus the associated insertion
metadata. A relay MUST evict entries when the cache is full. Eviction MUST be deterministic:

1. First, entries whose age exceeds the replay window `ORR_REPLAY_WINDOW` (network-configured,
   default 1 hour, measured on the logical clock of RFC-0850) are evicted, oldest first.
2. Then, if the cache is still full, the oldest remaining entries are evicted, with the
   lexicographic order of the `replay_key` bytes as the tiebreaker.

**Inner layer.** After peeling a layer, the relay verifies the inner envelope's
`(envelope_id, payload_hash)` against the canonical replay protection of RFC-0850. This
prevents replay of inner payloads even if the outer onion wrapper differs.

**Interaction with layered encryption.** The outer replay check is performed on the cleartext
outer header (`route_id`, `message_id`) together with the relay's own hop index, which is
authenticated by the hop MAC but not encrypted. This lets a relay reject a replay without
decrypting. The unencrypted header is therefore not a confidentiality channel: it MUST NOT
carry anything the source does not intend to be public, and `route_id` in particular is public
(§2.1 OnionRoute Derivation).

**The header is not integrity-protected on its own (added in v1.3.0).** The hop MAC covers
the `route_id`, the `message_id` and the `freshness_witness` (through the PREIMAGE of §3.1
step 2k), but the other outer-header fields — `layered_route_root`, `transport_vector_root`,
`dest_ephemeral_public` and `hop_count` — are not covered by the hop MAC. An attacker who
rewrites them can cause the envelope to be **dropped** (the commitment check or the AEAD then
fails), but cannot cause it to be **accepted**: the values that matter for acceptance are
either inside the AEAD ciphertexts or bound into the `route_id` and the keys. Header tampering
is therefore a denial-of-service vector, not a forgery vector, and it is stated as such.

### RFC-0008 Execution Class Mapping

| Operation              | Class   | Rationale                             |
| ---------------------- | ------- | ------------------------------------- |
| Route construction     | Class A | Consensus-critical route selection    |
| Session key derivation | Class A | Must be reproducible for verification |
| Nonce construction     | Class A | Prevents reuse across implementations |
| Route commitment       | Class A | Consensus-verifiable proof            |
| Encryption/decryption  | Class A | Deterministic given same keys/nonces  |
| Cover traffic timing   | Class C | Non-deterministic by design           |
| Transport selection    | Class B | Configurable timeouts                 |

## Roles and Authorities

The onion has no authority to grant: every participant holds keys it already had, and the
protocol only decides **what each participant may learn**. The authority that matters here is
knowledge isolation, and it is stated once, here, rather than being re-derived per section.

### Role/Authority Coverage Table

| Role                   | Identifier                                                                    | What it MAY do                                                                                                    | What it MUST learn                                                                          | What it MUST NOT learn                                                     | Lifecycle                                                        | Source/Ref          |
| ---------------------- | ----------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------- |
| **Source**             | the holder of the source onion secret and the source's long-term identity key | construct a route, derive the per-hop keys, emit one envelope per message, maintain the durable per-route counter | the whole payload it sends                                                                  | — (it knows everything by construction)                                    | per route: created, used, rotated, invalidated on epoch rotation | §2.1, §3.1, §10.1   |
| **Entry relay**        | the first hop, identified by its own gateway id and X25519 key                | peel one layer, verify the hop MAC, check the replay witness, forward the inner envelope                          | its own hop, the next hop, and the source's envelope identity from the cleartext header     | the payload, the destination's key material, the route beyond its next hop | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §3.2      |
| **Intermediate relay** | a middle hop                                                                  | peel one layer, verify the hop MAC, check the replay witness, forward the inner envelope                          | its own hop, the previous hop and the next hop                                              | the payload, the source's identity, the destination's key material         | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §3.2      |
| **Exit relay**         | the last hop before the destination                                           | peel one layer, verify the hop MAC, check the replay witness, forward the destination layer                       | its own hop, the previous hop, and the **destination's gateway id** (it must forward to it) | the payload, the destination's key material                                | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §2.7.1    |
| **Destination**        | the holder of the destination's static X25519 key                             | open the destination layer with the descriptor it receives                                                        | the payload, the route id and the message id                                                | the hop descriptors and the inclusion paths, which it is never sent        | per envelope: stateless                                          | §2.7.1, §3.1 step 1 |
| **Route**              | the route id                                                                  | — (it is an identifier, not a participant)                                                                        | —                                                                                           | —                                                                          | created, used, rotated, invalidated on epoch rotation            | §2.1, §9, §10.1     |

**What no role may do.** No role may open a layer that is not addressed to it. No relay may
forward an envelope whose hop MAC does not verify, whose replay witness is stale, or whose
recipient is not itself. No participant may reuse a `message_id` within a route (§10.1) or
reuse a (key, nonce) pair across two encryptions (§4.2).

**Out of scope.** The peer table and the transport adapters are out of scope: they carry the
envelope, they do not open it, and this document says nothing about who they trust.

## Implicit Assumptions Audit

An empty audit is acceptable only for trivial RFCs. These are the assumptions this protocol
rests on, the blast radius if each is false, and where each is tracked to closure.

| #   | Assumption                                                                                                                                                                             | Blast radius                                                                     | Tracked to closure                                                                                       |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| A1  | The source can obtain the destination's advertised static X25519 public key (gateway discovery, RFC-0851)                                                                              | high — without it there is no destination layer, and the exit sees the payload   | §3.1 step 1; the destination-key advertisement is an implementation obligation in §Implementation Phases |
| A2  | The transport vector root in the cleartext header is the root of the **actual** next hop's vector, so a relay does not need the instruction block to carry it                          | high — if it is not, a relay forwards to the wrong transport                     | §2.7.1; the encoding of a transport vector root is RFC-0856's, not this document's                       |
| A3  | The carrier (RFC-0850) is honest about the envelope size and does not fragment silently                                                                                                | medium — an envelope above the carrier ceiling is dropped by the source (§2.7.3) | §2.7.3; onion-level fragmentation is explicitly out of scope                                             |
| A4  | The source's durable per-route counter survives restarts and is persisted **before** the envelope is emitted                                                                           | high — a reset repeats every (key, nonce) pair for that route                    | §10.1; the persistence is an implementation obligation                                                   |
| A5  | Epoch rotation invalidates a route and its derived keys                                                                                                                                | high — a route used across two epochs would derive keys under two route ids      | §9, §10.1                                                                                                |
| A6  | The relay's per-route high-water mark tolerates **no reordering** on a route                                                                                                           | medium — out-of-order delivery causes a drop, not a mis-delivery                 | §10.2; stated as a cost of the mechanism                                                                 |
| A7  | A relay's replay cache is bounded and evicted deterministically, and the high-water mark — not the cache — is what rejects a replay                                                    | medium — if the cache is the only defence, eviction reopens the replay hole      | §10.2                                                                                                    |
| A8  | The BLAKE3 keyed-mode extract/expand construction is acceptable as the session KDF, and RFC-0853 §1.1's "RFC 5869 with HMAC-BLAKE3" wording is to be corrected rather than implemented | medium — two implementations claiming conformance would derive different keys    | §4.1; the conformance obligation on RFC-0853 is stated in §4.1 and tracked in §Future Work               |
| A9  | The destination contributes no per-message ephemeral, so the destination layer gives **no forward secrecy against the destination's own static key**                                   | medium — compromise of that key exposes every past destination layer             | §3.3 states the limitation explicitly; the ephemeral-ephemeral alternative is §Future Work               |
| A10 | The cleartext header's `message_id`, hop index and `dest_ephemeral_public` leak volume, route length and the existence of a destination layer                                          | low — traffic analysis, not a forgery                                            | §Security Considerations → Traffic Analysis, stated as not mitigated                                     |

## Lifecycle Requirements

The onion's stateful actors are the source's per-route counter and the relay's per-route
high-water mark and replay cache. Everything else is derived and stateless.

| Actor       | State                     | Transition                               | Trigger                                    | Deterministic | Side effect                       |
| ----------- | ------------------------- | ---------------------------------------- | ------------------------------------------ | ------------- | --------------------------------- |
| Source      | per-route counter         | increment and persist                    | before emitting an envelope                | yes           | one durable write per message     |
| Source      | route                     | created → used → rotated → invalidated   | route construction, rotation, epoch change | yes           | new route id and new derived keys |
| Relay       | per-route high-water mark | advance                                  | after the hop MAC verifies                 | yes           | one 8-byte store per route        |
| Relay       | replay cache entry        | insert                                   | after the hop MAC verifies                 | yes           | bounded by the §10.2 entry bound  |
| Relay       | replay cache entry        | evict                                    | when the cache is full                     | yes           | deterministic eviction order      |
| Relay       | envelope                  | received → verified → peeled → forwarded | per inbound envelope                       | yes           | one forwarding action             |
| Destination | destination layer         | received → opened                        | per inbound destination layer              | yes           | the payload is released           |

**Route lifecycle.** A route is created with a route id that binds its ordered hop list
(§2.1). It is used for as many messages as the source's counter allows. It is **rotated**
(§9) when the operator asks for it, and it is **invalidated** when the epoch rotates (§10.1),
at which point its derived keys are void and its counter restarts under a new route id.

**Message lifecycle.** Constructed (one AEAD per hop per purpose, §3.1), relayed (peeled and
forwarded, §3.2), delivered (the destination opens the destination layer, §2.7.1). A message
that is dropped at any hop is dropped, never retried by the protocol.

**Replay-state lifecycle.** The high-water mark for a route is created at the first envelope
seen for that route and advanced only after the hop MAC verifies (§10.2). It is evicted when
the route ages out of the relay's route set. The replay cache is bounded and evicted
deterministically (§10.2).

## Determinism Requirements

| Property                                  | Deterministic?                | Rule                                                                           |
| ----------------------------------------- | ----------------------------- | ------------------------------------------------------------------------------ |
| The route id                              | yes                           | a pure function of the route's preimage (§2.1)                                 |
| The layered route root                    | yes                           | a pure function of the ordered hop leaves (§2.6)                               |
| The inclusion paths                       | yes                           | a pure function of the hop count and the leaf index (§2.6)                     |
| The session keys, the nonces, the MAC key | yes, given the shared secrets | a pure function of the shared secret and the labelled info (§4.1, §4.2)        |
| The wire format                           | yes                           | fixed offsets and lengths (§2.7)                                               |
| The ephemeral private keys                | **no**                        | they depend on the source's secret and a fresh per-message value (§3.1, §10.1) |
| The `message_id`                          | **no**                        | it depends on the source's durable per-route counter (§10.1)                   |
| The cover traffic                         | **no**                        | it is jitter by design (§6)                                                    |

Two nodes holding the same envelope and the same inputs reach the same verdict: every check is
a comparison, a set membership or a derivation, and none of them reads a clock. The relay's
own clock is not consulted by the onion at all — expiry is a property of the route's epoch
(§10.1), not of a timestamp.

**RFC-0008 execution class.** The derivations (route id, tree, keys, nonces, MAC) are
**Class A**: pure, deterministic, no IO, no clock. The AEAD operations (ChaCha20-Poly1305) and
the X25519 agreements are **Class B**: deterministic in their output but cost-bearing. The
protocol as a whole is therefore Class A for its decisions and Class B for its cryptography, and
the shipped code's class annotations in `crates/octo-network/src/orr/` are reconciled to that
in §Implementation Phases. Note that the randomisation (the ephemeral keys, the `message_id`,
the cover traffic) is confined to the **source** and to the **transport**, never to a
verification step: a relay's decision depends only on values it was given.

## Error Handling

Every failure on the onion path is a **drop**, with two exceptions: the source refuses to emit
an envelope it cannot construct safely, and a relay refuses to forward one it cannot verify.

| Condition                                                                                                            | Error                                      | Who acts | What the peer learns                | Source/Ref             |
| -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ | -------- | ----------------------------------- | ---------------------- |
| The envelope's hop index does not match the receiving hop                                                            | `InvalidHopIndex { index, max }`           | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The hop MAC does not verify                                                                                          | `MacVerificationFailed { hop_index }`      | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The AEAD does not open (wrong key, wrong nonce, tampered ciphertext)                                                 | `DecryptionFailed { hop_index }`           | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The envelope is a replay (the freshness witness is not above the high-water mark, or the replay cache holds the key) | `ReplayDetected { route_id, sequence }`    | relay    | nothing beyond the drop             | `orr/error.rs`, §10.2  |
| The route's epoch has passed                                                                                         | `RouteExpired { route_id, epoch }`         | relay    | nothing beyond the drop             | `orr/error.rs`, §10.1  |
| The hop count is not the route's                                                                                     | `InvalidRouteCount { expected, actual }`   | source   | — (the source refuses to construct) | `orr/error.rs`         |
| Every transport for the next hop has failed                                                                          | `TransportFallbackExhausted { hop_index }` | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The cover traffic could not be produced                                                                              | `CoverTrafficGenerationFailed { reason }`  | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The envelope's domain is outside the mission's anonymity set                                                         | `DomainIsolationViolation { .. }`          | relay    | nothing beyond the drop             | `orr/error.rs`, §7     |
| A forward secrecy invariant was violated (a key survived its scope)                                                  | `ForwardSecrecyViolation { detail }`       | node     | — (a local invariant)               | `orr/error.rs`         |
| The envelope would exceed the carrier ceiling                                                                        | the source DROPS it                        | source   | nothing — it is never emitted       | §2.7.3                 |
| The protocol version is not one this node speaks                                                                     | the relay DROPS it                         | relay    | nothing beyond the drop             | §2.7.1, §Compatibility |
| The `message_id` would collide within the route                                                                      | the source REFUSES to emit                 | source   | — (nothing is emitted)              | §10.1                  |
| The shared secret is all zero                                                                                        | the node REFUSES to proceed                | node     | — (nothing is forwarded)            | §3.1, §3.2             |

**What is missing from the code.** `OrrError` has no variant for the protocol-version refusal,
the oversize drop, the message-id collision, the all-zero shared secret, or the destination
descriptor failure — the five conditions the corrected protocol adds. Those variants are an
implementation obligation (§Implementation Phases), not a wire change.

**The oracle rule.** No failure may distinguish itself to a remote party beyond what the timing
already leaks: a MAC failure and an AEAD failure must be indistinguishable to the sender, and
neither may be reported back. The two are separate variants in the code for the operator's
benefit, not for the peer's.

## Adversary Analysis

The 5-Question Adversary Test, answered for **the specification as corrected by revision
1.3.0**. The shipped code does not implement the corrected protocol (§Key Files to Modify
says so, and the review record says so), so the defense answer distinguishes what the
SPECIFICATION provides from what the CODE currently provides.

| Question                             | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | The peers that hold a name and not a key: a source that knows a destination's gateway id but not its key material; a destination that receives a payload no relay can read; and a network operator whose relays learn nothing about the payload's contents. The beneficiaries are exactly the parties the protocol's isolation rules name.                                                                                                                                                                                                                                                                                                                      |
| **What does it cost them?**          | One AEAD per hop per message purpose, one X25519 agreement per hop, one keyed MAC per hop, and a durable counter write per message at the source.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| **What do they gain if successful?** | Against a relay: the payload, unless the relay is the exit AND the destination layer is missing or malformed. Against an observer: the payload's contents, the route beyond the next hop, and the destination's key material. Against the source: nothing — the source chose the route. The defenses that make those gains unavailable are the per-purpose nonces (§4.2), the per-hop MAC over the whole inner payload (§3.1 step 2k), the destination layer as the innermost layer (§2.7.1), and the fresh per-message ephemerals (§3.1).                                                                                                                      |
| **What's our defense?**              | The corrected construction: one AEAD per purpose with domain-separated nonces and no shared (key, nonce); fresh per-message ephemeral keys that are not derivable from public data; a route id that binds the ordered hop list; a Merkle-bound route root with specified verification; a destination layer only the destination can open; a durable per-route message-id uniqueness rule with a relay-side freshness witness; a separated MAC key compared in constant time; and explicit bounds on hops, payload and state. **In the CODE today: none of these is implemented** — the four round-2 CRITICALs are still live in `crates/octo-network/src/orr/`. |
| **What's the residual risk?**        | The destination layer gives no forward secrecy against the destination's own static key (§3.3). The cleartext header leaks per-route volume, the route length and the existence of a destination layer (§Security Considerations → Traffic Analysis). The route commitment is a self-consistency check, not an authentication of the route (§2.6). The destination layer is a static-key agreement with no contributory behaviour (§3.3). And until mission `0858b` lands, the code implements none of the corrected protocol, so the onion **MUST NOT** be advertised as providing relay-resistant confidentiality.                                            |

## Performance Targets

| Metric                 | Target       | Measurement                          |
| ---------------------- | ------------ | ------------------------------------ |
| Onion construction     | <10ms        | 5-hop route with ChaCha20-Poly1305   |
| Per-hop decryption     | <2ms         | Single layer peel + forward          |
| End-to-end latency     | <1s          | 5-hop route across 3 transport types |
| Cover traffic overhead | <30%         | Ratio of cover to real envelopes     |
| Key derivation         | <1ms         | HKDF-BLAKE3 per hop                  |
| Route construction     | <5ms         | DRS-based 5-hop selection            |
| Throughput per gateway | >500 onion/s | Sustained onion processing           |

## Security Considerations

### Cryptographic Attacks

| Attack            | Impact   | Mitigation                                                                                                   |
| ----------------- | -------- | ------------------------------------------------------------------------------------------------------------ |
| Key compromise    | High     | Forward secrecy via ephemeral keys; **no forward secrecy at the destination** (§3.3)                         |
| Replay attack     | High     | Durable per-route `message_id` uniqueness (§10.1) plus the relay's replay window (§10.2)                     |
| MAC forgery       | Critical | BLAKE3-**keyed** MAC under a key separated from the AEAD key, compared in constant time (§3.1 step 2k, §4.1) |
| Decryption oracle | Critical | Authenticated encryption (ChaCha20-Poly1305)                                                                 |
| Small-order point | High     | All-zero shared-secret rejection on every agreement (§3.1, §3.2, §3.3)                                       |
| Nonce reuse       | Critical | One nonce per purpose, distinct info strings, and a fresh `message_id` per message (§4.2, §10.1)             |

### Traffic Analysis

| Attack                                     | Impact | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------------ | ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Timing correlation                         | High   | Cover traffic + jitter                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Size analysis                              | Medium | Fixed-size envelope padding                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Volume analysis                            | Medium | Proportional cover traffic                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Intersection attack                        | Medium | Mission-scoped anonymity sets                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Per-route message volume                   | Medium | **Stated, not mitigated.** The `message_id` is in the cleartext header, so any observer can count a source's messages per route. The relay's hop index is in the cleartext hop record, so the route length is public too (§2.3). The route commitment does not hide either                                                                                                                                                                                                                                  |
| Destination identification from the header | Medium | **Stated, not mitigated.** `dest_ephemeral_public` is in the cleartext header (§2.7.1) and is visible to every relay and to a passive observer. A relay cannot derive `dest_key` from it — that needs the destination's static private key — so it cannot identify the destination by computation, but it learns that a destination layer exists. The **exit** relay learns the destination's gateway id outright, because it must forward to it; §2.7.1 states this and this revision does not mitigate it |
| Outer-header tampering                     | Medium | **Denial of service, not forgery.** The hop MAC covers `route_id`, `message_id` and `freshness_witness`; the other header fields are not covered. Rewriting them makes the commitment check or the AEAD fail, so the envelope is dropped. It cannot produce an accepted envelope (§10 Replay Protection)                                                                                                                                                                                                    |

### Relay-Level Attacks

| Attack               | Impact | Mitigation                       |
| -------------------- | ------ | -------------------------------- |
| Sybil relays         | High   | Trust scoring + stake (RFC-0860) |
| Selective forwarding | Medium | Proof-of-Relay verification      |
| Route manipulation   | High   | DRS deterministic selection      |
| Eclipse attack       | High   | Multi-transport diversity        |

## Adversarial Review

**Revised in v1.3.0.** This section records the review rounds that actually happened, states
which findings are closed in the **specification** and which are closed in the **code**, and
records round 3.

### Review rounds

| Round                                                   | Date       | Artifacts                                                                                                                                                                         | Findings                                                                                                                                                                                             |
| ------------------------------------------------------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rounds 1–4                                              | 2026-05-27 | `docs/reviews/rfc-0858-adversarial-review-final.md`, `docs/reviews/code-review-r1-ocrypt-dps-pce.md`, `docs/reviews/code-review-r1-mon-drs-dom-orr-porelay.md`                    | 35 findings, reported as "fixed"                                                                                                                                                                     |
| Round 2 (layered onion)                                 | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r2-crypto.md`, `docs/reviews/orr-layered-onion-review-r2-routing.md`, `docs/reviews/rfc-0858-conformance-and-acceptance-review-r2.md`      | 67 raw findings across three lenses, **57 distinct** after de-duplication                                                                                                                            |
| Round 3 (spec completeness, gap and acceptance, crypto) | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r3-consistency.md`, `docs/reviews/orr-layered-onion-review-r3-gap-and-acceptance.md`, `docs/reviews/orr-layered-onion-review-r3-crypto.md` | **64 findings** across three lenses: consistency 19 (1C/5H/9M/4L), gap and acceptance 34 (4C/10H/16M/4L), crypto 11 (2C/5H/3M/1L) — **7 CRITICAL, 20 HIGH, 28 MEDIUM, 9 LOW**                        |
| Round 4 (bounded verification of v1.3.1)                | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r4-verification.md`                                                                                                                        | **5 findings**: 1 HIGH, 3 MEDIUM, 1 LOW — five bounded checks over the wire-format arithmetic, the instruction layout, the destination layer and the published vectors                               |
| Round 5 (full re-derivation of v1.3.2)                  | 2026-11-21 | this section                                                                                                                                                                      | The re-derivation that produced v1.3.2: it rebuilt every vector from the text with an independent implementation and found **four structural defects** that round 4's bounded checks could not reach |

**The count, reconciled (closes ONION-R3-CONS-19 and ONION-R3-GAP-28).** The numbers 29, 35
and 67 all appeared in v1.2.0 for overlapping things, and the document was its own worst
critic. The true numbers, stated once:

- The **2026-05-27 rounds (rounds 1–4)** produced **35 findings**. The "29 fixes (4C, 8H,
  11M, 6L)" figure in the §Version History row for 1.1.0 was the count of the fixes the
  amendment claimed to have applied — a different thing from the count of the findings. The
  §Version History row now says 35 findings, with the severity breakdown of the findings
  themselves.
- The **round-2** count is **67 raw findings across three lenses, 57 distinct defects after
  de-duplication**. Both numbers now appear wherever the round-2 count appears.
- The **round-3** count is **64 findings across three lenses**, broken down above.

**The earlier rounds' fixes were prose-only — with two exceptions, and the exceptions matter.**
v1.2.0 stated flatly that "the earlier rounds' 35 fixes were prose-only", which was **false as
written**. The accurate statement is narrower, and is this one:

| Earlier finding                                                    | Closed in the specification? | Closed in the code?                                                                                                                                                                                                                         |
| ------------------------------------------------------------------ | ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The `OrrError` taxonomy of §2.4 (added in the 2026-05-27 revision) | Yes                          | **Yes.** `crates/octo-network/src/orr/error.rs` carries all ten v1.2.0 variants with matching fields (the two v1.3.0 variants are added by this revision)                                                                                   |
| Binding `route_id` into the nonce derivation                       | Yes                          | **Yes.** `crates/octo-network/src/orr/session.rs` binds `route_id` into the derivation info (the round-2 adjudication records it as closed)                                                                                                 |
| The **KDF alignment** to one family (`ocrypt:onion:v2:*`)          | Yes                          | **No.** The shipped path uses the salts `"orr:hop_session:v1"` and `"orr:hop_nonce:v1"` with the info bytes in the opposite order; the RFC-canonical derivation lives in `crates/octo-network/src/ocrypt/onion.rs` with **zero call sites** |
| The **hop MAC key separation** from the AEAD key                   | Yes                          | **No.** The shipped `compute_hop_mac` is an unkeyed BLAKE3 over the session key (§4.1)                                                                                                                                                      |
| The **constant-time MAC comparison**                               | Yes                          | **No.** The shipped comparison is `!=`                                                                                                                                                                                                      |
| The **route id binding the ordered hop list**                      | Yes                          | **No.** The shipped `OnionRoute::derive_route_id` does not bind the hop list                                                                                                                                                                |
| The **destination layer**                                          | Yes                          | **No.** No destination layer exists in the shipped code                                                                                                                                                                                     |
| The **one nonce per purpose**                                      | Yes                          | **No.** The shipped path derives one nonce per hop and uses it for both plaintexts                                                                                                                                                          |

**Two supporting claims in v1.2.0 were also wrong, and are corrected here.** v1.2.0 said that
`crates/octo-network/src/drs/mission_routing.rs` "duplicates that second derivation"; it
duplicates the **session-key** derivation (`orr:hop_session:v1`), not the nonce derivation.
And v1.2.0 named the dead module's nonce domain as `"ocrypt:nonce:v1"`; the code uses
`"ocrypt:onion:nonce:v1"`.

### The four cross-confirmed CRITICAL findings

Three independent lenses examined the layered onion and agreed on these four. The
cross-confirmation is why they are CRITICAL and not HIGH.

| ID  | Finding                                                                                                                                                                                                                          | Closed in this revision?                                                                                                                                                                                                                                    |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C1  | One `(key, nonce)` encrypts both the payload fragment and the next-hop instructions in every layer, so ChaCha20-Poly1305 reuses the keystream and the Poly1305 key; the reviewer recovered the payload prefix at the entry relay | **Yes, in the spec** — §3.1 Encryption Construction, §4.2 Nonce Construction, Test Vector 4. **Not closed in code.** Round 3 adds: the separation holds only if `message_id` never repeats, which v1.2.0 left unenforced — now §10.1                        |
| C2  | The per-hop ephemeral private key is derived from the **public** route id, so any observer recomputes every hop's key; there is no forward secrecy                                                                               | **Yes, in the spec** — §3.1 Encryption Construction, §3.3 Forward Secrecy. **Not closed in code**                                                                                                                                                           |
| C3  | The route id does not commit to the middle hops, so two routes share derived keys and nonces                                                                                                                                     | **Yes, in the spec** — §2.1 OnionRoute, §2.6 Route Commitment, Test Vector 1. **Not closed in code**                                                                                                                                                        |
| C4  | The exit relay recovers the plaintext payload (no destination layer), and the RFC's own canonical KDF is dead code while a second, different KDF is shipped                                                                      | **Partly, in the spec.** The destination layer is now specified **and openable** — v1.2.0 specified a layer the destination could not open, because `dest_ephemeral_public` was never transmitted; §2.7.1 and §3.1 step 1b fix that. **Not closed in code** |

### Round 3 — what this revision closes, and what it does not

Round 3 ran three lenses over the v1.2.0 document: a **consistency** lens (19 findings), a
**gap-and-acceptance** lens (34 findings) and a **crypto-design** lens (11 findings). This
revision closes the **spec-completeness half** — the findings whose fix is to make the
document say what it means.

| Finding                                                                                                   | Severity | Closed in v1.3.0?                                                                                                                                                                                                                                                                                                                                                 |
| --------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ONION-R3-CONS-1 — no envelope wire format; the three descriptions of it disagree                          | CRITICAL | **Closed.** §2.7 Wire Format defines the outer header (172 bytes, field by field), the hop record (354 bytes), the instruction block (96 bytes), the destination descriptor, the assembly and the sizes; §2.1, §2.2, §2.6, §3 and §10 now refer to it and no longer describe the envelope a second time                                                           |
| ONION-R3-CONS-2 — Vector 5's `diversity_hash` and `commitment` do not reproduce                           | HIGH     | **Closed.** §2.6 pins the diversity score width to 8 bytes big-endian; the digest and the commitment now reproduce, and the preimage is printed                                                                                                                                                                                                                   |
| ONION-R3-CONS-3 — Vector 4's legacy half is not reproducible and the legacy derivation is under-specified | HIGH     | **Closed.** The legacy derivation is pinned in Vector 4 and the legacy bytes are republished from it                                                                                                                                                                                                                                                              |
| ONION-R3-CONS-4 — §Compatibility's version gating has nothing on the wire to gate on                      | HIGH     | **Closed.** The onion's own `protocol_version` field is defined at offset 96 of the outer header (§2.7.1, §2.7.6), and §2.7.6 and §Compatibility state that this field — and not the RFC-0850 carrier's version and not RFC-0871's `NodeEnvelope::verify_version` — is what the version-gated drop keys off                                                       |
| ONION-R3-CONS-5 — the 96-byte instruction block has no layout                                             | HIGH     | **Closed.** §2.7.3 gives the byte-by-byte layout of the 96-byte block, which is the layout the shipped code builds and parses; the transport vector root is not in the block and is taken from the relay's own, MAC-authenticated, hop record                                                                                                                     |
| ONION-R3-CONS-6 — the maximum envelope exceeds every carrier ceiling, with no oversize rule               | HIGH     | **Closed.** §2.7.7 defines `MAX_PLAINTEXT`, the drop-not-truncate rule for the source, the oversize drop for the relay, and the fragmentation boundary                                                                                                                                                                                                            |
| ONION-R3-CONS-7 — the destination cannot find the commitment "inside the destination layer"               | MEDIUM   | **Closed by removing the instruction.** The route commitment does not travel on the wire at all (§2.6, §2.7.1); the destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4, which carries the route id, the message id, the destination ephemeral key and the layered route root, and the destination cross-checks those against the header |
| ONION-R3-CONS-8 — §3.2 has no replay step                                                                 | MEDIUM   | **Closed.** The replay check is step 6 and the replay-key insert is step 11 of the §3.2 procedure; §10.2 now refers to those steps                                                                                                                                                                                                                                |
| ONION-R3-CONS-9 — the instruction padding is unspecified and the MAC's coverage of it is undefined        | MEDIUM   | **Closed.** §2.7.3 states the padding rule — the 16 bytes after the AEAD tag are required, are zero, and a relay MUST verify them — and §3.1 step 2k states the exact MAC preimage, which covers the whole 128-byte field                                                                                                                                         |
| ONION-R3-CONS-10 — §4.1's table and §3.3 contradict §3.1 about the destination ephemeral key              | MEDIUM   | **Closed.** §3.1 step 1b defines `dest_ephemeral_public` and places it in the header; §4.1's table row is corrected                                                                                                                                                                                                                                               |
| ONION-R3-CONS-11 — three inconsistent formulations of "the route id is not a key-derivation input"        | MEDIUM   | **Closed.** One formulation, in §2.1 and §3.3, and the route id is now in the **header**, not derived from it                                                                                                                                                                                                                                                     |
| ONION-R3-CONS-12 — the "prose-only" claim is false as written                                             | MEDIUM   | **Closed.** The table above states exactly which earlier findings are closed in code and which are not                                                                                                                                                                                                                                                            |
| ONION-R3-CONS-13 — the six BLUEPRINT sections are still missing                                           | MEDIUM   | **Closed in revision 1.3.1.** §Roles and Authorities (with the Role/Authority Coverage Table), §Implicit Assumptions Audit, §Lifecycle Requirements, §Determinism Requirements, §Error Handling and §Adversary Analysis are now written, specific to this protocol, and consistent with §2.3, §3.1, §3.2, §10 and the code's own error taxonomy                   |
| ONION-R3-CONS-14 — §Key Files names eleven files that do not exist                                        | MEDIUM   | **Closed.** The list is rewritten against the real tree                                                                                                                                                                                                                                                                                                           |
| ONION-R3-CONS-15 — the inclusion path is unauthenticated                                                  | MEDIUM   | **Closed.** The hop MAC preimage now covers the inclusion path (§3.1 step 2k)                                                                                                                                                                                                                                                                                     |
| ONION-R3-CONS-16 — §2.3 and §3.2 disagree about what the entry relay knows                                | LOW      | **Closed.** §2.3 and the §3.2 knowledge table now say the same thing                                                                                                                                                                                                                                                                                              |
| ONION-R3-CONS-17 — the §4.1 table's framing and its AAD length are wrong                                  | LOW      | **Closed.** The AAD length is corrected to 19 + 2 + 32 + 32 + 1 = 86 bytes                                                                                                                                                                                                                                                                                        |
| ONION-R3-CONS-18 — the cross-RFC execution-class contradiction                                            | LOW      | **Partly closed.** RFC-0858's table is stated against this RFC's own operations; the RFC-0856 side is a cross-RFC change and is deferred                                                                                                                                                                                                                          |
| ONION-R3-CONS-19 — the "29 fixes" versus "35 findings" disagreement                                       | LOW      | **Closed.** Reconciled above and in §Version History                                                                                                                                                                                                                                                                                                              |
| ONION-R3-GAP-15 — there is no outer-header type                                                           | MEDIUM   | **Closed.** §2.7.1 defines it, byte for byte                                                                                                                                                                                                                                                                                                                      |
| ONION-R3-GAP-24 — Vector 5's `diversity_hash` is not reproducible from the spec's text                    | MEDIUM   | **Closed.** As CONS-2                                                                                                                                                                                                                                                                                                                                             |
| ONION-R3-GAP-25 — Vector 4's legacy bytes are not reproducible from the printed formula                   | LOW      | **Closed.** As CONS-3                                                                                                                                                                                                                                                                                                                                             |
| ONION-R3-GAP-26 — §Key Files names twelve files that do not exist                                         | MEDIUM   | **Closed.** As CONS-14                                                                                                                                                                                                                                                                                                                                            |
| ONION-R3-GAP-28 — the version history and the adversarial review disagree about the count                 | MEDIUM   | **Closed.** As CONS-19                                                                                                                                                                                                                                                                                                                                            |
| ONION-R3-GAP-32 — no contributory-behaviour check on the X25519 shared secret                             | MEDIUM   | **Closed in the spec.** §3.1, §3.2 and §3.3 now require the all-zero shared-secret check; the code does not implement it                                                                                                                                                                                                                                          |
| ONION-R3-GAP-33 — §2.2 and §2.3 contradict each other on `hop_index`                                      | MEDIUM   | **Closed.** The hop index is a field of the hop record and is stated as public in §2.3                                                                                                                                                                                                                                                                            |
| ONION-R3-GAP-34 — the round-2 finding count is stated without its de-duplication qualifier                | LOW      | **Closed.** "67 raw / 57 distinct" now appears in both places                                                                                                                                                                                                                                                                                                     |
| ONION-R3-CRYPTO-1 — the `message_id` freshness MUST has no mechanism                                      | CRITICAL | **Closed.** §10.1 specifies an enforceable mechanism: a durable per-route monotonic counter, or a persistent used-set, with refusal on a suspected collision; the counter is put on the wire as the header's `freshness_witness` and §10.2 gives the relay a per-route high-water mark, so replay rejection does not depend on an evictable cache                 |
| ONION-R3-CRYPTO-2 — the destination layer is unopenable: `dest_ephemeral_public` is never transmitted     | CRITICAL | **Closed.** `dest_ephemeral_public` is a field of the outer header at offset 100 (§2.7.1); the destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4, specified byte for byte, and §2.7.1 states plainly who learns the ephemeral key and what the exit relay learns anyway                                                                |
| ONION-R3-CRYPTO-3 — the "HKDF-BLAKE3 per RFC-0853" conformance claim is false as written                  | HIGH     | **Closed in this RFC.** §4.1 now says plainly what the construction is and is not, and names the RFC-0853 amendment as an obligation. **RFC-0853 itself is unchanged and remains divergent**                                                                                                                                                                      |
| ONION-R3-CRYPTO-4 — the route commitment is self-consistency only                                         | HIGH     | **Closed by stating it.** §2.6 now says exactly what a relay and what the destination can conclude, and against which expected value, and says plainly that route poisoning is not defeated by the commitment                                                                                                                                                     |
| ONION-R3-CRYPTO-5 — the inclusion path has no direction bit and the depth claim is false                  | HIGH     | **Closed.** The tree rule is the odd-level duplication (not "power of two"), the sibling rule and the direction rule are given, the depth formula is stated for every permitted hop count, and Vector 12 pins the shapes for 5 and 6                                                                                                                              |
| ONION-R3-CRYPTO-6 — the destination layer is a static-key agreement with no contributory check            | HIGH     | **Partly closed.** The all-zero shared-secret check is now required (§3.1, §3.2). The destination's lack of forward secrecy against its own static key is now stated (§3.3) rather than left implicit; making the destination layer ephemeral–ephemeral is a design change and is deferred                                                                        |
| ONION-R3-CRYPTO-7 — the hop MAC's preimage is not byte-exact and constant time is not a MUST              | HIGH     | **Closed.** §3.1 step 2k gives the preimage byte for byte; §4.1 makes the constant-time comparison a MUST and rejects the unkeyed shipped form                                                                                                                                                                                                                    |
| ONION-R3-CRYPTO-9 — §2.3 and §3.2 disagree about whether the entry relay knows the source                 | MEDIUM   | **Closed.** As CONS-16                                                                                                                                                                                                                                                                                                                                            |
| ONION-R3-CRYPTO-10 — replay detection depends on the unenforced `message_id` uniqueness                   | MEDIUM   | **Closed.** §10.1 makes the source-side guarantee the primary defence and §10.2 states that the relay's window is the weaker, evictable one; the destination keeps its own persistent set                                                                                                                                                                         |
| ONION-R3-CRYPTO-11 — `message_id` is public and the header is not integrity-protected before the hop MAC  | LOW      | **Closed by stating it.** §10 and §Security Considerations → Traffic Analysis now state the leak and that header tampering is denial of service, not forgery                                                                                                                                                                                                      |

**Round 3 found two of round 2's "closed in the specification only" constructions still
unusable, and that is recorded here rather than smoothed over.** Round 2 closed its four
CRITICALs _in the specification_, and round 3 tested those closures against the text rather
than against the prose:

| Round-2 closure                       | What round 3 found                                                                                                                                                                                                                                                    | Now                                                                                                                                                                                                                                                                                    |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| "The `message_id` MUST is not a wish" | The v1.2.0 text made the uniqueness of `message_id` a bare MUST with a _recommended_ mechanism. A counter that resets on restart repeats every `(key, nonce)` pair **and** the ephemeral key of that route, so the nonce separation of §4.2 does not hold in practice | **Closed in v1.3.0** — §10.1 gives an enforceable mechanism (a durable per-route monotonic counter, or a persistent used-set), refusal rather than re-derivation on a suspected collision, and §10.2 a relay-side freshness high-water mark that does not depend on an evictable cache |
| "The destination layer is specified"  | The v1.2.0 destination layer was **unopenable**: the destination derived `dest_shared` from `dest_ephemeral_public`, and that value was never transmitted                                                                                                             | **Closed in v1.3.0** — `dest_ephemeral_public` is a field of the outer header (§2.7.1) and the destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4, which is specified byte for byte                                                                          |

A closure that says "closed in the specification" is a claim about the **text**, and round 3
showed that two of round 2's claims were true of the prose and false of the protocol: a MUST
without a mechanism is not a mechanism, and a layer nobody can open is not a layer. Every
closure in the table below therefore states what is closed **in the text** and what remains
open **in the code**, and the two rows above are the reason the distinction is there.

**What is left for the second pass, and why.**

- **The six BLUEPRINT template sections** — §Roles and Authorities, the Role/Authority
  Coverage Table, §Lifecycle Requirements, §Determinism Requirements, §Error Handling,
  §Implicit Assumptions Audit and §Adversary Analysis (ONION-R3-CONS-13, ONION-R3-GAP-27) —
  **closed in revision 1.3.1**. They were deferred out of revision 1.3.0 because they need the
  whole document, and the whole document is now written.
- **The crypto-design items** — making the destination layer ephemeral–ephemeral
  (ONION-R3-CRYPTO-6), the RFC-0853 amendment of the HKDF wording and the removal of the
  `ocrypt:onion:v1` domains (ONION-R3-CRYPTO-3), the RFC-0856 execution-class alignment
  (ONION-R3-CONS-18), the byte-level encoding of RFC-0856 §5.3's transport vector root, and
  the six code findings that are implementation work rather than specification work
  (ONION-R3-GAP-13, -17, -29, -30, -31 and ONION-R3-CRYPTO-8). These are a different lens's
  scope and are deliberately not duplicated here.
- **The code findings** — the whole spec-to-code gap (ONION-R3-GAP-1 to -23, -29 to -32,
  -34) is closed by the implementation, not by the document. This revision names every file
  that must change (§Key Files to Modify) and states, for each requirement it adds, that the
  shipped code is **not conformant** with it.

### Round 4 — the bounded verification of v1.3.1, and the four defects it could not reach

Round 4 checked five bounded properties of v1.3.1: the wire-format arithmetic, the
instruction block's layout, the destination layer, the reproducibility of two published
vectors, and the enforceability of the `message_id` mechanism. Four passed; the fifth came
back partial. The pass returned **five findings** — one HIGH, three MEDIUM, one LOW — and
v1.3.2 closes all five:

| Finding                                                                                                                               | Severity | What v1.3.2 does                                                                                                                                                           |
| ------------------------------------------------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ONION-R4-1 — the published `hop_mac` reproduces only when the 8-byte `freshness_witness` is left **out** of the §3.1 step 2k preimage | HIGH     | **Closed.** The witness is not optional — §10.2's replay defence depends on it — so v1.3.2 republishes the MAC **with the witness in the preimage** (Vectors 4 and 9)      |
| ONION-R4-2 — Vector 4's instruction block is **98 bytes** and is labelled "128 bytes"                                                 | MEDIUM   | **Closed.** The block is the 96-byte block of §2.7.3 and Vector 8 (reserved region 26 bytes, not 30), and the label now says 96                                            |
| ONION-R4-3 — Vector 7 pairs `message_id = BB x 32` with `freshness_witness = 0`, a pair no source can emit                            | MEDIUM   | **Closed.** The vectors use the **derived** counter-0 message id (Vector 11) and witness 0, which is the pair a conforming source emits for its first message on the route |
| ONION-R4-4 — three formulations of the rule that a public value must not suffice to derive a key                                      | MEDIUM   | **Closed.** §2.1, §3.1 step 2a and §3.3 now all say the same thing: a public value MAY be bound as context, but the derivation's input keying material MUST be secret      |
| ONION-R4-5 — §4.1 says the salt is the label, but two labels exceed 32 bytes and the primitive truncates it                           | LOW      | **Closed.** §4.1 states the truncation rule, names the two affected labels and marks their salt column "truncated to 32 B"                                                 |

**What round 4 could not reach, and what the round-5 re-derivation found.** A bounded pass
over a document is computed with the same reading of the text the document itself uses, so
it cannot see a contradiction **between** two sections; it can only see that one stated
property does not hold. Round 4 checked the properties it was given and found them sound.
v1.3.2 therefore re-derived **every** published value — the whole three-hop envelope, every
key, nonce, MAC, blob and record — with an independent implementation written against the
text alone, and that re-derivation found **four structural defects** no bounded check had
reached:

1. **The layering model contradicted itself between §3.1 and §2.7.5.** §3.1 step 2 defined
   the layer's plaintext as `destination_payload` for every hop, set the next layer to the
   previous ciphertext, and named a field `encrypted_payload[i]` that the hop record of
   §2.7.2 **does not contain**. Under that wording the hop records of hops 1 to
   `hop_count - 1` were never transmitted at all, and a relay had nothing to forward.
   §2.7.5 nests each next hop's record inside the current hop's payload blob, which is the
   only structure in which a relay can find the next record without a length prefix.
   v1.3.2 makes §3.1 step 2j, 2k and 2l say so, and the hop MAC now covers the payload
   blob **as received, tag included**.
2. **The published `(message_id, freshness_witness)` pair was unreachable** — as ONION-R4-3
   above, and at the level of the whole vector set rather than of Vector 7 alone.
3. **The relay's freshness high-water mark would have dropped the first message on every
   route.** §10.2's rule was "witness ≤ mark ⇒ replay", and a mark is naturally initialised
   to zero — but the first message a source emits on a route carries witness **0**. v1.3.2
   states that the mark for a route the relay has not accepted an envelope for is
   **absent**, not zero, and that the comparison applies only when a mark exists.
4. **The salt truncation was implicit.** Two labels of the `ocrypt:onion:v2:*` family are
   longer than 32 bytes, and the primitive truncates the salt but not the info string.
   Nothing said so, and an implementation that used the full label as the salt would derive
   a different key with no internal check able to detect it.

The round-4 vector defect and the round-5 structural defects share one root cause, and it is
the root cause the earlier rounds kept finding: **a document that states a property in
prose and publishes a value that does not satisfy it is not self-verifying.** Every closure
in this section is therefore now accompanied by a value that reproduces from the text, and
the values were produced by an implementation written against the text and nothing else.

### Threat coverage

The "Verification" column below states what exists today. "Specified" means the requirement
exists in this RFC (v1.3.0) and no test exercises it yet; "Not implemented" means there is
neither a requirement nor a test.

| Threat                       | Impact   | Mitigation                                                      | Verification (as of v1.3.0)                                                                                          |
| ---------------------------- | -------- | --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Global passive adversary     | Critical | Cover traffic + multi-transport                                 | Specified; no test exists                                                                                            |
| Entry relay compromise       | High     | Does not know destination                                       | Specified in §3.2 Decryption at Each Relay; no test exists                                                           |
| Exit relay compromise        | High     | Does not know the payload                                       | Specified (destination layer); **not implemented**                                                                   |
| Route poisoning              | High     | DRS determinism + the destination's own policy                  | Specified in §2.6 Route Commitment and §8; **not implemented**; the commitment is a consistency check, not a defence |
| Cover traffic fingerprinting | Medium   | Indistinguishable format                                        | Not implemented                                                                                                      |
| Timing correlation           | High     | Jitter + cover traffic                                          | Not implemented                                                                                                      |
| Sybil relay majority         | Critical | Trust scoring + diversity                                       | Not implemented                                                                                                      |
| Replay of old routes         | High     | Source-side `message_id` uniqueness + the relay's replay window | Specified in §10.1 and §10.2; **not implemented**                                                                    |
| MAC forgery                  | Critical | BLAKE3-keyed MAC under a separated key                          | Specified in §3.1 step 2k and §4.1; **not implemented**                                                              |
| Forward secrecy violation    | High     | Per-message ephemeral keys, zeroization                         | Specified in §3.3 Forward Secrecy; **not implemented**                                                               |
| Nonce reuse across purposes  | Critical | One nonce per purpose, distinct info strings                    | Specified in §4.2 Nonce Construction; **not implemented**                                                            |
| Nonce reuse across messages  | Critical | Durable per-route `message_id` counter                          | Specified in §10.1; **not implemented**                                                                              |
| Small-order shared secret    | High     | All-zero shared-secret rejection                                | Specified in §3.1, §3.2, §3.3; **not implemented**                                                                   |
| Envelope tampering           | Medium   | AEAD integrity, hop MAC, header cross-checks                    | Specified; a tampered header is denial of service, not forgery                                                       |

## Economic Analysis

### Token Integration

| Activity                 | Token  | Rationale                                 |
| ------------------------ | ------ | ----------------------------------------- |
| Onion relay bandwidth    | OCTO-B | Primary resource for multi-hop forwarding |
| Cover traffic generation | OCTO-B | Bandwidth overhead for privacy            |
| Route construction       | OCTO-O | Orchestration of multi-hop paths          |
| Relay uptime             | OCTO-N | Continuous availability for onion paths   |
| Relay proof generation   | OCTO-N | Cryptographic work for verification       |

### Relay Economics

Onion relay rewards are proportional to:

- Layers peeled and forwarded
- Transport diversity provided
- Cover traffic maintained
- Uptime consistency
- Proof-of-Relay compliance

### Cost Model

```text
onion_relay_cost = base_relay_cost * hop_count * (1 + cover_traffic_ratio)
```

Where `cover_traffic_ratio` is the percentage of decoy traffic (default 20%).

## Proof-of-Relay Integration

Relay forwarding proofs (RFC-0860) are attached as the innermost authenticated data in each onion layer. Relay proof generation and verification follow RFC-0860 Section 6. Detailed specification of the `RelayForwardProof` struct and its integration with onion envelopes is defined in RFC-0860.

## Compatibility

### RFC-0843 Integration

ORR extends RFC-0843's native P2P with onion privacy:

- RFC-0843 provides gossipsub for message propagation
- ORR adds layered encryption on top of DOT envelopes
- Onion envelopes can be transported via any DOT carrier
- Native P2P (libp2p) is one of many transport options

### Tor Compatibility

ORR is NOT Tor-compatible but borrows concepts:

- Layered encryption (like Tor cells)
- Per-hop key derivation (like Tor circuit extension)
- Forward secrecy (like Tor's ephemeral keys)
- Multi-hop routing (like Tor circuits)

Differences: multi-transport (Tor is TCP-only), deterministic route selection (Tor uses path selection algorithms), mission-scoped domains (Tor has no concept).

### v1.3.0 Wire Incompatibility and Migration

**Revised in v1.3.0.** v1.2.0 onions and v1.3.0 onions are **not** interchangeable. The
onion's protocol version is a `u16` at **offset 96** of the outer header (§2.7.1,
§2.7.6), with the value `0x0103` for this revision. A peer MUST read it before any
decryption and MUST drop an envelope whose version it does not implement, counting an
**unsupported-version drop** — an outcome distinct from a MAC failure, a commitment failure
and an oversize drop. **This field is the onion's version gate and nothing else is**: the
RFC-0850 carrier envelope has its own `version` field, which versions the DOT envelope and
not the onion, and `NodeEnvelope::verify_version` (RFC-0871) checks the carrier — it MUST
NOT be used as the onion's gate.

The v1.2.0 onion had **no version field on the wire**: the version existed only in prose
(§Compatibility, v1.2.0, claimed "the version is carried in the cleartext outer header"
while no such field existed). A v1.2.0 envelope therefore cannot be parsed as a v1.3.0
envelope at all — the first two bytes of a v1.2.0 envelope are the first two bytes of
whatever the source happened to put there — which is exactly why the field is now specified,
specified in one place, and read first.

**What changed on the wire in v1.3.0.**

1. **The outer header is now defined and carries the protocol version** (§2.7.1). It grew
   from the prose enumeration of §3.1 v1.2.0 ("route_id, message_id, hop_count,
   layered_route_root, the route commitment, the per-hop inclusion paths" — which wrongly
   listed the per-hop inclusion paths as header fields) to a fixed 172-byte structure. The
   route commitment is **not** in it (§2.6); the freshness witness is (§10.1).
2. **The hop record is now defined** (§2.7.2), 354 bytes, with the `encrypted_payload_fragment`
   field deleted and the `encrypted_next_hop` field fixed at 128 bytes.
3. **The next-hop instruction block is pinned at 96 bytes** (§2.7.3), byte for byte the layout
   the shipped code builds and parses, with the reserved region and the 16 padding bytes
   after the AEAD tag required to be zero.
4. **The destination layer is now openable** (§2.7.1, §2.7.4): the destination's ephemeral
   public key is on the wire, and the destination layer's plaintext is the descriptor of
   §2.7.4, which carries no hop descriptor and no inclusion path.
5. **The hop MAC's preimage is now byte-exact** (§3.1 step 2k) and covers the hop record's
   cleartext fields, the header's message-scoped fields and the whole encrypted-next-hop
   field.

**Migration.**

- A v1.3.0 node MUST NOT attempt to peel a v1.2.0 onion. There is no downgrade path and no
  dual-format envelope: the format change is deliberate, and the format was undefined in
  v1.2.0.
- Deployments MUST NOT run v1.2.0 and v1.3.0 peers on the same route. Route selection
  (§8 Route Construction via DRS) MUST pin the protocol version of the hops it selects, so
  that a route is never built from a mix of versions.
- v1.2.0 traffic is expected to drain during the upgrade window; relays drop it and count it
  as an unsupported-version drop.

### v1.2.0 Wire Incompatibility and Migration

**Revised in v1.2.0.** Three changes in this revision break the wire format of every onion
built under v1.1.0:

1. **The nonce derivation.** v1.1.0 derived one nonce per hop and used it for both the
   payload and the instructions. v1.2.0 derives one nonce per purpose, from distinct HKDF
   info strings, in a new KDF family (`ocrypt:onion:v2:*`). A v1.1.0 peer and a v1.2.0 peer
   derive different session keys and different nonces from the same inputs.
2. **The route id preimage.** v1.2.0 binds the ordered hop list through the layered route
   root. A v1.1.0 route id and a v1.2.0 route id for the same route are different values, so
   the derived keys differ even before the KDF family is considered.
3. **The destination layer.** v1.2.0 adds an innermost layer that only the destination can
   open. A v1.2.0 exit relay forwards a blob that a v1.1.0 exit relay would have decrypted as
   the payload.

Consequently **existing onions are incompatible** with v1.2.0 peers, and a v1.1.0 onion
presented to a v1.2.0 relay fails authentication (the hop MAC does not verify) and is dropped.

**Version bump.** The protocol version moves from v1.1.0 to **v1.2.0**. v1.2.0 stated that
the version "is carried in the cleartext outer header of every onion" and that "a relay MUST
drop an envelope whose protocol version it does not implement" — but no version field was
defined on the wire, so there was nothing to gate on. **v1.3.0 defines the field**
(§2.7.1, §2.7.6) and the gate keys off it. The v1.2.0 paragraph is retained as the history
of the intent; the operative rule is the v1.3.0 section above.

**Migration story.**

- The v1.2.0 outer header carries the protocol version, the `route_id`, the `message_id`, the
  `hop_count`, the `layered_route_root` and the route commitment. A v1.2.0 node can read all
  of them before any decryption, which is what lets a mixed deployment drop v1.1.0 traffic
  without ambiguity.
- Deployments MUST NOT run v1.1.0 and v1.2.0 peers on the same route. Route selection
  (§8 Route Construction via DRS) MUST pin the protocol version of the hops it selects, so that
  a route is never built from a mix of versions.
- A source upgraded to v1.2.0 constructs v1.2.0 onions only. There is no downgrade path and
  no dual-format envelope: the format change is deliberate, because the v1.1.0 construction is
  the defect this revision removes, and carrying it forward "for compatibility" would carry
  the payload-recovery attack with it.
- v1.1.0 traffic is expected to drain during the upgrade window; relays drop it and count it
  as an unsupported-version drop, which is distinguishable from a MAC failure.

### Forward Compatibility

- Hop count is variable (future routes can be longer/shorter)
- Transport vectors are extensible (new transport types)
- Cover policies are extensible (new traffic analysis resistance)
- Proof types are extensible (new relay proof mechanisms)
- Encryption algorithms swappable via CryptoSuiteId (RFC-0853)

## Test Vectors

**Revised in v1.3.2.** The vectors below are **byte-exact**: every value is the exact byte
string a conforming implementation MUST produce, computed with the HKDF-BLAKE3 instantiation
of §Key Derivation Function. `hop_index` and `epoch` are big-endian.

**What v1.3.2 changes, and why.**

- **The `message_id` is no longer a free input.** v1.3.1 published the literal `BB x 32` as the
  `message_id` of Vectors 1 to 10 while §10.1 defines a `message_id` as the BLAKE3 digest of
  the route id and the per-route counter. The two are incompatible: `BB x 32` is not the
  message id of **any** counter on this route, so the `(message_id, freshness_witness)` pair
  the outer header carries was **unreachable** — no conforming source could emit it. v1.3.2
  uses the **derived** message id of counter 0 (`9ca45e7e…`, Vector 11) as the vectors'
  `message_id`, with `freshness_witness = 0`, so the pair is exactly the one a conforming
  source emits for its first message on this route.
- **Vector 4 is restated at the exit hop.** v1.3.1's Vector 4 encrypted a bare 24-byte
  payload at hop 0 and called the result "hop 0's layer". That was not a layer of the onion
  described by §2.7.5: §2.7.5 nests each hop's **record** inside the next hop's ciphertext, so
  hop 0's payload plaintext is `record[1] || blob[1]`, not the payload. v1.3.2 states Vector 4
  at the **exit hop**, where the payload plaintext is exactly the destination layer (Vector 10) and the demonstration is byte-exact without inventing a chain.
- **Vector 4's instruction block was 98 bytes, not 96.** v1.3.1 published a block with a
  30-byte reserved region where §2.7.3 specifies 26, and labelled it "128 bytes". The v1.3.2
  block is the same 96-byte block as Vector 8.
- **The hop MAC now covers the freshness witness in the published vector.** v1.3.1's
  `hop_mac` reproduced only when the 8-byte `freshness_witness` was **left out** of the §3.1
  step 2k preimage. The witness is not optional — §10.2's replay defence depends on it — so
  v1.3.2 republishes the MAC with the witness **in** the preimage.
- **Vector 9's hop record and Vector 10's destination layer are recomputed**, because the
  `message_id` changed and because the layered payload blob is now the nested structure
  §2.7.5 defines.

Everything else — the route id, the hop leaves, the Merkle shapes, the route commitment, the
diversity digest and the message-id derivation — is **unchanged** by v1.3.2, because none of
them depends on the `message_id`.

### Common inputs

```text
mission_id              = 0000000000000000000000000000000000000000000000000000000000000000
route_epoch             = 1000            (0x00000000000003E8)
hop_count               = 3
entry_gateway           = 01 x 32         (0x01 repeated 32 times)
exit_gateway            = 04 x 32         (0x04 repeated 32 times)
destination_gateway     = 05 x 32         (0x05 repeated 32 times)
construction_timestamp  = 20260527        (0x00000000013526AF)
source_onion_secret     = C3 x 32         (0xC3 repeated 32 times)
hop 0 relay static X25519 private key = 11 x 32
hop 1 relay static X25519 private key = 33 x 32
hop 2 relay static X25519 private key = 44 x 32
destination static X25519 private key = 22 x 32

ordered hops (entry first):
  hop 0: relay_gateway = 02 x 32, transport_vector_root = A1 x 32
  hop 1: relay_gateway = 03 x 32, transport_vector_root = A2 x 32
  hop 2: relay_gateway = 04 x 32, transport_vector_root = A3 x 32

per-hop forwarding transport vectors (§2.7.3):
  hop 0: transport_type = 3 (Matrix), domain_id = D1 x 32, priority = 7,
         bandwidth_class = 2, censorship_score = 4
  hop 1: transport_type = 4 (Nostr),  domain_id = D2 x 32, priority = 5,
         bandwidth_class = 3, censorship_score = 3
  hop 2: transport_type = 3 (Matrix), domain_id = D3 x 32, priority = 6,
         bandwidth_class = 2, censorship_score = 2

the `transport_vector_root` of each hop is the value the source published for that hop
(the RFC-0856 §5.3 construction); it is a given input here, as `route_id` is, and it is the
value the source used to build the hop leaf.

per-hop diversity scores (§2.6 Route Commitment), each an 8-byte big-endian integer, in the
order transport, geo, trust, org, temporal:
  hop 0: 3, 2, 2, 3, 2
  hop 1: 3, 2, 2, 3, 2
  hop 2: 3, 2, 2, 3, 2

the payload plaintext used by Vectors 4 and 10 (24 bytes):
  00112233445566778899aabbccddeeff0102030405060708
```

**The `message_id` and the `freshness_witness` of every vector.** Both are **derived**, not
free inputs:

```text
message_id       = 9ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad
freshness_witness = 0            (8 bytes, big-endian: 0000000000000000)
```

`message_id` is the §10.1 derivation for **counter 0** on this route
(`BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter(u64 BE))`, Vector 11), and
`freshness_witness` is that same counter. A conforming source emitting its first message on
this route therefore puts exactly these two values on the wire, and every vector below is
the envelope that source would emit.

### Vector 1 — route id binds the ordered hop list

```text
hop_leaf[0]           = 92a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c81
hop_leaf[1]           = 9d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f00056
hop_leaf[2]           = 9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e48239
layered_route_root    = adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878
route_id              = 6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30

inclusion paths (each 3 slots of 32 bytes; path_length = ceil(log2(3)) = 2, so the third
slot is zero-filled; the slot order is bottom-up):

  hop 0: slot 0 = 9d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f00056
         slot 1 = 7f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
  hop 1: slot 0 = 92a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c81
         slot 1 = 7f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
  hop 2: slot 0 = 9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e48239
         slot 1 = 89a5a0d4f3a45aa9c0735ddd7e3dc3959512f9e551743f2e92cd9d6f916fb955
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
```

Recomputing the root from `hop_leaf[0]` and the two path slots MUST yield
`adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878`. The path length rule is `ceil(log2(hop_count))`, which is 2 for
`hop_count = 3`. The recomputation follows the pseudocode of §2.6 Route Commitment: the
sibling is on the right when the current index at that level is even, and on the left when
it is odd — the direction is encoded in the leaf index, not in a path byte.

**Negative half of Vector 1 — the middle hops are bound.** With the same mission, epoch, hop
count, entry, exit and timestamp, but with hop 1's gateway id changed from `03 x 32` to
`07 x 32`:

```text
hop_leaf[1]           = 3cbf1ba887ac8883ee26a863256804bcfdd0acfa3301ea789facd19ae4c2998b
layered_route_root    = 10a249ac79848b1706600f4bfaba467bfed25a2fd85ea1459863a3c95272b7ae
route_id              = 8bf4275fbb40ad8e69d9677e86951c9cf3fa05881e0fb3f0a82a79236aba3c43
```

The route id MUST differ from the one above. A route id that ignores the middle hops is the
defect this vector exists to pin down.

### Vector 2 — hop 0 key material (one KDF family, separated nonces)

```text
ephemeral_private     = 61502b56af37e246c3e0316caf4697ccb9544b6a10b98eb1f232f3e74ec9ca30
ephemeral_public      = 5f549f48845fe0fee3d8d108cb1a7f495177c8ede8453079a84a4c5f9cf83459
shared_secret         = f9027a5abe3e414bb18859865e6f3a72e18a7d6e2395c2fc557e4b84715d306d
session_key           = 724d5dda6ded131e72adb8818fbdfd21a50d4397ead07a9968d8d826a8b558fc
nonce_payload         = 71532555426a74aaf5b7496a
nonce_instructions    = bce83951c5cd9dca6b9701c6
mac_key               = 68436276e692dab945a05f83bdd21eb663e2ae0bdc73ba6e93514c3cd3b33f04
aad_payload           = 6f63727970743a6f6e696f6e3a76323a61616400006ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad00
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a61616400006ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad01
```

Assertions a conforming implementation MUST satisfy for these bytes:

- `nonce_payload ≠ nonce_instructions` (the two purposes are domain-separated).
- `mac_key ≠ session_key` (the MAC key is separated from the AEAD key).
- `session_key` differs from every other hop's session key, and `nonce_payload` differs from
  every other hop's payload nonce.

### Vector 2b — hop 2 (the exit) key material

The exit hop's material is published because Vector 4 is stated at the exit: the exit's
payload plaintext is the destination layer and nothing else.

```text
ephemeral_private     = 59543bff2152b22c98dfe465f566ae349d11cd780eebeb80ecf90e712680fefa
ephemeral_public      = d830598bff187834a0079dc2509f5c58919686e669a1b41726147b4a81eb961f
shared_secret         = 2c9f48a861123d925399f5989ff2757e47cd11c46829f9edeeda76b4d74c0f3a
session_key           = 890235cc49fb405555d98e7292df89fe9eb61a362d96f0e52ac839b00b65e9a2
nonce_payload         = 0e8e47a7a89be2382273103a
nonce_instructions    = d3a4db286111faea289fb34d
mac_key               = 8390c4541fd6ce1facfff241117e2e078ec986579a5cfb743f4fd832d309a0c7
aad_payload           = 6f63727970743a6f6e696f6e3a76323a61616400026ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad00
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a61616400026ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad01
```

`nonce_payload` and `nonce_instructions` at hop 2 differ from hop 0's, and `session_key` at
hop 2 differs from hop 0's: the hop index is in the derivation's info string, so two hops
never share a key or a nonce.

### Vector 3 — destination layer

```text
destination_static_public = 0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20
dest_ephemeral_private   = aafef574c692c241940cde1f166c1a9911ff0e985e600fdf71302fdc294dbfbb
dest_ephemeral_public    = 37ecbbc3d6c6e08644f974832752f084506bdd3c277e32fbdcb623e1d59a9957
dest_shared_secret       = fbffdf93a1b212429060285096ec210046caf0a6874ee65f90edf57552e78601
dest_key                 = 913e93ed6ce1a8fb37bf8d1f5d771109e75e03fe4ca6e9df556accfc6f9e9296
nonce_destination        = 89d034d197b50dbf194b9c5c
aad_destination          = 6f63727970743a6f6e696f6e3a76323a616164ffff6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad02
```

`dest_ephemeral_public` is the value the source places in the outer header (offset 100,
§2.7.1) and the value the destination reads to compute `dest_shared` — without it the
destination layer cannot be opened at all. `dest_key` MUST differ from every hop session key,
and `nonce_destination` MUST differ from every hop nonce.

### Vector 4 — the exit hop's layer: separated nonces, and the rejected legacy construction

**Inputs (hop 2 of the common route — the exit):**

```text
payload plaintext     = the destination layer of Vector 10
                       (172 bytes = 156-byte descriptor + 16-byte tag)
instructions plaintext = 05050505050505050505050505050505050505050505050505050505050505050003d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3000602020000000000000000000000000000000000000000000000000000
                       (96 bytes — the §2.7.3 next-hop instruction block of hop 2:
                       next_gateway = 05 x 32 (the destination), transport_type = 0003,
                       domain_id = D3 x 32, priority = 0006, bandwidth_class = 02,
                       censorship_score = 02, reserved = 26 zero bytes)
```

The exit hop is the one hop whose payload plaintext is exactly the destination layer: every
other hop's payload plaintext is `record[i+1] || blob[i+1]` (§2.7.5), which is a chain this
vector does not need in order to make its point.

**Corrected construction (v1.3.0) — one nonce per purpose:**

```text
corrected_ct_payload     = ed5a285cec31695e338c54ed2fe4cc377ce428a98a21052b459be7670cb7467062c2c5d22157e9a4b084c8d6359e2880f380eff062401b1e38a7895f77bdb1a0f9aae4430b090ef111ec0c989fc4b01a1703fea29a752004f4679c930e20c99e5dc7acd029964f10f0bbf47998a028dcc7f9484c634dc0757cbe69904cb767e7816b28b3eee11fbca99fd0b39824d59c7a5a0e365a23c803b8caf53a05cd0513e312f3eb778cb7ca01c83be2cf06ae09fa072370ef732f3f72048f35
                           (188 bytes = 172-byte ciphertext + 16-byte tag)
corrected_ct_instructions = d3301f71b05444d2d8aac6dbb72866f522a5a45f4bc30eda315256daa4a3b9f7c97547d5cd83b47d489338111ab863030ecf8135582ea337c9e45a36727d4885b23f2149ea006d1dccad7f9b36601ec6ba64ffe83a2e13ff2dc60cff168ac7c56b34633266567d9c0027ea72a0106000
                           (112 bytes = 96-byte ciphertext + 16-byte tag)
encrypted_next_hop       = d3301f71b05444d2d8aac6dbb72866f522a5a45f4bc30eda315256daa4a3b9f7c97547d5cd83b47d489338111ab863030ecf8135582ea337c9e45a36727d4885b23f2149ea006d1dccad7f9b36601ec6ba64ffe83a2e13ff2dc60cff168ac7c56b34633266567d9c0027ea72a010600000000000000000000000000000000000
                           (128 bytes — the on-wire field of §2.7.3: ciphertext,
                           tag and 16 zero padding bytes)

corrected_ct_payload[0..24] XOR corrected_ct_instructions[0..24]
                        = 3e6a372d5c652d8ceb26923698ccaac25e418cf6c1e20bf1
destination layer[0..24] XOR instructions plaintext[0..24]
                        = c6866e153cc7abe8c3fbd426677ff7901c315d7657c5ec74
```

The two values are **different**: the keystreams are not shared.

**The hop MAC** (BLAKE3-keyed, §3.1 step 2k; the PREIMAGE covers the header's `route_id`,
`message_id` and `freshness_witness`, the hop record's cleartext fields, this hop's payload
blob as received — ciphertext **and** tag — and the whole 128-byte `encrypted_next_hop`
field):

```text
hop_mac = 2c6d4a6c71a3028bf5a26d8fb5bbafbebc41aaf50d4e05a89c5d54ac0d08b381
```

**Legacy construction (v1.1.0) — one nonce for both plaintexts.** The legacy derivation is
pinned here so that the negative half is executable:

```text
legacy_nonce = HKDF-BLAKE3(salt="ocrypt:nonce:v1", ikm=session_key,
                            info="ocrypt:nonce:v1" || hop_index(u16 BE), length=12)
             = 1b94d69475b7f12151134b49
legacy_ct_payload     = b9842d08d71990485ae37925bf96198a00d99c6eec1d471ab2698c7655eee253de47bd41e2edb22ecec7cc5eb7f7fa1a9889d1461b7ba2aa3ef4a082bb25309bc4749c8fa51bbdae1dafd5ea8fb2bd915c8a6460c9ca1b7d93cabad9fa8fe839e8d3155e2733d086eaf490981463de238628ed5a78833b36a87d382a163c5afc29306d5b64a4ee88121b99afddd9adff377f4f17668958ed4b792153fd5bcd12701572294551d5cbcd3d4b333bec56856c0f159863fd9f30ca7826c4
                        (188 bytes; empty AAD)
legacy_ct_instructions = 7f02431debde3ba09918ad03d8e9ee1a1ce8c118bbd8ab6ec7f6a7917729f9aa9a251359968815ce34856f6930453eb5dde21b2b49c0d5460d016196732d9fc6f9de05123b38ffe9c3a06eaf4373637c722528a6eb0ae096c2cc38ddfdd81dac9aa36760db1cde8b1001e622c8b526bb
                        (112 bytes; empty AAD)

legacy_ct_payload[0..24] XOR legacy_ct_instructions[0..24]
                      = c6866e153cc7abe8c3fbd426677ff7901c315d7657c5ec74
destination layer[0..24] XOR instructions plaintext[0..24]
                      = c6866e153cc7abe8c3fbd426677ff7901c315d7657c5ec74
```

The two values are **equal**: the legacy construction leaks the XOR of the two plaintexts to
any party holding both ciphertexts — the relay holds both. This is the defect v1.2.0 removes.

**Rejection assertions.** A conforming implementation MUST reject both of these:

```text
AEAD-open(session_key, nonce_instructions, corrected_ct_payload,     aad_payload)      -> FAIL
AEAD-open(session_key, nonce_payload,      corrected_ct_instructions, aad_instructions) -> FAIL
```

### Vector 5 — route commitment

```text
relay_hash      = 5683e87429a20e126a33650578ff1ee2c993aab2e0162f763dafc0c3a61a721d
transport_hash  = d4a3c88042d99275f0c59ab300a151adfc20dbeeca4dd46c0874a41968031f28
diversity_hash  = f224e5205425975ffe252dc15c06b2316db3ce3a3bfc3405452f52166be4ace4
commitment      = fc48226a8799d9b3160ecd7a4e98b6e7008fbdec28c2583a6188344f532d3f60
```

**The diversity digest preimage, printed in full.** The per-hop diversity scores are
`transport=3, geo=2, trust=2, org=3, temporal=2`, each as an **8-byte** big-endian integer
(§2.6 Route Commitment), in hop order, for the three hops. The same scores read as **4-byte**
big-endian integers — the width the v1.2.0 text specified — give the different digest
`6a5e6f9a9488ae3dabdde8a610165ea5ee1db342a30b25d5d650929dddc22944`, which is the v1.2.0
defect this revision closes:

```text
diversity_preimage = 000000000000000300000000000000020000000000000002000000000000000300000000000000020000000000000003000000000000000200000000000000020000000000000003000000000000000200000000000000030000000000000002000000000000000200000000000000030000000000000002
                   (120 bytes = 3 hops x 5 scores x 8 bytes)
```

The commitment does not depend on the `message_id` and is **unchanged** by v1.3.2.

### Vector 6 — replay key

```text
replay_key = f259b4202d1078e254740320d3a33570f5ac7a4e346ebfeb87378a6db8f15358
```

computed over `route_id`, `message_id` and `hop_index = 0` as specified in
§10.2 What a relay keeps, and when it checks.

### Vector 7 — the outer header on the wire (172 bytes)

The outer header of the common route, serialized as §2.7.1 prescribes:

```text
outer_header = 6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73adadb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e8780103000337ecbbc3d6c6e08644f974832752f084506bdd3c277e32fbdcb623e1d59a9957d4a3c88042d99275f0c59ab300a151adfc20dbeeca4dd46c0874a41968031f280000000000000000
```

which decodes as:

```text
6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30   route_id
9ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad   message_id
adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878   layered_route_root
0103                                   protocol_version = 0x0103 (v1.3.2)
0003                                   hop_count = 3
37ecbbc3d6c6e08644f974832752f084506bdd3c277e32fbdcb623e1d59a9957   dest_ephemeral_public
d4a3c88042d99275f0c59ab300a151adfc20dbeeca4dd46c0874a41968031f28   transport_vector_root (= transport_hash)
0000000000000000                       freshness_witness = 0 (the per-route counter)
```

The header is **172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8. There is no
`route_commitment` field: the commitment does not travel on the wire (§2.6 Route
Commitment, §2.7.1).

The `message_id` and the `freshness_witness` in this header are **the pair a conforming
source emits for counter 0 of this route** (Vector 11): the message id is the §10.1
digest and the witness is the counter itself. A verifier MUST be able to recompute the
message id from the header's `route_id` and `freshness_witness` and MUST reject a header
whose `message_id` is not that digest.

### Vector 8 — the next-hop instruction block (96 bytes)

The plaintext that the source encrypts into `encrypted_next_hop` for hop 0 (§2.7.3). This is
the layout the shipped code builds in `build_next_hop_instructions` and parses in
`parse_next_hop_instructions` (`crates/octo-network/src/orr/onion.rs`):

```text
instructions_plaintext = 03030303030303030303030303030303030303030303030303030303030303030003d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1000702040000000000000000000000000000000000000000000000000000

  next_gateway          = 0303030303030303030303030303030303030303030303030303030303030303
  transport_type        = 0003
  domain_id             = d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1
  priority              = 0007
  bandwidth_class       = 02
  censorship_score      = 04
  reserved              = 0000000000000000000000000000000000000000000000000000 (26 zero bytes)
```

The block is 96 bytes: 32 + 2 + 32 + 2 + 1 + 1 + 26. It carries **no** transport vector root:
the relay takes the root from its own hop record (§2.7.2, §2.7.3).

### Vector 9 — the hop record for hop 0 (354 bytes)

The serialized hop record of §2.7.2 for hop 0 of the common route, using the
`encrypted_next_hop` and the `hop_mac` of hop 0 and the inclusion path of Vector 1. The
record is 354 bytes: 2 + 32 + 32 + 32 + 96 + 128 + 32:

```text
hop_record_0 = 00000202020202020202020202020202020202020202020202020202020202020202a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a15f549f48845fe0fee3d8d108cb1a7f495177c8ede8453079a84a4c5f9cf834599d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f000567f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc000000000000000000000000000000000000000000000000000000000000000018ac4093be15329f2de1c5b216382b4d8bf7d914d935e509bf8522a833d89fd30d4530af3b76aa3d60af2c53b4eb2574d19d9718e882e555957f47acd845dd1025772ccabab8d6d00d376d5a098a719368fe8c9829e479df6dd581c01c4164ff21a545ae8c6c741b710937948845695a00000000000000000000000000000000f7e4d1f488da8f1b36185c5df095414229f7e41c9c68fb85329c9117950095b1
```

The `hop_mac` in that record is

```text
hop_mac = f7e4d1f488da8f1b36185c5df095414229f7e41c9c68fb85329c9117950095b1
```

and it is computed over the preimage of §3.1 step 2k, whose last two fields are **hop 0's
payload blob as received** (928 bytes: the AEAD ciphertext of
`record[1] || blob[1]` followed by its 16-byte tag) and the 128-byte `encrypted_next_hop`
field. The blob is:

```text
blob_0 = 79434308dfde7da957d8f4cf09563207a4428e2d24fcb9b71930ff657657890aabec98fd8ad7d22573632502735e06afb68d3a9bcb4ee31c994b8d867f14a18a7766a022646d76cbc9ffdce7ca903f57380a4d877291bf30895cfa4ef010d7bccf0f096acd5d69c2eff1bb6257b98cb2ceaca5b9464ceed02b9fd7114338239008de1b2bcf94481b27f498db593cb08adc7358b25adc03e87710ea40c9b786f2c0de55420565509667f2dc6df09d99b3f6589d1dd1fdf139841fe347afe0a5fa76fd1319bc00afe2fe2b90b97279f399cdd7dc2c4f76f8864416ebbfc7cf6f306dd32460bbf4e1d7bf953c91b11cbf047114f10ce3a32fb7e12ef0720b95c70564cbc6fce222f14daddb5fa420cedebe07f36a02068d66f9113e7fa28a89028b0faa7b37c6da52f77d2aefc76951753bdf185e393c4b3bec998d8f116d4c069fe3c9bdafbd75f0afc5399653a450aa8bd7a45a2f8f8428882e93e5e69ff228933a9ca323660ea7dafcae10ea0440f33b74fa299d4a6e7028430d3e86892dc9aff5cbad5ac6af7a85a8b1b8fb5a3c505ae4067ab1390621177fe64fe617016d8306f8262811b5f60d997f5ea56ffd2b3902bae5c880298906e3b3ff8ee5c633edcb599a925176d78dd81562130ea83c09bbc1cc42c38b0578e49fe52a27cb68e78c1cc18283418a3ca1fdba60e6b50cf30e7d61f198b68f6138259f468215881ef7a2456d46dfb762b0127ab76b368046c4e217f94eff3f985c925853ad13781ea4ab9357e9dce8dfaf88a32045d36a390dc36eaebb4c6dc203db92733a0bf0dae1fca3f73baf1c6d8fcc8246b364b0041422bba8b17b4d1e0f44eaf107c38eb5ebd7ef5849135bd6b75bf083bd7fa050ad1e16d1f85a092bedde9c2b718fdcc2453abdba053f69754eddef748759d8a278051924fefa5b4d55dbfc91ca944059a13827f6d97a44268c7e93b3e223982f35d3832a5b54b60584bf9ebac42304dee42a77b378c40ec79fbb9703deff63059b5d38b0c570d398d0aa84c3fb21917aefa59390d53600771ccf0caf23095a2d803908ac0659773227644e6af110b18aaed03e14a9c1592faf8e7c3b0872fcb8960e98dbf5177146d29f9a14f76403da9cc5e37f4e063b315c0d96673886eff0bc9a71d56c31fb91892fb7214dba565f330550c0d38696972a281e38ab2268c46bfc0ed80048f88e509a2e40766aa587a32d691088ca4b3a5d7f0554ec902ae6037c4af78dd8de5110488eb224f0388a7947aec645fbfb115a448863c7d9bb9827b6ad6269b41d4036b751895b99515c
```

The blobs of the other hops, for completeness:

```text
blob_1 = 1977e2b047f9ac6229bc8199c9be46acaa14fd746548bb798cc87f749ca28ac0dd8661eac489ec31ad1327b422dc3642b5f52602a4b205a3665d882fd6b3455f663dc53a01d3bc04a731e1e3055e9e380acf29c47b0e1c73250d522e55c49e7e09d9408339c335796005fc45ea7420f21cb4176f60062fc9ad1d2810cbb150c2bb6ccadde5eb55f0c782adabfcaba176be91d5b543460258d4fe09df9ccb5c98b91430016759ed614d07ad49586422d2c0f16c47061b9c6277414f99b7f9bf473ba28bef50da8da563bc94de8a5ac5f4869e4e7b2ecab1ed63c6ff3a0d04d1722154295c36609a1169fa3465e549c4e18823bfdc5efe0f8d913591e452a8fe0ff958c9188391a0188edebcdd0a1e19f29cded423d187cce9a3d094739a2c8c8484d6c2525ae7a982c0a277fe38645ea680916bb56c0c63a550489e85fee68c1a1f1d2d3ba7c115d0eafe7d72e720bc9a5f8350ec1432c95e0c93d3d0e72bca884fb5a54b45bbb10063747a65ff20d8e18b5af71b606651b17e78e53c8fe508c4946d0db61931a54132c540735c0943e5524090809c1fbb8eefed14da259a1b49c66dd07e3b85335a85ea6c219f10a43e1ac8bbbfc8870fb4abcf323db4bb6696d3da94f5895945c42b5afacfd02714054a469476bb0c1bef5c509fc8e7ce961913177c647d9ee0b86fd38c06a1adb9b1e132fd86ca6f868305e2e62ad81adf40340fca12c4aeaa4c82278b1b1ec02287b335caa3a871bd051840e5e155784c687a0eb4a08f4aa389c1c9b0d4cee5
blob_2 = ed5a285cec31695e338c54ed2fe4cc377ce428a98a21052b459be7670cb7467062c2c5d22157e9a4b084c8d6359e2880f380eff062401b1e38a7895f77bdb1a0f9aae4430b090ef111ec0c989fc4b01a1703fea29a752004f4679c930e20c99e5dc7acd029964f10f0bbf47998a028dcc7f9484c634dc0757cbe69904cb767e7816b28b3eee11fbca99fd0b39824d59c7a5a0e365a23c803b8caf53a05cd0513e312f3eb778cb7ca01c83be2cf06ae09fa072370ef732f3f72048f35
```

and the other two hop records:

```text
hop_record_1 = 00010303030303030303030303030303030303030303030303030303030303030303a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2ab41dae0aed14d9274ef1404b55968c3a0fc310562f9634d93be82648a97da7692a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c817f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc0000000000000000000000000000000000000000000000000000000000000000fc876c79e8c8d27b437140878b20a6ef6acbad1167129209b523d6c1920d2690ec129fb87670f69dfa45d986fe00938d31994ae20c10866efe4d5a4054dad30bcf275515e851890a4db9f141ee29c56b1338f3b01e7b2511a0142d27e5754e9964dfa31213b2cacbd95f2fc33fc1a3a900000000000000000000000000000000060286eb1131a438f42355e8137d71e0dfb29eeb04d5a11dac0d2e753c07a7e5
hop_record_2 = 00020404040404040404040404040404040404040404040404040404040404040404a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3d830598bff187834a0079dc2509f5c58919686e669a1b41726147b4a81eb961f9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e4823989a5a0d4f3a45aa9c0735ddd7e3dc3959512f9e551743f2e92cd9d6f916fb9550000000000000000000000000000000000000000000000000000000000000000d3301f71b05444d2d8aac6dbb72866f522a5a45f4bc30eda315256daa4a3b9f7c97547d5cd83b47d489338111ab863030ecf8135582ea337c9e45a36727d4885b23f2149ea006d1dccad7f9b36601ec6ba64ffe83a2e13ff2dc60cff168ac7c56b34633266567d9c0027ea72a0106000000000000000000000000000000000002c6d4a6c71a3028bf5a26d8fb5bbafbebc41aaf50d4e05a89c5d54ac0d08b381
```

The whole envelope is `outer_header || hop_record_0 || blob_0`, which is
**1454 bytes** — and `320 + 370 × 3 + 24 = 1454`, as §2.7.5 requires.

### Vector 10 — the destination descriptor and the destination layer

The destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4 — the route
id, the message id, the destination's ephemeral public key and the layered route root travel
inside it, and **no** hop descriptor and **no** inclusion path do:

```text
destination_descriptor = 6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be309ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad37ecbbc3d6c6e08644f974832752f084506bdd3c277e32fbdcb623e1d59a9957adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e8780000001800112233445566778899aabbccddeeff0102030405060708
                   (156 bytes = 132 + 24)
destination_layer_ciphertext = c3836b1039c2aeedc6fed123627af2951934587352c0e971709a2ee227c21efc44617dcba7b67433299170e45461177c96b819be8168a43fe02612c71bdb7c8eee79999b9c214247de0fbb45ccc1deed2eaf4cc622c0fbeb510682040757f59545f923fc12a3eb1912da392346bc2d501fc0cec3ff59b1f69967e2717cb8e72f6d508d04359d8a47b012ecc1e9097a91c5a0beaf96d813cc7abf86edd51888f7f33e461887625c503a9317fe
                   (172 bytes = 156 + 16)
```

The destination opens it with `dest_key` and `nonce_destination` (Vector 3) and the AAD
`aad_destination`, and then checks the descriptor's `route_id`, `message_id`,
`dest_ephemeral_public` and `layered_route_root` against the outer header's copies.

### Vector 11 — message identifier generation

`message_id = BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter(u64 BE))`
(§10.1 Message identifier uniqueness), for the common route:

```text
counter = 0  message_id = 9ca45e7ef99ee750e35f82945d41422412323264c44cffaebb5b1884a7db73ad
counter = 1  message_id = a7dc08d5cd7128a4911f51034b688eb6b27a3b201d6be8c1e9851b7f92631318
counter = 2  message_id = 4ef1277f5a79db99025bc9f50aff217cf71221618e3318eac10caf4ce49f8332
```

The `freshness_witness` of the envelope that carries the `message_id` of counter `c` is `c`
itself (§2.7.1, §10.1) — the eight bytes `0000000000000000`, `0000000000000001` and
`0000000000000002` for the three messages above.

**Counter 0 is the message every other vector uses.** The `message_id` in Vectors 2 to 10 is
the counter-0 digest, and the `freshness_witness` in Vector 7 is `0`. The pair is therefore
reachable: a conforming source's first message on this route carries exactly these two
values.

### Vector 12 — the Merkle shape for hop counts 5 and 6

The tree shape of §2.6 Route Commitment is pinned for the hop counts where the v1.2.0
"power of two" wording was false. The leaves are `hop_leaf[i]` for a route whose gateways are
`02 x 32`, `03 x 32`, ... and whose transport vector roots are `A0 x 32`, `A1 x 32`, ...:

```text
hop_count = 5
  layered_route_root = 3eb54823fae6012ef18135905374f7e9651c103c00f0f19d817339fd8fa27d2f
  path of leaf 0     = 7cc06634cb045c9d58345ac507c1cc6e52f3708afa171310c21f3267a4552bb9
                       ed977c1a653a131d3aec298783847ddd735a5cbf8a72f15c6bccfd824d89fb73
                       98f9c82748f84e800d61445abd9b6cf9f4b9fdb489b0cbc7e37ba5962eadf792
  path_length = ceil(log2(5)) = 3

hop_count = 6
  layered_route_root = ffa68ed04417be12c7074b5e1131bdee1a89e9b5983bb4cb48cedd3b2b424423
  path of leaf 0     = 7cc06634cb045c9d58345ac507c1cc6e52f3708afa171310c21f3267a4552bb9
                       ed977c1a653a131d3aec298783847ddd735a5cbf8a72f15c6bccfd824d89fb73
                       68aa61ffccb2c758c029ade26806a031f7c0f200172601e830b8e4b34e2e85d6
  path_length = ceil(log2(6)) = 3
```

The two roots differ, and so does the third path slot: a tree built with a different padding
rule produces a different root, a different `route_id` and different keys, with no internal
consistency check able to detect it.

## Alternatives Considered

| Approach                 | Pros                               | Cons                             | Decision                          |
| ------------------------ | ---------------------------------- | -------------------------------- | --------------------------------- |
| Tor-compatible protocol  | Existing tooling                   | TCP-only, no multi-transport     | Rejected                          |
| Signal-style ratchets    | Strong forward secrecy             | Centralized relay infrastructure | Rejected                          |
| Nostr NIP-59 (gift wrap) | Simple, federated                  | No multi-hop, limited privacy    | Insufficient                      |
| Mixnet (Loopix)          | Strong traffic analysis resistance | High latency, single-transport   | Partially adopted (cover traffic) |
| Garlic routing (I2P)     | Bundled messages                   | Complex, high overhead           | Rejected                          |
| Custom single-hop proxy  | Simple                             | No anonymity                     | Rejected                          |

**Decision:** ORR combines Tor-style layered encryption with multi-transport overlay networking and deterministic route selection, providing privacy properties no existing system offers.

## Implementation Phases

### Phase 1: Core Onion Construction (Months 1-3)

| Task | Description                                           | RFC Dependency |
| ---- | ----------------------------------------------------- | -------------- |
| 1.1  | Implement `OnionRoute` struct with DCS serialization  | RFC-0850       |
| 1.2  | Implement `OnionHop` struct with encrypted fields     | RFC-0853       |
| 1.3  | Implement layered encryption (ChaCha20-Poly1305)      | RFC-0853       |
| 1.4  | Implement session key derivation (HKDF-BLAKE3)        | RFC-0853       |
| 1.5  | Implement nonce construction (deterministic)          | —              |
| 1.6  | Implement onion construction (source side)            | —              |
| 1.7  | Implement onion peeling (relay side)                  | —              |
| 1.8  | Write unit tests for encryption/decryption round-trip | —              |
| 1.9  | Write integration tests for 3-hop onion               | —              |

**Deliverables:** Core onion construction, encryption/decryption, unit tests.

### Phase 2: Route Construction and Transport (Months 3-6)

| Task | Description                                         | RFC Dependency |
| ---- | --------------------------------------------------- | -------------- |
| 2.1  | Implement DRS-based onion route construction        | RFC-0856       |
| 2.2  | Implement diversity maximization in route selection | RFC-0856       |
| 2.3  | Implement `RouteCommitment` generation/verification | —              |
| 2.4  | Implement multi-transport onion forwarding          | RFC-0850       |
| 2.5  | Implement transport fallback logic                  | —              |
| 2.6  | Implement mission-scoped `OnionDomain`              | —              |
| 2.7  | Write route construction tests                      | —              |
| 2.8  | Write multi-transport forwarding tests              | —              |

**Deliverables:** Route construction, multi-transport forwarding, mission domains.

### Phase 3: Cover Traffic and Privacy (Months 6-9)

| Task | Description                                 | RFC Dependency |
| ---- | ------------------------------------------- | -------------- |
| 3.1  | Implement cover envelope generation         | —              |
| 3.2  | Implement constant-rate cover traffic       | —              |
| 3.3  | Implement proportional cover traffic        | —              |
| 3.4  | Implement cover traffic timing jitter       | —              |
| 3.5  | Implement `RelayForwardProof` generation    | RFC-0860       |
| 3.6  | Implement recursive relay proof aggregation | RFC-0860       |
| 3.7  | Write traffic analysis resistance tests     | —              |
| 3.8  | Write indistinguishability tests            | —              |

**Deliverables:** Cover traffic, relay proofs, traffic analysis tests.

### Phase 4: Integration and Hardening (Months 9-12)

| Task | Description                                  | RFC Dependency |
| ---- | -------------------------------------------- | -------------- |
| 4.1  | Integrate with DOT envelope transport        | RFC-0850       |
| 4.2  | Integrate with DGP gossip propagation        | RFC-0852       |
| 4.3  | Integrate with DOM onion-wrapped intents     | RFC-0857       |
| 4.4  | Implement forward secrecy key destruction    | —              |
| 4.5  | Implement Sybil resistance via trust scoring | RFC-0860       |
| 4.6  | Write adversarial test suite                 | —              |
| 4.7  | Write performance benchmarks                 | —              |
| 4.8  | Write privacy audit test suite               | —              |

**Deliverables:** Full integration, adversarial tests, performance benchmarks.

## Key Files to Modify

**Rewritten in v1.3.0 against the real tree.** The v1.2.0 list named fourteen files, eleven of
which do not exist, and omitted every file that actually has to change. The list below is the
files that exist and that this revision requires to change. There is **no**
`crates/octo-transport/src/orr_bridge.rs` and no production consumer of the ORR module: the
only callers are the two integration test files named below.

| File                                              | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-network/src/orr/onion.rs`            | Construction and peeling: the wire format of §2.7 (outer header, hop record, nested layers), the destination descriptor, the destination layer's ephemeral public key on the wire, the byte-exact hop MAC preimage, the all-zero shared-secret check, the constant-time MAC comparison, the zero-padding check and the zero-reserved-region check. The 96-byte instruction block and the 128-byte `encrypted_next_hop` field are already the code's widths. **The nesting of §2.7.5 is new in v1.3.2**: the shipped code encrypts the bare payload and never nests the next hop's record, so the record of every hop but the entry is currently never transmitted |
| `crates/octo-network/src/orr/session.rs`          | The KDF: one `ocrypt:onion:v2:*` family, the separated MAC key, and a keyed MAC — the current unkeyed `BLAKE3("orr:hop_mac:v1" ‖ session_key ‖ …)` is not conformant                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `crates/octo-network/src/orr/types.rs`            | `OnionRoute`, `OnionHop` (delete `encrypted_payload_fragment`; `encrypted_next_hop` is 128 bytes), the outer-header and destination-descriptor types of §2.7, `RouteCommitment` (the `layered_route_root` and the transport binding), `TransportVector`                                                                                                                                                                                                                                                                                                                                                                                                           |
| `crates/octo-network/src/orr/route.rs`            | Carrier selection: the carrier-ceiling filter and the `MAX_PLAINTEXT` computation of §2.7.7; route rotation must re-key and re-publish the route commitment                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/src/orr/cover_traffic.rs`    | Cover traffic must be an onion of the same shape, not a bare payload; the replay helper must use the §10.2 replay key                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `crates/octo-network/src/orr/error.rs`            | Add the two v1.3.0 variants `UnsupportedProtocolVersion` and `MessageIdCollision` (§2.4 Error Types) and wire them to the drop paths                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `crates/octo-network/src/orr/mod.rs`              | Module root: export the wire-format types and the version constant `0x0103`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/src/ocrypt/onion.rs`         | **Remove.** A dead, incompatible parallel onion implementation with zero call sites, using the forbidden `"ocrypt:onion:v1"` / `"ocrypt:onion:nonce:v1"` domains and a 32-byte nonce derivation. It is the source of the "two different protocols" finding                                                                                                                                                                                                                                                                                                                                                                                                        |
| `crates/octo-network/src/ocrypt/mod.rs`           | `hkdf_blake3`: replace the `assert!` panic path with a fallible return, and document the construction as BLAKE3 keyed extract-and-expand rather than RFC 5869 HKDF (§4.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `crates/octo-network/src/drs/mission_routing.rs`  | The duplicated `orr:hop_session:v1` session-key derivation must be replaced by the RFC's own family                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `crates/octo-network/Cargo.toml`                  | Dependency rationale comments for the Layer A primitives, and the `zeroize` dependency that §3.3 Forward Secrecy requires                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `crates/octo-network/tests/orr_onion.rs`          | Transcribe §Test Vectors as an executable suite, and add the wire-format and instruction-block vectors (Vectors 7 to 10) and the exit-hop vectors (Vectors 2b and 4)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `crates/octo-network/tests/e2e_live_scenarios.rs` | The ORR end-to-end scenario must construct and peel the v1.3.0 envelope, including the destination layer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

## Future Work

- F1: Variable-length onion routes (adaptive hop count based on threat level)
- F2: Vuvuzela-style decoy messaging for stronger traffic analysis resistance
- F3: Riffle-style verifiable shuffle for mixnet integration
- F4: Integration with LoRa/Bluetooth for physical-layer privacy
- F5: GPU-accelerated onion construction for high-throughput gateways
- F6: Zero-knowledge relay proofs (prove forwarding without revealing hop index)
- F7: Onion-wrapped ZK proof submission (RFC-0854 integration)
- F8: Adaptive cover traffic based on observed network conditions

## Rationale

### Why layered encryption instead of single-hop proxy?

Single-hop proxies provide no anonymity — the proxy sees both source and destination. Layered encryption ensures:

1. No single relay has full routing information
2. Compromise of one relay does not expose the full path
3. Forward secrecy limits damage from key compromise

### Why deterministic route construction?

Non-deterministic route selection would cause:

1. Different nodes construct different routes for the same request
2. Route verification becomes impossible
3. Proof-of-Relay cannot verify correct path traversal

DRS (RFC-0856) ensures all nodes derive identical routes from identical inputs.

### Why cover traffic?

Without cover traffic:

1. Active periods reveal communication patterns
2. Silence periods reveal non-communication
3. Traffic volume correlates with mission activity
4. Timing analysis can de-anonymize routes

Cover traffic makes real and dummy traffic indistinguishable, frustrating traffic analysis.

### Why mission-scoped domains?

Global anonymity sets are vulnerable to intersection attacks. Mission-scoped domains provide:

1. Smaller, focused anonymity sets
2. Domain-specific privacy policies
3. Isolation between mission traffic
4. Configurable cover traffic ratios per mission

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft — core onion protocol, layered encryption, cover traffic, mission domains                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 1.1.0   | 2026-05-27 | Round 1 adversarial review — **35 findings** across rounds 1–4 (the v1.2.0 text said "29 fixes", a different number; see §Adversarial Review. OCrypt alignment, OrrError, CoverPolicy, RouteCommitment, hop_index, nonce fix                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.2.0   | 2026-11-20 | Round 2 adversarial review (three lenses, **67 raw findings / 57 distinct** after de-duplication) — cryptographic remediation of the layered onion. §3.1: one AEAD per message purpose, domain-separated payload/instructions/destination nonces from distinct HKDF info strings, AAD binding, separated hop MAC key, constant-time MAC comparison. §3.3: ephemeral private keys fresh per message, not derivable from public data, zeroized; the forward-secrecy property restated with its explicit limit. §2.1/§2.6: route id preimage now binds the ordered hop list through the layered route root; route commitment and Merkle inclusion proof are verified by the source, by each relay at its own hop, and by the destination. §3.2: the destination layer (innermost, destination-keyed) is specified, with the resulting per-hop knowledge property. §4.1/§4.2: one KDF family (`ocrypt:onion:v2:*`) with exact salts, info layouts and output lengths for the session key, the payload nonce, the instructions nonce, the destination key and nonce, and the hop MAC key. §3.4: protocol bounds (max 8 hops, max 64 KiB payload, work and amplification bound). §10: replay protection bound to the route and message identifiers, with the state a relay keeps and its bound. §Test Vectors: byte-exact vectors, including a negative vector proving the v1.1.0 double-nonce construction leaks. §Compatibility: wire incompatibility and migration story. §Adversarial Review: the round-2 record, stating that the findings are closed in the spec only. §OnionHop: added the Merkle inclusion path field.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.3.2   | 2026-11-21 | **Round 4 verification and the round-5 full re-derivation.** **§3.1 step 2j/2k/2l — the layering model now agrees with §2.7.5.** The v1.3.1 text defined every layer's plaintext as `destination_payload`, set the next layer to the previous ciphertext, and named a field `encrypted_payload[i]` that the hop record of §2.7.2 does not contain — under which the hop records of hops 1 to `hop_count - 1` were never transmitted. v1.3.2 states the nesting of §2.7.5: a hop's payload plaintext is the destination layer at the exit and the next hop's record concatenated with the next hop's payload blob everywhere else, the source builds inside out, and the hop MAC covers the payload blob **as received, tag included** (§3.2 steps 10 and 15 aligned). **§10.2 — the freshness high-water mark is absent, not zero**, for a route the relay has not accepted an envelope for; otherwise the rule `witness <= mark` would have dropped the first message on every route, because that message carries witness 0 (§3.2 step 6a aligned). **§2.1, §3.1 step 2a and §3.3 — one formulation of the public-value rule**: a public value MAY be bound into a derivation as context, but the derivation's input keying material MUST be secret, and public values are never sufficient. **§4.1 — the salt truncation is stated**: the salt is truncated to 32 bytes and the info string is not, which matters for the two labels longer than 32 bytes (`ocrypt:onion:v2:nonce:instructions`, 34 bytes, and `ocrypt:onion:v2:nonce:destination`, 33 bytes); their salt column is marked accordingly. **§Test Vectors — rebuilt from the text with an independent implementation.** The vectors now use the **derived** counter-0 message id (`9ca45e7e…`) and witness 0, so the published `(message_id, freshness_witness)` pair is the one a conforming source emits (v1.3.1's `BB x 32` was unreachable); Vector 4 is restated at the **exit** hop, where the payload plaintext is exactly the destination layer, and its instruction block is the 96-byte block of §2.7.3 (v1.3.1's was 98 bytes and labelled 128); the published `hop_mac` values are recomputed **with** the freshness witness in the preimage (v1.3.1's reproduced only without it); Vector 2b publishes the exit hop's key material; Vector 1 publishes all three inclusion paths; Vector 9 publishes all three hop records and all three payload blobs, and the envelope length is shown to be `320 + 370 x 3 + 24 = 1454`. **§Adversarial Review** — the round-4 record (five findings, all closed) and the round-5 record (four structural defects the bounded pass could not reach), and the observation that the round-4 and round-5 defects share one root cause: a document that states a property in prose and publishes a value that does not satisfy it is not self-verifying. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.3.1   | 2026-11-20 | **The six mandatory BLUEPRINT template sections are added**: §Roles and Authorities with the Role/Authority Coverage Table (the knowledge each role may and may not hold), §Implicit Assumptions Audit (ten entries with their blast radius and closure), §Lifecycle Requirements (the route, message and replay-state transitions), §Determinism Requirements (what is deterministic, what is not, and the RFC-0008 class reconciliation), §Error Handling (every failure on the peel path, who acts, and what the peer learns) and §Adversary Analysis (the 5-Question test, separating what the SPECIFICATION provides from what the CODE provides). This closes ONION-R3-CONS-13 and ONION-R3-GAP-27, the last two specification-level findings of round 3.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.3.0   | 2026-11-20 | Round 3 adversarial review, **spec-completeness half** (three lenses: consistency 19 findings, gap and acceptance 34 findings, crypto 11 findings — **64 findings**, 7 CRITICAL / 20 HIGH / 28 MEDIUM / 9 LOW). **§2.7 Wire Format (new)** — the single normative definition of the on-wire envelope: the 172-byte outer header (route id, message id, layered route root, the protocol version at offset 96, hop count, the destination layer's ephemeral public key at offset 100, the route-level transport vector root, and the freshness witness at offset 164), the 354-byte hop record (with `encrypted_payload_fragment` deleted and `encrypted_next_hop` fixed at 128 bytes), the 96-byte next-hop instruction block with its byte-by-byte layout — the layout the shipped code builds and parses — with the reserved-region rule and the rule for the 16 bytes after the AEAD tag, the `DestinationLayer` descriptor the destination actually receives, the nested-layer assembly, the envelope size arithmetic (`320 + 370 × hop_count + payload`), the carrier-ceiling bound `MAX_PLAINTEXT` with the source's drop-never-truncate-never-fragment rule and the relay's oversize drop, and the onion's own `protocol_version` field with its version gate (§2.1, §2.2, §2.3, §2.6, §3.1, §3.2, §3.4, §10 now refer to it instead of describing it again). **§2.6 Route Commitment** — the tree rule corrected to odd-level duplication with a sibling and direction rule and the depth formula given for every permitted hop count, the diversity score width pinned to 8 bytes big-endian, and the commitment's worth stated plainly: a consistency check, not a defence against route poisoning. **§10.1 Message identifier uniqueness (new)** — an enforceable mechanism (a durable per-route monotonic counter, or a persistent used-set), with refusal rather than re-derivation on a suspected collision, the counter put on the wire as the header's `freshness_witness`, and its relation to the relay's replay window and to the destination's own duplicate rejection. **§10.2** — the replay check and the replay-key insert are steps 6 and 11 of the §3.2 procedure, the hop index is the relay's own record's index, and a **per-route freshness high-water mark** lets the relay reject a replay without depending on an evictable per-message cache (with the cost of that choice — no tolerance of reordering — stated). **§3.1/§3.2/§3.3** — the hop MAC's preimage is byte-exact and covers the hop record's cleartext fields, the payload ciphertext and the whole encrypted-next-hop field (so the inclusion path is authenticated); the MAC comparison is a constant-time MUST and the shipped unkeyed form is declared non-conformant; the all-zero shared-secret check is required; the destination's lack of forward secrecy against its own static key is stated. **§3.1 step 1** — the destination layer is openable: `dest_ephemeral_public` is on the wire, the destination layer's plaintext is the `DestinationLayer` descriptor — which carries no hop descriptor and no inclusion path — and the exit relay forwards the header with it. **§4.1** — the HKDF claim corrected: the construction is BLAKE3 keyed extract-and-expand, not RFC 5869 HKDF, with what that does and does not provide stated, the RFC-0853 divergence named as an obligation, and the shipped panic path recorded as unreachable from the onion path. **§Compatibility** — the version gate now keys off a field that exists, and the v1.2.0 → v1.3.0 wire changes and migration are listed. **§Test Vectors** — every vector recomputed with an independent implementation written against the text alone; Vector 4's legacy half and Vector 5's diversity digest corrected (the diversity digest needed the **text** fixed, not the bytes: a 4-byte reading of the same scores gives `6a5e6f9a…`); Vectors 7–10 added for the outer header, the instruction block, the hop record and the destination descriptor; Vector 11 for the message id derivation; Vector 12 for the Merkle shape at hop counts 5 and 6. **§Key Files to Modify** — rewritten against the real tree. **§Adversarial Review** — the round-3 record with the three lenses and their finding counts, an honest statement of which earlier findings are closed in code and which are not, the 29-versus-35 and 67-versus-57 counts reconciled, a per-finding closure table, and the explicit record that round 3 found **two** of round 2's "closed in the specification only" constructions still unusable — the `message_id` mechanism and the destination layer. **§Security Considerations** — the `message_id` and hop-index leaks, the destination-layer's ephemeral key in the cleartext header, and header tampering as denial of service rather than forgery. Status remains **Draft**. |

## Related RFCs

- RFC-0850 (Networking): DOT — deterministic envelope format, transport abstraction
- RFC-0851 (Networking): GDP — gateway discovery for relay selection
- RFC-0852 (Networking): DGP — gossip propagation of onion envelopes
- RFC-0853 (Networking): OCrypt — cryptographic primitives (X25519, HKDF-BLAKE3, ChaCha20-Poly1305)
- RFC-0854 (Networking): DPS — ZK proof integration for relay verification
- RFC-0856 (Networking): DRS — deterministic route selection for onion construction
- RFC-0857 (Networking): DOM — onion-wrapped intent submission
- RFC-0860 (Networking): PoRelay — cryptographic relay proof generation

## Related Use Cases

- [Privacy-Preserving Query Routing](docs/use-cases/privacy-preserving-query-routing.md)
- [Decentralized Mission Execution](docs/use-cases/decentralized-mission-execution.md)
- [Agent Marketplace](docs/use-cases/agent-marketplace.md)
- [Verifiable AI Agents DeFi](docs/use-cases/verifiable-ai-agents-defi.md)
