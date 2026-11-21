---
title: "RFC-0858: Onion Relay Routing (ORR)"
status: Draft
version: 1.4.2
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

The Onion Relay Routing (ORR) protocol defines the privacy-preserving multi-hop relay architecture for CipherOcto overlays. ORR ensures that no single relay possesses sufficient information to reconstruct the full route of an envelope, providing sender-receiver unlinkability — subject to the deterministic route selection of §8,
which is itself an unlinkability cost (§2.3) — cover traffic against volume analysis, and
mission-scoped anonymity. **Traffic analysis is not resisted in general**: the envelope's
length and the route's length are public on the wire, and the source's volume per route is
public.

ORR provides:

- Multi-hop layered encryption for sender-receiver unlinkability
- Per-relay knowledge isolation (each relay knows only previous/next hop)
- X25519 key agreement with HKDF-BLAKE3 session derivation
- Per-message key freshness: an ephemeral key per message, derived deterministically from the source's secret and the
  message id — fresh in effect, but not random, bound to a fresh `message_id`,
  so no `(key, nonce)` pair is reused across messages (§3.3 Key Freshness, §10.1). **Not**
  forward secrecy: the hop agreement is ephemeral-**static**, and §3.3 states exactly what
  that does and does not provide
- Multi-transport onion paths across heterogeneous carriers
- Cover traffic generation for traffic analysis resistance
- Mission-scoped onion domains for isolated anonymity sets
- Integration with DRS (RFC-0856) for deterministic route construction
- Proof-of-Relay (RFC-0860) integration for relay verification

The key innovation: **relays forward encrypted envelopes without learning the payload's contents; no relay learns
the source's onion-level identity, and only the **exit** learns the destination's gateway id
— which it must, to forward.** Each relay peels one encryption layer, learns only the next hop, and forwards the remainder.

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

| Goal                                 | Target                                                                                                                                                                                                           | Metric                                                                                                                                                                      |
| ------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1: Sender unlinkability             | No relay knows both source and destination                                                                                                                                                                       | Each hop sees only its own neighbours; the **entry** relay does learn the source's transport peer address, which is a transport fact and not an onion-level identity (§2.3) |
| G2: Key freshness per message        | No `(key, nonce)` pair is reused across messages                                                                                                                                                                 | A per-message X25519 ephemeral, derived deterministically from the source's secret and a fresh `message_id` (§3.3, §10.1) — fresh in effect, not random                     |
| G3: Multi-transport paths            | Onion spans 3+ carrier types                                                                                                                                                                                     | Telegram → Matrix → QUIC → Bluetooth                                                                                                                                        |
| G4: Cover traffic                    | Same envelope format, and the same **structure** — a cover envelope is an ordinary envelope on a cover route; the **timing** and **volume** equalities are the relay's and are not guaranteed by this RFC (§6.2) | Same envelope format; cover rate per §6.2                                                                                                                                   |
| G5: Deterministic route construction | Identical routes from identical inputs                                                                                                                                                                           | DRS-based, integer-only scoring                                                                                                                                             |
| G6: Hop latency                      | <200ms per relay hop                                                                                                                                                                                             | Measured decryption + forwarding time                                                                                                                                       |
| G7: Route diversity                  | Maximum transport/trust/geo diversity                                                                                                                                                                            | Diversity score in route selection                                                                                                                                          |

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

| Adversary Capability           | Assumption                                                                                                                                                                                                         |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Control of transport carriers  | Yes — platforms may log, censor, or modify                                                                                                                                                                         |
| Control of some overlay relays | Yes — Sybil gateways are assumed                                                                                                                                                                                   |
| Passive global observation     | Plausible — timing correlation possible                                                                                                                                                                            |
| Active manipulation of routes  | Yes — route poisoning assumed                                                                                                                                                                                      |
| Compromise of relay keys       | **High, and not mitigated** — the hop agreement is ephemeral-**static**, so the relay's static private key recovers that relay's past and future hop layers (§3.3 Key Freshness). The remedy is F9 in §Future Work |
| Traffic analysis               | Yes — cover traffic mitigates                                                                                                                                                                                      |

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
    /// The source's per-route-instance nonce, bound into the route id preimage
    /// (section 2.1). Public; travels in the outer header at offset 132.
    route_nonce: [u8; 32],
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
    layered_route_root            ||   -- 32 bytes, see §2.6 Route Commitment
    route_nonce                          -- 32 bytes, see below
)
```

**The `route_nonce` (added in v1.4.0).** The last field of the preimage is a **32-byte nonce
the source draws itself**, per **route instance**:

```text
route_nonce = 32 bytes drawn from the source's CSPRNG, at least 256 bits of entropy
```

The source MUST NOT reuse a `route_nonce` it has used before. The prohibition is
**absolute**: pruning the _record_ of used nonces does not relax it, and a redrawn nonce is
a protocol violation, not a negligible-probability event. The source MUST keep a durable
record of the nonces it has used, and MAY prune that record at an epoch boundary — but a
source that prunes it MUST NOT then reuse a pruned nonce, and MUST treat a collision it
cannot rule out as a violation to be refused, not as an acceptable risk. The source MUST
draw a **fresh** `route_nonce` for every route instance it constructs — including a route
instance whose hop list is identical to one it has used before.

**Why the route id is not a function of the route alone.** The uniqueness claim below is a
cryptographic one, not an absolute one: two sources on the same relay list have different
route ids unless their `route_nonce`s collide, which is a 256-bit event. Before v1.4.0 the
route id was
`BLAKE3(mission_id ‖ epoch ‖ hop_count ‖ entry ‖ exit ‖ timestamp ‖ layered_route_root)` —
a pure function of **public, repeating** inputs. §8 Route Construction via DRS forbids
randomness in route _selection_, so the same relay set at the same logical construction
timestamp and epoch always yielded the same route id. Two consequences followed, and both
were CRITICAL:

- A source that rotated **back** to a relay set it had used before re-derived the same route
  id, and §10.1's rule that "the counter restarts at 0 for the new `route_id`" then re-created
  the **same** `message_id`, hence the same ephemeral private key, the same session key and
  the same `(key, nonce)` pair — the nonce reuse that Test Vector 4 exists to refute.
- Two **different** sources that selected the same route shared one `message_id` namespace
  and one relay-side replay state, and silently annihilated each other's traffic.

The `route_nonce` removes both: a route id is now unique per (source, route instance), the
counter restart of §10.1 is safe, and two sources on the same relay list never collide. The
nonce is **public** — it travels in the outer header (§2.7.1) — and it exists for exactly
one reason: to make the route id **unique per (source, route instance)**. It does **not**
make the route id auditable, and this revision does not claim that it does: three of the
route id's preimage fields — the `mission_id`, the `route_epoch` and the
`construction_timestamp` — are neither on the wire nor published, so an outsider cannot
recompute the route id from the header at all. The `route_nonce`'s only reader is the
**source**, which needs it to derive the route id it already knows.

**The epoch is inside the route id and is not on the wire.** `route_epoch` is a field of the
route id preimage, and the route id is a one-way digest, so **no relay can recover the
epoch** and no relay can perform an epoch-expiry check on the envelope. The v1.3.x
§Error Handling table listed a relay-side `RouteExpired` error; v1.4.0 corrects it to a
source-side and mission-side check. A relay that wants an expiry must learn the epoch from
the mission context it already holds (RFC-0851 gateway discovery) or from a transport-layer
signal — not from the onion.

**The route id is no longer a deterministic function of the route.** §8 Route Construction via
DRS still makes the **hop list** deterministic from the DRS inputs; the route id identifies
one **source's instance** of that hop list. Nothing in this RFC requires two nodes to agree
on a route id.

Rules:

- The route id MUST be computed **only** from the preimage above.
- The preimage MUST include the `route_nonce`, which the source MUST draw fresh per route
  instance and MUST NOT reuse (§2.1, "The `route_nonce`"). A route id therefore identifies one
  source's instance of a route, and a route id MUST NOT be reused by its source.
- The preimage MUST include the layered route root, which commits to the **ordered** hop list
  (§2.6 Route Commitment). A hop list that differs in **any** position MUST produce a different
  `route_id`, and therefore different hop session keys and nonces at every hop index.
- The route id is **public** (§10 Replay Protection places it in the cleartext outer header). It
  MUST NOT be **sufficient** to derive any key: a public value such as the route id MAY be
  bound into a derivation as **context** — the `info` string — but the derivation's input
  keying material MUST be secret (§3 Layered Encryption Protocol, §3.3 Key Freshness).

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

| Relay Type   | Knows                                                                                                                                                                                                                                 | Does NOT Know                                                              |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Entry Relay  | Its own hop record; the next hop's gateway id; the **route length** (the cleartext `hop_count`, §2.7.1); the transport address it received the envelope from (a transport-level peer address, **not** an onion-level source identity) | Destination, payload, source identity, the intermediate hops               |
| Middle Relay | Its own hop record; the previous hop; the next hop; the **route length** (the cleartext `hop_count`, §2.7.1)                                                                                                                          | Source, destination, payload, the identity of the hops beyond the next hop |
| Exit Relay   | Its own hop record; the previous hop; the destination gateway id; the destination layer's ephemeral public key; the **route length** (the cleartext `hop_count`, §2.7.1)                                                              | The payload, the destination's identity keys, the source, the earlier hops |
| Destination  | The payload; the layered route root; the descriptor's copies of the header's fields                                                                                                                                                   | The source (if anonymous), the route, the relay identities                 |

**Invariant:** No relay possesses both source and destination information simultaneously.
**Deterministic route selection is itself an unlinkability cost (stated in v1.4.2).** §8
Route Construction via DRS makes the **hop list** a deterministic function of the route's
inputs, and §2.6 says the route commitment is a function "which any node can recompute and
audit". If the DRS inputs are derivable by any node — as that sentence implies — then the
relay set for a (source, destination, epoch) triple is computable by **anyone who knows the
two identities**, and the source's choice of route is not private even though the route's
**contents** are. This RFC does not specify the DRS input set and does not say which of
those inputs are secret; §8 forbids randomness in route _selection_, and the `route_nonce`
of §2.1 does not touch the hop list. The cost is recorded here, in the threat model and in
the assumptions audit (A13). A deployment that needs unlinkability against a passive
observer who knows both identities MUST use a route-selection input set with a secret
component; this revision does not specify one.

**What is public, stated once.** Two things in the onion are public by construction and the
tables above say so rather than implying otherwise:

- **The relay's position.** `hop_index` is a cleartext field of the hop record (§2.7.2), so
  every observer of the envelope — and every relay that handles it — learns the hop's index in
  the route and the route length. The v1.2.0 claim that a middle relay does not know its
  position was false as written (it contradicted §2.2). v1.3.0 states the position as public.
  The position is a property of the route, not of the payload, and it is the same fact that
  the route commitment and the `route_id` already bind in the cleartext.
- **The route length.** `hop_count` is a cleartext field of the outer header (§2.7.1), so
  **every** relay — including the entry relay — learns the length of the route. The v1.3.x
  table above still listed "route length" among the things the entry relay does **not** know,
  which contradicted both the header layout and the bullet above it. v1.4.0 states the route
  length as public for every relay class. A relay still does not learn the **identity** of
  the hops it cannot see: it learns how many there are, not who they are.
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
    /// The route's epoch has passed. A SOURCE-side and mission-side error only:
    /// the epoch is inside the route id preimage and the route id is a one-way
    /// digest, so no relay can recover the epoch (§2.1).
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

**The transport hash is not on the wire (changed in v1.4.0).** `transport_hash` above is
`BLAKE3-256(tvr[0] || ... || tvr[hop_count-1])`, and the commitment carries it because the
commitment is computed over it. **No hop on the path can check it**: a relay holds only its
own `transport_vector_root`, never the other hops', so the route-level transport binding is
not verifiable by any single participant. v1.3.x carried a copy of it in the outer header at
offset 132; that field was **sent, parsed and never used**, and v1.4.0 removes it. The
offset now carries the `route_nonce` (§2.1), which **is** used — it is the field that makes
the route id recomputable and unique per source.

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

| Offset | Length | Field                   | Type       | Description                                                                     |
| ------ | ------ | ----------------------- | ---------- | ------------------------------------------------------------------------------- |
| 0      | 32     | `route_id`              | `[u8; 32]` | Route identifier (§2.1 OnionRoute)                                              |
| 32     | 32     | `message_id`            | `[u8; 32]` | Per-message identifier (§10.1 Message identifier uniqueness)                    |
| 64     | 32     | `layered_route_root`    | `[u8; 32]` | Merkle root of the ordered hop leaves (§2.6 Route Commitment)                   |
| 96     | 2      | `protocol_version`      | `u16`      | Onion protocol version (§2.7.6); `0x0104` for this revision                     |
| 98     | 2      | `hop_count`             | `u16`      | Number of relay hops in the route (2 to 8)                                      |
| 100    | 32     | `dest_ephemeral_public` | `[u8; 32]` | Destination layer's ephemeral public key (§3.1 step 1b, §2.7.4)                 |
| 132    | 32     | `route_nonce`           | `[u8; 32]` | The source's per-route-instance nonce (§2.1); binds the route id to this source |
| 164    | 8      | `freshness_witness`     | `u64`      | This message's per-route counter (§10.1); the relay's replay high-water mark    |

**The `route_nonce` field is new in v1.4.0** and replaces the `transport_vector_root` that
occupied offset 132 in v1.3.x. The field's width is unchanged, so the header is still 172
bytes and every size formula in §2.7.7 and §3.4 Protocol Bounds is unchanged — but the
**contents** of the header changed, so the wire protocol version changed to `0x0104`
(§2.7.6).

**The header size is 172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8.

**What the header does not carry, stated once.**

- The **route commitment** does **not** travel on the wire, in any revision. It is a construction-time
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
  derived per message from the source's per-message ephemeral key (§3.3 Key Freshness).
- The **intermediate relays** learn the existence of a destination layer and nothing more: they
  do not learn the destination's gateway id (it is inside the layer they cannot open) and they
  do not learn the destination's identity.

The residual leak is stated in §Security Considerations → Traffic Analysis.

#### 2.7.2 Hop record

The hop record is the cleartext descriptor of one hop. It is **354 bytes**. It is the wire
form of the structure in §2.2 OnionHop; the field order below is normative.

| Offset | Length | Field                   | Type        | Description                                                                                                                                                                           |
| ------ | ------ | ----------------------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0      | 2      | `hop_index`             | `u16`       | Hop index in route order; 0 = entry, `hop_count - 1` = exit. **Public**                                                                                                               |
| 2      | 32     | `relay_gateway`         | `[u8; 32]`  | Gateway id of this hop                                                                                                                                                                |
| 34     | 32     | `transport_vector_root` | `[u8; 32]`  | Transport vector root of this hop, as published by the source                                                                                                                         |
| 66     | 32     | `ephemeral_public_key`  | `[u8; 32]`  | Ephemeral public key for this hop's key agreement                                                                                                                                     |
| 98     | 96     | `inclusion_path`        | `[u8; 96]`  | 3 slots of 32 bytes; `ceil(log2(hop_count))` significant, rest zero                                                                                                                   |
| 194    | 128    | `encrypted_next_hop`    | `[u8; 128]` | 96-byte instruction ciphertext ‖ 16-byte tag ‖ 16 zero bytes (§2.7.3)                                                                                                                 |
| 322    | 32     | `hop_mac`               | `[u8; 32]`  | Hop MAC over this record's fields, the outer header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`, and this hop's payload blob (§3.1 step 2k) |

**The hop record size is 354 bytes**: 2 + 32 + 32 + 32 + 96 + 128 + 32.

**The shipped code and this field.** The shipped code fills
`transport_vector_root` with a **local** computation over the transport vector, not with a
value the source published under RFC-0856 §5.3.
**The encoding is pinned here (added in v1.4.2).** The v1.3.x text deferred the byte-level
encoding of this value to a later pass, which left the field's _role_ defined and its
_bytes_ undefined — and the field is an input to `hop_leaf` (§2.6), and therefore to
`layered_route_root`, and therefore to the `route_id`, and therefore to **every derived
key**. Two conforming implementations that computed it differently would derive different
keys and drop every envelope at the first hop: total interoperability failure, not a
degraded check. The encoding is therefore fixed by this document:

```text
transport_vector_root = BLAKE3-256(
    transport_type (u16, big-endian)   ||   -- 2 bytes
    domain_id                          ||   -- 32 bytes
    priority (u16, big-endian)         ||   -- 2 bytes
    bandwidth_class (u8)               ||   -- 1 byte
    censorship_score (u8)                    -- 1 byte
)
```

This is exactly what `compute_transport_vector_root` computes in
`crates/octo-network/src/orr/onion.rs`, and it is **not** the same object as RFC-0856 §5.3's
route-level `transport_vector_root`, which is a Merkle root over the route's transport
vectors. The two are different values with the same name: the one in RFC-0856 is route-level
and is what §2.6's `transport_hash` commits to, and the one here is per-hop and is what
`hop_leaf` commits to. **The divergence is named here so that no implementation mistakes one
for the other.**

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

**What the destination receives.** Exactly three things (the route commitment does not
travel on the wire in any revision):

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
version**: a `u16`, big-endian, whose value is `0x0104` for this revision (major 1, minor 4).
The encoding is `(major << 8) | minor`.

- A peer MUST read the version **before any decryption**. The field is at a fixed offset, so
  the peer first checks that the envelope is at least 100 bytes long, then reads the two bytes
  at offset 96.
- A peer that does not implement the version MUST drop the envelope and MUST count it as an
  **unsupported-version drop** — a distinct outcome from a MAC failure, a commitment failure
  or an oversize drop.
- The version a peer MUST accept is the one it implements. A v1.4.0 peer accepts
  `0x0104`. It MUST NOT accept a version it does not implement, and MUST NOT attempt to parse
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
  ceiling is below `DOT_OVERHEAD + ONION_OVERHEAD(2) = 282 + 1060 = 1342` bytes cannot carry a
  one-hop onion, and such a transport MUST be excluded from onion routes by route selection
  (RFC-0856).

**What a relay MUST do.**

- A relay MUST drop an envelope whose measured size exceeds the ceiling of the carrier it was
  received on, **before any decryption**, and MUST count it as an **oversize drop** — not as
  an attack, and not as a MAC failure. The bound the relay enforces is the **carrier's**
  ceiling, which it learns from the transport it received the envelope on; it is **not** the
  source-side `MAX_PLAINTEXT(route)` of this section, because that bound subtracts the
  source's `DOT_OVERHEAD` and `ONION_OVERHEAD` and the relay sees neither. The two bounds
  differ, and the relay's is the one that applies to it.
- A relay MUST drop an envelope whose declared `hop_count` is **less than 2 or greater
  than 8** (§3.4 Protocol Bounds), before any decryption.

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
   a. The source holds source_onion_secret (32 bytes, secret, source-local; see §3.3 Key Freshness)
   b. The source holds the destination's advertised static X25519 public key
   c. message_id is the 32-byte identifier of this message on this route, computed as
      §10.1 specifies — `BLAKE3-256("ocrypt:onion:v2:message_id" || route_id ||
      counter(u64 BE))`, with the counter being this message's per-route counter — and the
      counter itself travels on the wire as the outer header's `freshness_witness`
      (§10 Replay Protection, §10.1)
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
      §3.3 Key Freshness).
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
      (§3.3 Key Freshness).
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
              || layered_route_root           -- 32 bytes, the outer header's field
              || hop_count(u16 BE)            -- 2 bytes, the outer header's field
              || relay_gateway[i]             -- 32 bytes, this hop's record field
              || transport_vector_root[i]     -- 32 bytes, this hop's record field
              || ephemeral_public_key[i]      -- 32 bytes, this hop's record field
              || inclusion_path[i]            -- 96 bytes, this hop's record field
              || payload_blob_length(u32 BE)  -- 4 bytes, the length of the blob below
              || payload_blob[i]              -- this hop's payload blob, as received:
                                                -- the AEAD ciphertext followed by its
                                                -- 16-byte tag
              || encrypted_next_hop[i]        -- 128 bytes, the whole on-wire field

      **`layered_route_root` and `hop_count` are in the preimage (added in v1.4.0).** In
      v1.3.x they were not, and the omission was exploitable: the inclusion path's length is
      `ceil(log2(hop_count))` (§2.6), and `hop_count` is a cleartext header field. An attacker
      who rewrote the header's `hop_count` to 1 and its `layered_route_root` to the relay's
      own leaf value made the relay's §2.6 commitment check compute a zero-length path and
      **pass** on the attacker's value — so the relay forwarded an envelope whose route it
      had not checked at all. Both fields are per-route constants the source knows when it
      builds the MAC, so covering them costs 34 bytes of preimage and no key material, and it
      makes the **route-commitment check** meaningful again — an attacker can no longer void
      it by rewriting the two fields it reads. It does **not** make every header field
      tamper-proof: the header's `dest_ephemeral_public` is still outside the MAC's coverage,
      and the **exit hop** — which holds `mac_key[exit]` — can therefore rewrite it and re-MAC
      the envelope it substitutes. §3.3's destination-layer limits and §Security
      Considerations' outer-header row state the exception; the general claim that header
      tampering can never produce an accepted envelope is true only of a **keyless network
      attacker**.

      **The payload blob's length is in the preimage (added in v1.4.0).** Every other
      preimage field is fixed-width; the blob is not, and it is followed by a fixed 128-byte
      field. The `u32` length makes the preimage unambiguous: a verifier MUST NOT re-serialise
      the blob from parsed fields, and the length it uses MUST be the length of the byte
      string that followed this hop's 354-byte record in the received envelope.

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
   dest_ephemeral_public, route_nonce and freshness_witness from the outer
   header (§2.7.1). The relay **uses** the `route_id`, the `message_id`, the
   `freshness_witness`, the `layered_route_root` and the `hop_count`; it does **not** use the
   `route_nonce` or the `dest_ephemeral_public` — the first is the source's route-instance
   nonce, which the relay keys nothing by, and the second is only the destination's. They
   are read because the header has a fixed layout, not because the relay needs them.
4. Reject the envelope if it exceeds the protocol bounds (§3.4 Protocol Bounds) or the
   carrier ceiling of the transport it arrived on (§2.7.7). This MUST happen BEFORE any
   decryption.
5. Locate this hop's record: it is the hop record carried in the cleartext with the
   envelope. If its relay_gateway is not this relay's own gateway id, DROP the envelope.
   This hop's hop_index is the index field of that record; it is not an outer-header field.
6. REPLAY CHECK, in three parts. All three MUST happen before any decryption, so that a
   replay costs the relay no cryptographic work.
   a. MESSAGE-ID CHECK. Recompute
        message_id = BLAKE3-256("ocrypt:onion:v2:message_id" || route_id ||
                               freshness_witness(u64 BE))
      from the outer header's `route_id` and `freshness_witness`, and compare it with the
      header's `message_id` (§10.1). If they differ, DROP the envelope. This is what binds
      the message identifier to the freshness witness: an envelope whose two values are
      unrelated — a stale identifier with a fresh witness, or the reverse — never reaches
      the replay checks, and its replay key is not the one the cache holds.
   b. FRESHNESS-WITNESS CHECK. The header's `freshness_witness` is this message's per-route
      counter (§10.1). If the relay holds a high-water mark for this (`route_id`,
      `hop_index`) and that mark is greater than or equal to the witness, DROP the envelope
      as a replay (§10.2).
      A route the relay has no mark for is **not** a replay — the mark is absent, not zero
      (§10.2). The high-water mark is one counter per route, not a cache entry per message,
      so this check does not weaken when the cache is evicted.
   c. REPLAY-KEY CHECK. Compute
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
10. VERIFY THE HOP MAC. Recompute hop_mac over the PREIMAGE of §3.1 step 2k — which is, in
    order: the 19-byte ASCII domain label `"ocrypt:onion:v2:mac"`, the hop index, the outer
    header's `route_id`, `message_id`, `freshness_witness`,
    `layered_route_root` and `hop_count`; this hop's record fields (`relay_gateway`,
    `transport_vector_root`, `ephemeral_public_key`, `inclusion_path`); the payload blob's
    length as a 4-byte big-endian integer; this hop's payload blob as received (the AEAD
    ciphertext **and** its 16-byte tag); and the whole 128-byte `encrypted_next_hop` field —
    and compare it with the received hop_mac. The comparison MUST be CONSTANT TIME over all
    32 bytes. On mismatch, DROP the envelope.

    The enumeration above is the whole preimage. A peer that omits a field — in particular
    the outer header's `layered_route_root` and `hop_count`, or the blob's length — computes
    a different MAC and drops every honest envelope. The normative definition is §3.1 step
    2k; this step restates it in procedure order.
11. INSERT THE REPLAY KEY AND ADVANCE THE HIGH-WATER MARK. Now that the hop MAC has
    verified, insert replay_key into the relay's replay cache (§10 Replay Protection) and
    advance the relay's freshness high-water mark for this (`route_id`, `hop_index`) to
    `max(mark, freshness_witness)`, where `mark` is the mark before this envelope (§10.2).
    Neither MUST happen before the MAC verifies, or an unauthenticated peer could fill the
    relay's cache with entries of its choosing, or poison the high-water mark and make the
    relay drop honest envelopes.

    **This step runs before the commitment check (step 14) and the layer check (step 15),
    and that ordering is deliberate.** An envelope whose MAC verifies but whose commitment
    check or layer check subsequently fails has therefore already advanced the mark and
    consumed a cache slot. The cost is bounded and it falls on the peer that sent it: the
    mark is keyed by the `route_id`, and since v1.4.0 the route id is bound to one source's
    route instance (§2.1), so only that source's own later messages on that route can be
    affected. A peer that sends malformed envelopes can raise the bar for its own route —
    which is a denial of service against itself, and against nobody else.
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
15. Decrypt this hop's payload blob with nonce_payload → the plaintext of this hop's layer
    (§3.1 step 2j). What that plaintext **is** depends on the hop:

    - At a **relay** hop (this hop's index is not the exit), the plaintext is the next hop's
      hop record followed by the next hop's payload blob. The relay MUST check that the
      plaintext is at least 354 bytes plus 16 bytes — a whole hop record and a minimal blob —
      and MUST DROP the envelope otherwise. The blob's length is the remainder of the
      plaintext; the relay MUST NOT need to parse the blob itself, because the next hop
      parses it.
    - At the **exit** hop (this hop's index is the exit), the plaintext is the
      **destination layer** (§3.1 step 1g) and nothing else. There is no next hop's record
      and no next payload blob. The exit MUST check that the plaintext is **at least 148
      bytes** — a 132-byte descriptor plus the 16-byte tag — and MUST DROP the envelope
      otherwise. The exit **cannot** check the exact length: the payload length is a field
      of the descriptor, and the descriptor is what the exit cannot open (§3.1 step 1g). The
      exact length is checked by the **destination**, which opens the layer, reads the
      descriptor's `payload_length` field and checks it against the length it received
      (§3.2, the destination's steps).
16. Forward, via the transport vector from step 13:

    - At a **relay** hop: `outer_header || next hop's record || next hop's payload blob`.
    - At the **exit** hop: `outer_header || destination layer` — the exit forwards the
      **still-encrypted destination layer** to the destination's gateway id, and nothing
      else. The exit does not forward a hop record, because there is no next hop.
```

**The relay's own hop index.** Step 5 is where the v1.2.0 contradiction is resolved: the hop
index is a field of the hop record (§2.7.2) and of nothing else. §10 Replay Protection keys
the replay check on that index, and the outer header carries no index.

**The destination layer.** The exit relay performs steps 1–15 exactly as above. What it
recovers in **step 15** — not in step 10, which is the hop MAC check — is the **destination
layer**, still encrypted for the destination: not the payload. The exit relay therefore knows
the destination's gateway id (it is the next hop in the instruction block) and the payload
**contents** remain unknown to it. The exit forwards `outer_header || destination layer` to
that gateway (step 16), and the destination receives the outer header together with the
destination layer (§3.1 step 1h).

The **destination** opens the destination layer with its own static private key. It receives
the outer header together with the destination layer (§3.1 step 1h). Before opening anything
it MUST recompute the `message_id` from the header's `route_id` and `freshness_witness` and
reject the envelope if the two do not match (§10.1, §3.2 step 6a), and it MUST check its
`(route_id, message_id)` set for a duplicate (§10.1):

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

| Party        | Learns                                                                                                                                                           | Does not learn                                                                         |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Entry relay  | its own hop record, the next hop, the **route length** (the cleartext `hop_count`), the transport peer address it received it from                               | the source's identity, the destination, the payload                                    |
| Middle relay | its own hop record, the previous hop, the next hop, the **route length** (the cleartext `hop_count`)                                                             | the source, the destination, the payload, the identity of the hops beyond the next hop |
| Exit relay   | its own hop record, the previous hop, the destination gateway id, the destination layer's ephemeral public key, the **route length** (the cleartext `hop_count`) | the payload, the destination's identity keys, the source, the earlier hops             |
| Destination  | the payload, the layered route root, the destination descriptor                                                                                                  | the source (unless it is the source), the route, the relay identities                  |

The property that holds at every hop is: **no relay learns the payload contents, and no relay
holds both the source and the destination**. The exit relay learns the destination's _gateway
id_ — it must, to forward — and nothing of the payload.

#### 3.3 Key Freshness, and the Forward Secrecy This Construction Does **Not** Provide

**Corrected in v1.4.0 — the previous heading claimed a property the construction does not
have.** v1.3.x called this section "Forward Secrecy" and stated that "compromise of a
relay's long-term key does not expose past or future sessions on that route". **That claim
was false.** The hop key agreement is **ephemeral-static**: the source contributes a
per-message ephemeral private key and the relay contributes only its **long-term static**
key (§3.1 step 2c),

```text
shared_secret = X25519(ephemeral_private[i], relay_public[i])
```

and X25519 is symmetric, so

```text
shared_secret = X25519(relay_private[i], ephemeral_public[i])
```

The relay's `ephemeral_public[i]` is **cleartext on the wire** (§2.7.2). An adversary who
records envelopes and who later obtains **one** relay's static X25519 private key — key
theft, a hostile relay operator, a lawful demand — recovers that relay's `shared_secret` for
every recorded message through it, and with it the `session_key`, the `nonce_payload`, the
`nonce_instructions` and the `mac_key`, and peels the whole route. The v1.2.0 fix removed the
_observer-can-derive_ variant (an ephemeral derived from public data); it left the
_key-compromise_ variant, which is the variant the "Forward Secrecy" goal actually names.

**What the construction actually provides (v1.4.0).**

- **Per-message key freshness.** Every hop's session key, MAC key and both nonces are fresh
  per message, because `message_id` is fresh per message (§10.1) and every derivation binds
  it. Two different messages never share a `(key, nonce)` pair.
- **Confidentiality against a passive observer of the route.** An observer sees the relay's
  static public key and the source's ephemeral public key, and cannot compute the shared
  secret, because the source's ephemeral **private** key never leaves the source.
- **Isolation between hops.** Compromising one hop's session key exposes that hop's layer
  and nothing else; each hop's key is derived from its own shared secret.
- **No forward secrecy against a relay's key compromise.** An adversary with a relay's static
  private key recovers that relay's past **and** future hop layers. The construction provides
  **no** forward secrecy in that direction.
- **No forward secrecy against the source's secret compromise.** An adversary with
  `source_onion_secret` recomputes every ephemeral private key — the derivation is
  deterministic — and therefore every session key, of every message the source has ever
  sent. The source MUST rotate `source_onion_secret` per route epoch, and an epoch's worth of
  traffic is exposed if the secret is compromised within that epoch.
- **No forward secrecy at the destination** — see "The destination layer's limits" below.

**What would provide forward secrecy, and is not implemented here.** The hop agreement would
have to be **ephemeral–ephemeral**: the relay contributes a per-message ephemeral key of its
own, published in the hop record, and the shared secret is computed from the two ephemerals;
the relay's long-term key would then authenticate the relay's ephemeral rather than
contribute to the secret. A weaker variant — a **per-epoch** relay ephemeral published in the
gateway directory — yields "forward secrecy up to the relay's next epoch rotation". Neither
is implemented by this revision; both are recorded in §Future Work, and neither may be
claimed by an implementation of this version. An implementation that requires erasure-based
forward secrecy MUST draw the source's ephemeral private key from a CSPRNG and erase it,
which is a stricter profile than the one this revision mandates.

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
- **Zeroization.** The shared secret, the session key, the MAC key, the destination key and
  the destination shared secret MUST be zeroized after use, on every path including error
  paths. The **ephemeral private key** is a different case and is stated separately: it is a
  deterministic function of `source_onion_secret`, `route_id` and `message_id` (§3.1 step 2a),
  so the source can recompute it for the whole epoch and **zeroizing the copy in memory
  protects nothing**. The requirement on it is that it MUST NOT be **retained** beyond the
  message that uses it, and the property that actually matters is the source's rotation of
  `source_onion_secret` per epoch.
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

**The property this yields, stated exactly (restated for v1.4.0).**

- Compromise of a **relay's long-term key** DOES expose that relay's past and future hop
  layers. The hop agreement is ephemeral-static, and X25519 is symmetric. **This is a limit
  of the construction, not an oversight**, and it is stated here rather than claimed
  away: the "Forward Secrecy" goal of earlier revisions was **wrong**, and the design goals,
  the security considerations and the C2 row of the adversarial review have been corrected to
  match this text.
- Compromise of the **source's long-term secret** (`source_onion_secret`) DOES allow an
  attacker who also knows the `message_id`s to recompute the ephemeral private keys of past
  messages. This is an explicit limit of the construction, not an oversight: the source MUST
  rotate `source_onion_secret` per route epoch, and an epoch's worth of traffic is exposed if
  the secret is compromised within that epoch. Implementations that require erasure-based
  forward secrecy MUST instead draw the ephemeral private key from a CSPRNG and erase it, which
  is a stricter profile than the one this revision mandates.
- **Per-hop isolation** holds: compromising one hop's key does not expose the other hops'
  layers, because each hop's session key is derived from that hop's own shared secret.

**The destination layer's limits, stated (added in v1.3.0, amended in v1.4.2).** The
destination layer is a static-key agreement: the destination's **static** private key and the
source's per-message ephemeral private key. Three consequences follow, and v1.2.0 stated
none of them:

- **No forward secrecy at the destination.** Compromise of the destination's **static** private
  key exposes every past destination layer of every route the destination has served, because
  `dest_shared` is recomputable from the static key and the (public) `dest_ephemeral_public`
  in the outer header, and `dest_key` follows from `dest_shared` and the public `route_id` and
  `message_id`. The destination layer therefore protects the payload from relays, **not** from
  a later compromise of the destination's own key.
- **No source authentication, and therefore payload substitution by the exit relay (the
  round-7 finding).** The destination layer's key is derived from the **destination's static
  key** and the **source's** ephemeral. The destination's **static public** key is public —
  it is advertised, and the exit relay holds it (A1) — so **anyone** who holds it can mint a
  destination layer that the destination will open. The exit relay is the party that
  assembles the final wire form `outer_header || destination layer` (§3.2 step 16), it holds
  `mac_key[exit]` because it derives it from its own session key, and the header's
  `dest_ephemeral_public` is **not** covered by the hop MAC (§3.1 step 2k). The exit relay
  can therefore substitute the payload wholesale: choose its own `dest_ephemeral_private`,
  derive `dest_key` and `nonce_destination` from it, build a descriptor carrying any payload
  it likes, rewrite the header's `dest_ephemeral_public` to its own ephemeral, re-MAC the
  substituted blob, and forward it. **Every check the destination performs passes.**
  The protocol's claim is therefore precise: the destination layer gives the payload
  **confidentiality against the relays**, and it gives **no authenticity at all** — neither
  of the source, nor of the route, nor of the payload's contents. The exit relay cannot
  _read_ the payload, and it can _replace_ it. §2.3, the roles table, §Security
  Considerations, §Threat coverage and §Adversary Analysis have been corrected to say so,
  and the remedy is recorded as F11 in §Future Work: the destination layer needs a
  **source-authentication key** — the source's identity key, published in the gateway
  directory, with a MAC or signature over the descriptor — which is a descriptor format
  change and therefore a wire change.
- **The source can steer the ephemeral.** The source derives `dest_ephemeral_private`
  deterministically from `source_onion_secret`, `route_id` and `message_id` (§3.1 step 1a).
  A source that is malicious can therefore choose the destination-layer ephemeral, and with
  the all-zero check of the previous bullet it cannot force a degenerate shared secret. The
  residual limit — that the source holds a key that opens every destination layer it builds —
  is inherent to the construction and is stated here rather than left implicit.

#### 3.4 Protocol Bounds

The bounds below are normative. They exist so that a peer cannot force a relay to spend
unbounded work or to hold unbounded state.

| Bound                          | Value                                     | Rule                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------ | ----------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Minimum hop count              | 2                                         | A route with `hop_count < 2` MUST be rejected at construction and MUST be dropped at the relays. **The minimum is 2, not 1**: at `hop_count = 1` the single relay is simultaneously the entry and the exit, so it holds the source's transport peer address **and** the destination, and the §2.3 invariant — no relay possesses both source and destination information — is false for a permitted configuration |
| Maximum hop count              | 8                                         | A route with `hop_count > 8` MUST be rejected at construction and MUST be dropped at the relays                                                                                                                                                                                                                                                                                                                   |
| Maximum payload size           | 65536 bytes                               | The plaintext payload MUST NOT exceed 65536 bytes; a larger payload MUST be rejected                                                                                                                                                                                                                                                                                                                              |
| Effective payload size         | `MAX_PLAINTEXT(route)`                    | The payload MUST NOT exceed the carrier-derived bound of §2.7.7; the source MUST drop the message rather than truncate it                                                                                                                                                                                                                                                                                         |
| Instruction block              | 96 bytes plaintext, 128 bytes on the wire | Fixed, as in §2.7.3                                                                                                                                                                                                                                                                                                                                                                                               |
| Outer header                   | 172 bytes                                 | Fixed, as in §2.7.1                                                                                                                                                                                                                                                                                                                                                                                               |
| Hop record                     | 354 bytes                                 | Fixed, as in §2.7.2                                                                                                                                                                                                                                                                                                                                                                                               |
| Destination descriptor         | 132 + payload bytes                       | Fixed apart from the payload, as in §2.7.4                                                                                                                                                                                                                                                                                                                                                                        |
| Maximum envelope size          | 320 + 370 × hop_count + payload           | Per §2.7.5; 68816 bytes at the maximum route and payload. This EXCEEDS every carrier ceiling RFC-0850 defines, so §2.7.7's bound governs                                                                                                                                                                                                                                                                          |
| Maximum inclusion path         | 3 slots (96 bytes)                        | Follows from the maximum hop count (`ceil(log2(8)) = 3`)                                                                                                                                                                                                                                                                                                                                                          |
| Maximum replay state per relay | 65536 entries                             | §10 Replay Protection                                                                                                                                                                                                                                                                                                                                                                                             |

**Work bound.** A relay performs at most two AEAD operations (one instruction block of 96
bytes, one payload blob of at most **68290** bytes — the nested hop records and the
destination layer of the longest permitted route at the maximum payload, `354 × 7 + 132 +
65536 + 32 + 16 × 7` — plus at most one MAC verification per envelope), i.e. `O(MAX_PAYLOAD)`
work per received envelope, independent of anything the peer controls. The v1.3.x bound of
"65536 + 8×16 bytes" understated the payload blob by the size of the nested records it
carries. The source performs at most `MAX_HOPS + 1` AEAD encryptions over a payload of at most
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

| Purpose               | Label (ASCII)                        | Length | salt                    | ikm                        | info                                                        | Output       |
| --------------------- | ------------------------------------ | ------ | ----------------------- | -------------------------- | ----------------------------------------------------------- | ------------ |
| Hop session key       | `ocrypt:onion:v2:session`            | 23     | label                   | `shared_secret` (32)       | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32           |
| Payload nonce         | `ocrypt:onion:v2:nonce:payload`      | 29     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12           |
| Instructions nonce    | `ocrypt:onion:v2:nonce:instructions` | 34     | label truncated to 32 B | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12           |
| Hop MAC key           | `ocrypt:onion:v2:mac`                | 19     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32           |
| Destination key       | `ocrypt:onion:v2:destination`        | 27     | label                   | `dest_shared` (32)         | label ‖ `route_id` ‖ `message_id`                           | 32           |
| Destination nonce     | `ocrypt:onion:v2:nonce:destination`  | 33     | label truncated to 32 B | `dest_key` (32)            | label ‖ `route_id` ‖ `message_id`                           | 12           |
| Ephemeral private key | `ocrypt:onion:v2:ephemeral`          | 25     | label                   | `source_onion_secret` (32) | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32           |
| Route id              | `ocrypt:onion:v2:route_id`           | 24     | —                       | —                          | see §2.1 OnionRoute                                         | 32           |
| Route commitment      | `ocrypt:onion:v2:route_commitment`   | 32     | —                       | —                          | see §2.6 Route Commitment                                   | 32           |
| Hop leaf              | `ocrypt:onion:v2:hop_leaf`           | 24     | —                       | —                          | see §2.6 Route Commitment                                   | 32           |
| Replay key            | `ocrypt:onion:v2:replay`             | 22     | —                       | —                          | see §10 Replay Protection                                   | 32           |
| AEAD AAD prefix       | `ocrypt:onion:v2:aad`                | 19     | —                       | —                          | label ‖ `hop_index` ‖ `route_id` ‖ `message_id` ‖ `purpose` | 19 + 67 = 86 |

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
    /// The same structure as a real envelope's outer header and hop records
    /// (§2.7.1, §2.7.2), including the cover envelope's own route id and
    /// freshness witness.
    outer_header: [u8; 172],
    /// The same nested layer assembly as real traffic (§2.7.5): the record of
    /// each hop followed by the payload blob of the next hop, with the
    /// destination layer at the bottom.
    hop_records: Vec<[u8; 354]>,
    /// The nested payload blobs, innermost first (§2.7.5).
    payload_blobs: Vec<Vec<u8>>,
    // Note: cover flag is encrypted in the innermost layer, visible only to the
    // destination. A cover envelope is an ordinary envelope on a COVER ROUTE —
    // one whose route_nonce is disjoint from the live route's — and it MUST NOT
    // be emitted on the live route's id (§6.1). Its length follows the same
    // formula as a real envelope's, `320 + 370 x hop_count + payload`, and a
    // cover envelope of a different length is a size-analysis oracle
    // (§Security Considerations, Traffic Analysis).
}
```

**The cover traffic's identifier namespace (added in v1.4.0, corrected in the same
revision's review).** A cover envelope is an **ordinary envelope**: it MUST satisfy the same
§10.1 construction, so its `message_id` is the §10.1 digest of **its own** route id and its
own counter, and any peer that recomputes the message id (§3.2 step 6a) MUST accept it. The
namespace separation therefore comes from the **route**, not from a second digest: the cover
route's `route_nonce` MUST be disjoint from the live route's, so the cover route's route id —
and with it the cover route's `message_id` namespace and its replay keys — is distinct from
the live one. The source MUST NOT reuse a live `route_nonce` for a cover route, and MUST NOT
emit a cover envelope on the live route's id. The source MUST keep the cover route's counter
durable and separate from the live counter, for the same reason the live one is durable: a
counter that rewinds repeats a `message_id` and a `(key, nonce)` pair.

An earlier draft of this revision required the cover traffic to use "its own salt and label"
for its `message_id`. That was wrong and is withdrawn: a `message_id` that is not the §10.1
digest of a route id and a counter is rejected by every conforming peer, so every cover
envelope would have been rejected.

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

**What a cover envelope MUST match (rewritten in v1.4.2).** The v1.3.x text required
indistinguishability in five properties, three of which this RFC does not deliver and one of
which it cannot. The list that is actually implemented is:

- **Same encryption layers** — a cover envelope is an ordinary envelope on a cover route.
- **Same transport vectors and the same envelope format.**
- **Same length formula** — `320 + 370 × hop_count + payload`, the same as a real envelope's.
  The properties that are **not** delivered, and are stated rather than promised:
- **Same timing patterns** — §6.2 specifies a rate, not a timing model. There is no jitter,
  no scheduling discipline and no burst model in this RFC.
- **Same size distribution** — there is no padding and no size bucketing, so a cover
  envelope's length is a function of its own payload and nothing matches a real envelope's
  distribution.
- **Same route construction** — §8's route selection is deterministic, so a cover route built
  from the same DRS inputs as a real route has the **same hop set**, which is itself a
  distinguisher. A cover route must therefore be built from a **different** set of DRS
  inputs, and this RFC does not specify how a source produces one.
  "Indistinguishable" is a property of a **deployment**, not of this document. What this
  document delivers is that a cover envelope is structurally identical to a real one and can be
  distinguished only by an observer who correlates its route, its timing and its size against
  the real traffic.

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
  carried in the cleartext outer header of the onion (§2.7.1). Its construction is the one in
  §10.1 Message identifier uniqueness and there is **no** alternative: it MUST be
  `BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter)`. It is **not** the DOT
  envelope identifier of RFC-0850; the DOT envelope identifier is a separate field of the
  transport envelope, and deriving one from the other is what made the two sections of this
  RFC contradict each other in v1.3.x.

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
    "ocrypt:onion:v2:message_id" ||   -- 26 bytes, ASCII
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

**The binding is normative (added in v1.4.0).** **Any** peer that holds the outer header
MUST recompute the `message_id` from the header's `route_id` and `freshness_witness` and
MUST reject an envelope whose `message_id` is not that digest. Both inputs are in the
cleartext header, so this is a hash over public bytes and any peer can do it — the relay
does it in §3.2 step 6 and the destination does it in its own steps. The rule binds the two
values to each other in the protocol, not only in the vectors: an envelope whose
`message_id` and `freshness_witness` are unrelated is rejected before it reaches the replay
checks. The rule was stated only in
§Test Vectors in v1.3.x, where it bound nothing; it is now a requirement of the protocol,
and it is the reason the construction below has **no alternative**.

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
4. **Per route, and safe to restart (changed in v1.4.0).** The counter is scoped to one
   `route_id`, and it restarts at 0 for a new `route_id`. In v1.3.x that restart was
   **unsafe**: the `route_id` was a pure function of public, repeating inputs, so a source
   that rotated back to a relay set it had used before re-derived the same `route_id`, the
   counter restarted at 0, and the first message of the "new" route repeated the `message_id`
   — and therefore the ephemeral private key, the session key and the `(key, nonce)` pair —
   of the first message of the old route. **That is the nonce reuse Test Vector 4 exists to
   refute, and the v1.3.x construction permitted it.** v1.4.0 binds a per-source, per-route-
   instance `route_nonce` into the route id preimage (§2.1), so a route id is never reused by
   its source and the restart is safe. The source MUST also invalidate the route's derived
   keys when the epoch rotates (§3.3 Key Freshness).

**There is no alternative construction (changed in v1.4.0).** v1.3.x permitted a source to
draw `message_id` from a CSPRNG with a persistent used-set. That alternative is **removed**,
for two reasons the round-5 review established: under it there was no counter, so the
normative requirement to put "the counter itself" on the wire as the `freshness_witness` was
unimplementable — the alternative could not emit a conforming envelope at all; and it
contradicted the verifier rule, because a CSPRNG `message_id` is not the digest the rule
computes, so the RFC simultaneously permitted and forbade the same construction. The
counter-based construction above is the **only** one, it supplies the freshness witness
directly, and it is checkable by any verifier that holds the header.

**On a suspected collision — refuse, do not re-derive.** If the source detects that the
`message_id` it has generated has already been used on that route — by the counter having
been reused after a restore from backup, by a used-set hit, or by any other means — the
source MUST **refuse to emit the message**, MUST NOT silently re-derive a different
`message_id` for it, and MUST report `OrrError::MessageIdCollision`. Refusing is the only
behaviour that is safe: re-deriving moves the problem to the next derivation and hides it.

**A counter rewind MUST be detected, not merely improbable (added in v1.4.0's review).** The
collision rule above only fires if the source _detects_ the reuse, and a source restored
from a backup has, in effect, forgotten that it used the counter values above the restored
point. The source MUST therefore keep, alongside the counter, a durable **high-water mark**
of the largest counter value it has ever used on that route, and on startup MUST compare the
restored counter with that mark. If the restored counter is **lower** than the mark, the
source MUST treat the route as compromised: it MUST refuse to emit on that route and MUST
report `OrrError::MessageIdCollision`. A source that cannot detect a rewind has no defence
against one, and a rewind is exactly the event that reproduces a `(key, nonce)` pair.

**The counter store's bound (added in v1.4.0's review).** The source's per-route counter
store MUST be bounded, and it MAY be pruned when a route is retired — a route's counter is
never needed again once its route id can never be reused, which §2.1's route nonce
guarantees. A source that prunes a counter store for a route it might still use MUST keep the
route's high-water mark for as long as it might still use the route, because the mark is
what detects a rewind.

**The freshness witness, and what the relay does with it.** The source-side guarantee above
is what makes the nonce-uniqueness argument hold, and it is what the relay's replay defence
is built on. The relay MUST maintain, **per (`route_id`, `hop_index`)**, a **high-water
mark**: the largest `freshness_witness` it has accepted for that route **at that hop**. The
hop index is part of the key because nothing forbids a route from naming the same gateway at
two hop indices, and one relay would otherwise hold two marks for one route — the same
reason the `hop_index` is part of the replay key. The rules are in §10.2. The point of the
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
  pair is already in that set. **That set is writable by anyone who knows the destination's
  static public key** (stated in v1.4.2): the destination layer carries no source
  authentication (§3.3), so an attacker who holds the destination's public key can mint a
  layer with an **attacker-chosen** `(route_id, message_id)` and insert that pair into the
  destination's set. The set is bounded, so the attacker can flush honest entries with a
  bounded number of insertions and make already-delivered honest messages replayable. The
  destination's duplicate rejection is therefore **weak against an active attacker and
  probabilistic under memory pressure**, and both facts belong to the reader of this
  document rather than to a footnote: the remedy is the source authentication of F11. The destination's set is the last line of defence against
  delivery duplication, and it MUST be persistent across restarts for the same reason the
  source's counter is.

**Replay key.**

```text
replay_key = BLAKE3-256(
    "ocrypt:onion:v2:replay"  ||   -- 22 bytes, ASCII (correct)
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

- A relay MUST keep, for each (`route_id`, `hop_index`) it has seen, a **high-water mark**: the largest
  `freshness_witness` it has accepted for that route.
- A route the relay has **not yet accepted an envelope for has no mark**. The mark is
  **absent**, not zero. A relay MUST NOT initialize the mark to zero: the first message a
  source emits on a route carries `freshness_witness = 0` (§10.1), and a mark of zero would
  make the rule below drop that first message as a replay. The comparison below applies
  **only when a mark exists** for the `route_id`.
- On receiving an envelope, the relay MUST compare the header's `freshness_witness` with the
  mark for that (`route_id`, `hop_index`). If a mark exists and the witness is **less than or
  equal to** the mark, the relay MUST drop the envelope as a replay, before any decryption
  (§3.2 step 6b).
- The relay MUST advance the mark **only after the hop MAC has verified** (§3.2 step 11),
  and then only to `max(mark, witness)`. A relay MUST NOT advance the mark for an envelope
  it dropped, and MUST NOT advance it on the strength of an unauthenticated witness: the
  witness is covered by the hop MAC (§3.1 step 2k), so a rewritten witness fails the MAC and
  the mark is left alone.
- The mark is **per (route, hop)**: at most one 8-byte counter plus the 32-byte `route_id`
  and the 2-byte hop index per known route and hop. A relay MUST bound the number of routes it remembers (at most 65536 routes, i.e. at
  most 2 MiB of high-water state) and MUST evict the least recently used route's mark when
  the bound is reached. Evicting a route's mark lowers the relay back to the cache-only
  defence for that route, which is why the two are used together.
- **The mark's key is the route id, and the route id is per source (changed in v1.4.0).** A
  route id binds a per-source, per-route-instance `route_nonce` (§2.1), so two sources on the
  same relay list have different route ids and therefore different marks. In v1.3.x the route
  id was a function of public route inputs alone, so two sources on the same route shared
  one mark and one `message_id` namespace, and the second source's first message was dropped
  by the first source's witness. That is fixed, and the relay's state is keyed by the
  `route_id` alone.
- **What the eviction does NOT defend against (stated in v1.4.0).** The bound above is
  evictable, and **every node may act as a source**. A peer that emits one envelope on each
  of 65 537 distinct route ids evicts every other route's mark, and a peer that emits 65 536
  valid envelopes evicts every honest replay key. A previously captured envelope then has no
  mark and no cache entry, and the relay's two checks both pass. The v1.3.x text defended
  only an **unauthenticated** flood; the authenticated flood is cheap and is **not** defended
  against here. The bound on the cost is stated: an attacker needs one envelope per distinct
  route id to flush the marks, and one per distinct message to flush the cache, and both are
  bounded by the relay's own limits — 65 536 routes and 65 536 entries. The destination's own
  duplicate rejection (§10.1) is the last line of defence, and it is likewise bounded and
  evictable, so under memory pressure the destination's rejection is **probabilistic, not
  absolute**. A relay that must not be flushed this way MUST pin the marks of routes it
  currently serves, at the cost of unbounded state; this RFC does not mandate that.
- **The cost of a high-water mark, stated honestly.** A relay that accepts envelopes out of
  order on the same route — a reordering transport — will drop the older envelope, because
  its witness is not newer than the mark. **The loss is terminal for that message.** The
  witness is the source's per-route counter, so a retransmission of a dropped envelope
  carries the **same** witness and is rejected by the mark and by the replay cache, exactly
  as the original was. A source that wants to resend a message MUST allocate a **new**
  counter value — and therefore a new `message_id` and a new `(key, nonce)` set — and send a
  fresh envelope. Re-sending the old envelope is not a retry; it is a replay, and the
  protocol will treat it as one. This is a deliberate trade: the mark buys replay
  rejection that survives cache eviction, and it costs tolerance of reordering. A relay that
  must tolerate reordering MUST keep the replay cache as well (§10.2), and MUST treat a
  dropped older envelope as dropped, not as failed.

**The cache lookup is an unauthenticated "have I seen this before?" oracle (stated in
v1.4.0).** The replay-cache lookup of step 6c happens **before** the hop MAC verifies,
because a relay that checked the cache only after the MAC would do the MAC's work for every
probe. The consequence is that a peer that presents an envelope with a chosen `message_id`
can learn, from the relay's behaviour — accepted, dropped, or dropped later — whether the
relay has previously seen that `message_id` on that route. The oracle is bounded: the
freshness high-water mark of step 6b is an O(1) check that rejects a replayed witness
**before** the cache is consulted, so the oracle only distinguishes "witness is newer than
the mark" from "witness is not"; it does not expose the cache's contents. A relay that must
not offer even that MUST consult the cache only after the MAC verifies, at the cost of doing
the MAC's work for every unauthenticated envelope. This RFC does not mandate that.

**State and its bound.** A relay's replay cache holds at most **65536** replay keys of 32
bytes each, i.e. at most **2 MiB** of replay state per relay, plus the associated insertion
metadata. A relay MUST evict entries when the cache is full. Eviction MUST be deterministic:

1. First, entries whose age exceeds the replay window `ORR_REPLAY_WINDOW` (network-configured,
   default 1 hour, measured on the logical clock of RFC-0850) are evicted, oldest first.
2. Then, if the cache is still full, the oldest remaining entries are evicted, with the
   lexicographic order of the `replay_key` bytes as the tiebreaker.

**Inner layer.** There is **no** inner-layer replay check, and there is no inner envelope:
the onion's layers are AEAD ciphertexts, not transport envelopes, and the relay has no
`(envelope_id, payload_hash)` to verify — RFC-0850's canonical replay protection applies to
the **transport** envelope that carries the onion, which the relay does not parse. The
replay defence for the onion is entirely the two mechanisms above: the freshness high-water
mark and the replay cache, both keyed on the onion's own identifiers. The v1.3.x text claimed
an inner-layer check that no field and no step of this RFC supported; the claim is removed
rather than reworded.

**Interaction with layered encryption.** The outer replay check is performed on the cleartext
outer header (`route_id`, `message_id`) together with the relay's own hop index, which is
authenticated by the hop MAC but not encrypted. This lets a relay reject a replay without
decrypting. The unencrypted header is therefore not a confidentiality channel: it MUST NOT
carry anything the source does not intend to be public, and `route_id` in particular is public
(§2.1 OnionRoute Derivation).

**The header is not integrity-protected on its own (added in v1.3.0, amended in v1.4.0).**
The hop MAC covers the `route_id`, the `message_id`, the `freshness_witness`, the
`layered_route_root` and the `hop_count` (through the PREIMAGE of §3.1 step 2k), but **two**
outer-header fields are not covered: the `route_nonce` and the `dest_ephemeral_public`. An
attacker who rewrites them can cause the envelope to be **dropped** (the AEAD then fails), but
cannot cause it to be **accepted**: the values that matter for acceptance are either inside
the AEAD ciphertexts or bound into the `route_id` and the keys. Header tampering is therefore a
denial-of-service vector, not a forgery vector, and it is stated as such.

v1.3.x left **four** header fields uncovered, and two of them were exploitable: `hop_count`
and `layered_route_root` are the two inputs to the relay's route-commitment check (§2.6,
§3.2 step 14), and an attacker who rewrote them could void that check entirely. v1.4.0 puts
both into the hop MAC's preimage, which is why the two remaining uncovered fields are
innocuous.

The `route_nonce` is the one uncovered header field with a **reader**: the `route_id` is
`BLAKE3(route inputs ‖ route_nonce)`, so an auditor who knows the route's public inputs uses
the header's `route_nonce` to confirm that the header's `route_id` is the one this source
built. A relay does not need it and does not use it — the relay keys all of its state by the
`route_id` — so rewriting the `route_nonce` costs an attacker a denial of service against
auditors and nothing else.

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

| #   | Assumption                                                                                                                                                                                                                                      | Blast radius                                                                                                                                                                       | Tracked to closure                                                                                                                                                                              |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | The source can obtain the destination's advertised static X25519 public key (gateway discovery, RFC-0851)                                                                                                                                       | high — without it there is no destination layer, and the exit sees the payload                                                                                                     | §3.1 step 1; the destination-key advertisement is an implementation obligation in §Implementation Phases                                                                                        |
| A2  | The `transport_vector_root` in a hop's **own record** is the root of the vector that hop actually uses, so the relay's leaf (§2.6) and the transport it forwards over agree                                                                     | high — if it is not, the leaf check fails and the envelope is dropped, and the relay would forward over the wrong transport                                                        | §2.7.2, §3.2 step 14; the encoding of a transport vector root is RFC-0856's, not this document's. **The route-level transport binding is not on the wire and is not checked by any hop** (§2.6) |
| A3  | The carrier (RFC-0850) is honest about the envelope size and does not fragment silently                                                                                                                                                         | medium — an envelope above the carrier ceiling is dropped by the source (§2.7.7)                                                                                                   | §2.7.3; onion-level fragmentation is explicitly out of scope                                                                                                                                    |
| A4  | The source's durable per-route counter survives restarts and is persisted **before** the envelope is emitted                                                                                                                                    | high — a reset repeats every (key, nonce) pair for that route                                                                                                                      | §10.1; the persistence is an implementation obligation                                                                                                                                          |
| A5  | Epoch rotation invalidates a route and its derived keys                                                                                                                                                                                         | high — a route used across two epochs would derive keys under two route ids                                                                                                        | §9, §10.1                                                                                                                                                                                       |
| A6  | The relay's per-route high-water mark tolerates **no reordering** on a route                                                                                                                                                                    | medium — out-of-order delivery causes a drop, not a mis-delivery                                                                                                                   | §10.2; stated as a cost of the mechanism                                                                                                                                                        |
| A7  | A relay's replay cache is bounded and evicted deterministically, and the high-water mark — not the cache — is what rejects a replay                                                                                                             | medium — if the cache is the only defence, eviction reopens the replay hole                                                                                                        | §10.2                                                                                                                                                                                           |
| A8  | The BLAKE3 keyed-mode extract/expand construction is acceptable as the session KDF, and RFC-0853 §1.1's "RFC 5869 with HMAC-BLAKE3" wording is to be corrected rather than implemented                                                          | medium — two implementations claiming conformance would derive different keys                                                                                                      | §4.1; the conformance obligation on RFC-0853 is stated in §4.1 and tracked in §Future Work                                                                                                      |
| A9  | The destination contributes no per-message ephemeral, so the destination layer gives **no forward secrecy against the destination's own static key**                                                                                            | medium — compromise of that key exposes every past destination layer                                                                                                               | §3.3 states the limitation explicitly; the ephemeral-ephemeral alternative is §Future Work                                                                                                      |
| A10 | The cleartext header's `message_id`, hop index and `dest_ephemeral_public` leak volume, route length and the existence of a destination layer                                                                                                   | low — traffic analysis, not a forgery                                                                                                                                              | §Security Considerations → Traffic Analysis, stated as not mitigated                                                                                                                            |
| A11 | The source's per-route-instance `route_nonce` is drawn from a CSPRNG, is never reused by that source, and its record of used nonces survives restarts — the whole `message_id` namespace rests on it (§2.1)                                     | **critical** — a reused nonce reproduces a route id, and with it a `message_id`, an ephemeral key and a `(key, nonce)` pair. The blast radius is every message on the reused route | §2.1; §10.1's counter rules; mission `0858b`                                                                                                                                                    |
| A12 | The source's durable counter **high-water mark** survives restarts, so a counter rewind after a restore from backup is detected (§10.1)                                                                                                         | **critical** — an undetected rewind repeats a `message_id` and a `(key, nonce)` pair. The blast radius is every message emitted after the rewind                                   | §10.1; mission `0858b`                                                                                                                                                                          |
| A13 | The DRS route-selection inputs of §8 are **not** derivable by an outsider who knows the source's and the destination's identities — otherwise the relay set is computable by anyone, and the route leaks even though its contents do not (§2.3) | **high** — a passive observer who knows both identities derives the route and unlinks the source from the destination. The blast radius is every message on every affected route   | §2.3; §8. This revision does not specify the DRS input set, so the assumption cannot be discharged here                                                                                         |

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

| Property                                  | Reproducible from the stated inputs? | Rule                                                                                                                                                                                                                                                             |
| ----------------------------------------- | ------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The route id                              | yes                                  | a pure function of the route's preimage (§2.1) **and of the source's `route_nonce`**, so it is deterministic per (source, route instance) and is **not** a function of the route alone (§2.1)                                                                    |
| The layered route root                    | yes                                  | a pure function of the ordered hop leaves (§2.6)                                                                                                                                                                                                                 |
| The inclusion paths                       | yes                                  | a pure function of the hop count and the leaf index (§2.6)                                                                                                                                                                                                       |
| The session keys, the nonces, the MAC key | yes, given the shared secrets        | a pure function of the shared secret and the labelled info (§4.1, §4.2)                                                                                                                                                                                          |
| The wire format                           | yes                                  | fixed offsets and lengths (§2.7)                                                                                                                                                                                                                                 |
| The ephemeral private keys                | **yes, given the source's secret**   | they are **deterministic** functions of the source's secret, the route id and the `message_id` (§3.1 step 2a), so they are reproducible by the source and by anyone who holds the source's secret; what makes them fresh per message is the `message_id` (§10.1) |
| The `message_id`                          | **yes, given the source's counter**  | it is a pure function of the route id and the source's durable per-route counter (§10.1)                                                                                                                                                                         |
| The cover traffic                         | **no**                               | it is jitter by design (§6). "Deterministic?" here means _reproducible from the stated inputs_: the cover traffic is deliberately not reproducible, and the two rows above are reproducible only by a party that holds the stated secret                         |

Two nodes holding the same envelope and the same inputs reach the same verdict: every check is
a comparison, a set membership or a derivation, and none of them reads a clock. **No
verification step consults the relay's clock** — expiry is a property of the route's epoch
(§10.1), not of a timestamp, and the freshness mark is compared against the witness, not
against a clock. **The relay's replay cache's eviction is a separate matter and does read a
clock**: §10.2 evicts entries whose age exceeds the replay window, and then the oldest
remaining ones, so two relays holding the same envelopes can reach different cache states.
The _verdicts_ on the envelope agree; the _cached state_ need not.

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
| The route's epoch has passed — **a source-side and mission-side check only** (§2.1, §10.1)                           | `RouteExpired { route_id, epoch }`         | source   | — (the source refuses to construct) | `orr/error.rs`, §10.1  |
| The hop count the source would use is not the route's                                                                | `InvalidRouteCount { expected, actual }`   | source   | — (the source refuses to construct) | `orr/error.rs`         |
| The envelope's `hop_count` is outside 1 to 8                                                                         | the relay DROPS it                         | relay    | nothing beyond the drop             | §3.4, §2.7.1           |
| Every transport for the next hop has failed                                                                          | `TransportFallbackExhausted { hop_index }` | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The cover traffic could not be produced                                                                              | `CoverTrafficGenerationFailed { reason }`  | relay    | nothing beyond the drop             | `orr/error.rs`         |
| The envelope's domain is outside the mission's anonymity set                                                         | `DomainIsolationViolation { .. }`          | relay    | nothing beyond the drop             | `orr/error.rs`, §7     |
| A key-lifetime invariant was violated (a session, MAC or destination key survived its scope)                         | `ForwardSecrecyViolation { detail }`       | node     | — (a local invariant)               | `orr/error.rs`         |
| The envelope would exceed the carrier ceiling                                                                        | the source DROPS it                        | source   | nothing — it is never emitted       | §2.7.7                 |
| The protocol version is not one this node speaks                                                                     | the relay DROPS it                         | relay    | nothing beyond the drop             | §2.7.1, §Compatibility |
| The `message_id` would collide within the route                                                                      | the source REFUSES to emit                 | source   | — (nothing is emitted)              | §10.1                  |
| The source's counter store was rewound below its high-water mark                                                     | the source REFUSES to emit                 | source   | — (nothing is emitted)              | §10.1                  |
| The header's `message_id` is not the digest of its `route_id` and `freshness_witness`                                | the relay DROPS it                         | relay    | nothing beyond the drop             | §3.2 step 6a, §10.1    |
| The route-commitment inclusion does not verify (the recomputed root differs from the header's)                       | the relay DROPS it                         | relay    | nothing beyond the drop             | §2.6, §3.2 step 14     |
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
1.4.0**. The shipped code does not implement the corrected protocol (§Key Files to Modify
says so, and the review record says so), so the defense answer distinguishes what the
SPECIFICATION provides from what the CODE currently provides.

| Question                             | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | The peers that hold a name and not a key: a source that knows a destination's gateway id but not its key material; a destination that receives a payload no relay can read; and a network operator whose relays learn nothing about the payload's contents. The beneficiaries are exactly the parties the protocol's isolation rules name.                                                                                                                                                                                                                                                                        |
| **What does it cost them?**          | One AEAD per hop per message purpose, one X25519 agreement per hop, one keyed MAC per hop, and a durable counter write per message at the source.                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| **What do they gain if successful?** | Against a relay: the payload — unless the relay is the exit, which can substitute a well-formed destination layer of its own and thus replace the payload without reading it (§3.3). Against an observer: the payload's contents, the route beyond the next hop, and the destination's key material. Against the source: nothing — the source chose the route. The defenses that make those gains unavailable are the per-purpose nonces (§4.2), the per-hop MAC over the whole inner payload (§3.1 step 2k), the destination layer as the innermost layer (§2.7.1), and the fresh per-message ephemerals (§3.1). |
| **What's our defense?**              | The corrected construction: one AEAD per purpose with domain-separated nonces and no shared (key, nonce); fresh per-message ephemeral keys that are not derivable from public data; a route id that binds the ordered hop list; a Merkle-bound route root with specified verification; a destination layer that gives the payload confidentiality against the relays but **no source                                                                                                                                                                                                                              |

      authentication** — any holder of the destination's static public key can mint one, and
      the exit relay can therefore substitute the payload (§2.7.4, §3.1 step 1, §3.3); a durable per-route message-id uniqueness rule with a relay-side freshness witness; a separated MAC key compared in constant time; and explicit bounds on hops, payload and state. **In the CODE today: none of these is implemented** — and the live defects are **five**, not the four the round-2 review counted (corrected in v1.4.0, after the round-5 crypto lens checked the shipped derivations field by field): |

1. **One nonce for two purposes** in one layer — the instruction block and the payload blob share a `(key, nonce)`.
2. **No `message_id` in the session-key derivation** (`derive_hop_session_key`, `crates/octo-network/src/orr/session.rs`).
3. **No `message_id` in the nonce derivation** (`derive_hop_nonce`, the same file) — so the `(key, nonce)` pair is **identical for every message on a route**, not merely shared between two purposes inside one message. The round-2 C1 row described only the within-message variant; this is the cross-message variant and it is at least as severe.
4. **Unkeyed BLAKE3 hop MAC** over the session key, compared with a non-constant-time `!=` (`compute_hop_mac`, the same file).
5. **The ephemeral private key derived from the public `route_id`** (`derive_ephemeral_private`, `crates/octo-network/src/orr/onion.rs`).

All five are live in `crates/octo-network/src/orr/`, and the round-7 review found three
more that the enumeration had missed — the **most severe of them is the AAD omission**: 6. **No AAD at all.** Every AEAD call in the shipped code passes an **empty** AAD
(`crates/octo-network/src/orr/onion.rs`, the calls at `construct_onion` and `peel_layer`).
The RFC's AAD binds the hop index, the route id, the message id and the purpose into every
ciphertext; the shipped code binds **none** of them, so the ciphertexts are malleable across
hops and across messages in a way the specification forbids. 7. **No destination layer.** The shipped code encrypts the **bare payload** — there is no
`DestinationLayer` descriptor, no `dest_key`, no `dest_ephemeral_public` on the wire — so
the exit relay recovers the plaintext directly. The specification's destination layer is
entirely absent, and with it the exit relay's isolation. 8. **The hop MAC preimage lacks the fields the specification requires.** The shipped MAC
covers neither the outer header's `layered_route_root` and `hop_count` nor the payload
blob, which is the omission the specification calls exploitable.
So the live defects are **eight**, not the five the round-6 count gave — and the count has
grown once already, when round 5 found the cross-message variant of C1 that the round-2
count had missed. The enumeration is a floor, not a count. |
| **What's the residual risk?** | The destination layer gives no forward secrecy against the destination's own static key (§3.3). The cleartext header leaks per-route volume, the route length and the existence of a destination layer (§Security Considerations → Traffic Analysis). The route commitment is a self-consistency check, not an authentication of the route (§2.6). The destination layer is a static-key agreement: the destination contributes no per-message entropy. The only contributory element is the mandatory all-zero shared-secret rejection (§3.3), which rejects the degenerate small-order points and nothing more — it is not contributory behaviour in the sense of the destination influencing the session key. **And the hop agreement has no forward secrecy at all against a relay's key compromise** (§3.3), which the v1.3.x text claimed otherwise. And until mission `0858b` lands, the code implements none of the corrected protocol, so the onion **MUST NOT** be advertised as providing relay-resistant confidentiality. |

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

| Attack            | Impact   | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ----------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Key compromise    | High     | **Stated, not mitigated.** The hop agreement is **ephemeral-static**, so an adversary with a **relay's** static private key recomputes that relay's past and future hop layers from the cleartext `ephemeral_public_key` in the hop record. There is **no forward secrecy against a relay's key compromise**, and none at the destination (§3.3 Key Freshness). The mitigation is an ephemeral–ephemeral hop agreement, which this revision does not implement (§Future Work) |
| Replay attack     | High     | **Partly mitigated.** Durable per-route `message_id` uniqueness (§10.1) plus the relay's freshness high-water mark and replay cache (§10.2). The relay's state is **evictable**, so an **authenticated** flood — one valid envelope per distinct route id — can flush the marks and the cache, and the destination's own duplicate rejection is bounded and evictable too, so under memory pressure it is **probabilistic, not absolute** (§10.2)                             |
| MAC forgery       | Critical | BLAKE3-**keyed** MAC under a key separated from the AEAD key, compared in constant time (§3.1 step 2k, §4.1)                                                                                                                                                                                                                                                                                                                                                                  |
| Decryption oracle | Critical | Authenticated encryption (ChaCha20-Poly1305)                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Small-order point | High     | All-zero shared-secret rejection on every agreement (§3.1, §3.2, §3.3)                                                                                                                                                                                                                                                                                                                                                                                                        |
| Nonce reuse       | Critical | One nonce per purpose, distinct info strings, and a fresh `message_id` per message (§4.2, §10.1)                                                                                                                                                                                                                                                                                                                                                                              |

### Traffic Analysis

| Attack                                     | Impact | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------ | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Timing correlation                         | High   | Cover traffic + jitter                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Size analysis                              | Medium | **Stated, not mitigated.** The envelope's length is `320 + 370 × hop_count + payload` (§2.7.5), so the **hop count and the payload length are public** to every relay and to a passive observer. Cover traffic hides the _presence_ of real traffic, but nothing in this RFC pads the envelope to a fixed size, and the fixed-size padding the v1.1.x text claimed does not exist. §2.3 states the route length as public                                                                                                                                                                                                                                                                                                                              |
| Volume analysis                            | Medium | Proportional cover traffic                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Intersection attack                        | Medium | Mission-scoped anonymity sets                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Per-route message volume                   | Medium | **Stated, not mitigated.** The `message_id` is in the cleartext header, so any observer can count a source's messages per route. The relay's hop index is in the cleartext hop record, so the route length is public too (§2.3). The route commitment does not hide either                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Destination identification from the header | Medium | **Stated, not mitigated.** `dest_ephemeral_public` is in the cleartext header (§2.7.1) and is visible to every relay and to a passive observer. A relay cannot derive `dest_key` from it — that needs the destination's static private key — so it cannot identify the destination by computation, but it learns that a destination layer exists. The **exit** relay learns the destination's gateway id outright, because it must forward to it; §2.7.1 states this and this revision does not mitigate it                                                                                                                                                                                                                                            |
| Outer-header tampering                     | Medium | **Denial of service, not forgery — for a keyless network attacker.** The hop MAC covers the header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`; the two remaining header fields — the `route_nonce` and the `dest_ephemeral_public` — are not covered. Rewriting a covered field makes the hop MAC fail, and rewriting an uncovered one makes the AEAD fail, so the envelope is dropped. **The exception is the exit hop**, which holds `mac_key[exit]` and the destination's static public key: it can re-MAC a substituted blob and rewrite `dest_ephemeral_public` freely, so it **can** produce an accepted envelope — see the destination layer's limits in §3.3 and the payload-substitution row below |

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

| Round                                                   | Date       | Artifacts                                                                                                                                                                         | Findings                                                                                                                                                                                                   |
| ------------------------------------------------------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rounds 1–4                                              | 2026-05-27 | `docs/reviews/rfc-0858-adversarial-review-final.md`, `docs/reviews/code-review-r1-ocrypt-dps-pce.md`, `docs/reviews/code-review-r1-mon-drs-dom-orr-porelay.md`                    | 35 findings, reported as "fixed"                                                                                                                                                                           |
| Round 2 (layered onion)                                 | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r2-crypto.md`, `docs/reviews/orr-layered-onion-review-r2-routing.md`, `docs/reviews/rfc-0858-conformance-and-acceptance-review-r2.md`      | 67 raw findings across three lenses, **57 distinct** after de-duplication                                                                                                                                  |
| Round 3 (spec completeness, gap and acceptance, crypto) | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r3-consistency.md`, `docs/reviews/orr-layered-onion-review-r3-gap-and-acceptance.md`, `docs/reviews/orr-layered-onion-review-r3-crypto.md` | **64 findings** across three lenses: consistency 19 (1C/5H/9M/4L), gap and acceptance 34 (4C/10H/16M/4L), crypto 11 (2C/5H/3M/1L) — **7 CRITICAL, 20 HIGH, 28 MEDIUM, 9 LOW**                              |
| Round 4 (bounded verification of v1.3.1)                | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r4-verification.md`                                                                                                                        | **5 findings**: 1 HIGH, 3 MEDIUM, 1 LOW — five bounded checks over the wire-format arithmetic, the instruction layout, the destination layer and the published vectors                                     |
| Round 5 (full re-derivation of v1.3.2)                  | 2026-11-21 | this section                                                                                                                                                                      | The re-derivation that produced v1.3.2: it rebuilt every vector from the text with an independent implementation and found **four structural defects** that round 4's bounded checks could not reach       |
| Round 5 (two independent lenses over v1.3.2)            | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r5-wire-and-layering.md`, `docs/reviews/orr-layered-onion-review-r5-crypto.md`                                                             | **36 findings** — wire 16 (1C/7H/5M/3L), crypto 20 (2C/4H/7M/7L): **3 CRITICAL, 11 HIGH, 12 MEDIUM, 10 LOW**. The three CRITICALs were claims the document made about itself                               |
| Round 6 (two independent lenses over v1.4.0)            | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r6-wire-and-layering.md`, `docs/reviews/orr-layered-onion-review-r6-crypto.md`                                                             | **43 findings** — wire 22 (2C/4H/7M/9L), crypto 21 (0C/5H/9M/9L): **2 CRITICAL, 9 HIGH, 16 MEDIUM, 18 LOW**. The two CRITICALs were stale restatements of the v1.3.x text                                  |
| Round 7 (two independent lenses over v1.4.1)            | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r7-wire-and-layering.md`                                                                                                                   | **10 findings** — wire 10 (0C/2H/4M/4L): **0 CRITICAL, 2 HIGH, 4 MEDIUM, 4 LOW**. The count halves from round 6, and the two HIGHs are both places where a procedure restated a specification incompletely |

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

| ID  | Finding                                                                                                                                                                                                                          | Closed in this revision?                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C1  | One `(key, nonce)` encrypts both the payload fragment and the next-hop instructions in every layer, so ChaCha20-Poly1305 reuses the keystream and the Poly1305 key; the reviewer recovered the payload prefix at the entry relay | **Yes, in the spec** — §3.1 Encryption Construction, §4.2 Nonce Construction, Test Vector 4. **Not closed in code.** Round 3 adds: the separation holds only if `message_id` never repeats, which v1.2.0 left unenforced — now §10.1. **Round 5 lifts the caveat**: the `message_id` namespace is now sound, because the route id binds a per-source, per-route-instance `route_nonce` (§2.1) so the message id cannot repeat, and §10.1's construction is the only one                                                                                                                                                                                                                                                                            |
| C2  | The per-hop ephemeral private key is derived from the **public** route id, so any observer recomputes every hop's key; there is no forward secrecy                                                                               | **Partly, in the spec — corrected in v1.4.0.** The **observer** half is closed: the ephemeral private key is derived from the secret `source_onion_secret`, and §3.3 states that public values are bound as context only and are never sufficient. The **forward-secrecy** half was **never closed**: the hop agreement is ephemeral-**static**, so an adversary with a relay's static private key recomputes that relay's past and future hop layers from the cleartext `ephemeral_public_key` in the hop record. v1.3.x claimed otherwise in four places; v1.4.0 corrects §3.3, §Design Goals G2, §Security Considerations and this row, and records the remedy — an ephemeral–ephemeral hop agreement — in §Future Work. **Not closed in code** |
| C3  | The route id does not commit to the middle hops, so two routes share derived keys and nonces                                                                                                                                     | **Yes, in the spec** — §2.1 OnionRoute, §2.6 Route Commitment, Test Vector 1. **Not closed in code**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| C4  | The exit relay recovers the plaintext payload (no destination layer), and the RFC's own canonical KDF is dead code while a second, different KDF is shipped                                                                      | **Partly, in the spec.** The destination layer is now specified **and openable** — v1.2.0 specified a layer the destination could not open, because `dest_ephemeral_public` was never transmitted; §2.7.1 and §3.1 step 1b fix that. **Not closed in code**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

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

### Round 5 — the two independent lenses over v1.3.2, and what v1.4.0 closes

Round 5 ran **two independent lenses** over v1.3.2, in parallel and without sight of each
other's work: a **wire-format and layering** lens and a **cryptographic soundness** lens.
The two lenses returned **36 findings between them — 3 CRITICAL, 11 HIGH, 12 MEDIUM,
10 LOW** (wire: 16 — 1C/7H/5M/3L; crypto: 20 — 2C/4H/7M/7L). v1.4.0 closes all of them.

**What the round confirmed, before it found anything.** The wire lens rebuilt **every**
published value from the text with an independent implementation and **every vector
reproduced** — the route id, the three hop leaves, the Merkle paths, the route commitment,
the diversity digest, the three hop key sets, the destination layer, the three hop records,
the three payload blobs, the outer header and the envelope length. The v1.3.2 rewrite was
arithmetically sound. The crypto lens confirmed, separately, that the C1 separation (one
nonce per purpose) holds, that the MAC key is separated from the AEAD key, and that the
all-zero shared-secret check is present on both sides of every agreement.

**The three CRITICALs.**

| Finding                                                                                                                                                                          | What it was                                                                                                                                                                                                                       | What v1.4.0 does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ONION-R5-CRYPTO-1` — the relay's long-term key compromises every past session; the claimed forward secrecy is false                                                             | The hop agreement is **ephemeral-static**, and X25519 is symmetric, so `shared = X25519(relay_private, ephemeral_public)` with the ephemeral public key **in the cleartext hop record**. §3.3 claimed the opposite in four places | **The claim is withdrawn, not re-argued.** §3.3 is retitled and now states exactly what the construction provides (per-message key freshness, observer confidentiality, per-hop isolation) and exactly what it does not (no forward secrecy against a relay's key, against the source's secret, or at the destination). §Design Goals G2, §Security Considerations, the C2 closure row and the §Rationale are corrected to match, and the remedy — an ephemeral–ephemeral hop agreement — is recorded as F9 in §Future Work |
| `ONION-R5-CRYPTO-2` — the `message_id` namespace is the `route_id`, which is a pure function of public, repeating inputs; a repeated route id reproduces the `(key, nonce)` pair | §10.1's own rule — "the counter restarts at 0 for the new `route_id`" — re-created the nonce reuse that Test Vector 4 exists to refute, the moment a source rotated back to a route it had used                                   | The route id preimage binds a **per-source, per-route-instance `route_nonce`** (§2.1), so a route id is never reused by its source, the counter restart is safe, and §10.1's property 4 says so                                                                                                                                                                                                                                                                                                                             |
| `ONION-R5-WIRE-1` — §3.2's peel procedure had no exit case                                                                                                                       | Step 15 required the decrypted plaintext to be "a whole hop record plus a well-formed blob" — which is **false at the exit**, where the plaintext is the destination layer and there is no next record at all                     | Step 15 now has the two cases spelled out (relay hop and exit hop), step 16 gives the two outgoing wire forms (`outer_header ‖ next record ‖ next blob` and `outer_header ‖ destination layer`), and the exit prose that pointed at the wrong step is corrected                                                                                                                                                                                                                                                             |

**The eleven HIGHs.**

| Finding                                                                                                                               | Closed by                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ONION-R5-CRYPTO-3` — two sources on the same route annihilate each other's traffic                                                   | The route id now binds the source's `route_nonce` (§2.1), so two sources have different route ids, different `message_id` namespaces and different relay marks (and the relay's mark key is therefore per source)                                                                                     |
| `ONION-R5-CRYPTO-4` — the relay's replay state can be flushed by an **authenticated** flood                                           | §10.2 now states the attack, its cost (one envelope per distinct route id, one per distinct message), and the honest consequence: the destination's duplicate rejection is **probabilistic, not absolute**, under memory pressure                                                                     |
| `ONION-R5-CRYPTO-5` — the CSPRNG "permitted alternative" was unimplementable and forbidden by the RFC's own verifier rule             | The alternative is **removed** (§10.1): there is one construction, it supplies the freshness witness directly, and the recomputation rule is a **normative MUST in §10.1** rather than a sentence in the vectors                                                                                      |
| `ONION-R5-CRYPTO-6` / `ONION-R5-WIRE-7` — the knowledge tables said the route length was secret while the wire format publishes it    | §2.3 now states the route length as **public for every relay class** — the entry relay's "does not know" list no longer contains it, and the `hop_count` field is named in all three relay rows                                                                                                       |
| `ONION-R5-WIRE-2` — the exit prose pointed at the wrong step                                                                          | "Steps 1–11" became "steps 1–15", and "what it recovers in step 10" became "in step 15"                                                                                                                                                                                                               |
| `ONION-R5-WIRE-3` — the exit's outgoing wire form was undefined                                                                       | Step 16 now states it: `outer_header ‖ destination layer`                                                                                                                                                                                                                                             |
| `ONION-R5-WIRE-4` — §10.2 required a second replay mechanism over `(envelope_id, payload_hash)`, fields the onion does not contain    | The paragraph is removed and replaced with the statement that there is **no** inner envelope and no inner-layer replay check, and that the onion's replay defence is exactly the two mechanisms §10.2 defines                                                                                         |
| `ONION-R5-WIRE-5` — §10 defined the `message_id` as the DOT envelope identifier, contradicting §10.1                                  | §10 now defines the `message_id` as the one construction of §10.1 and says explicitly that it is **not** the RFC-0850 envelope identifier                                                                                                                                                             |
| `ONION-R5-WIRE-6` — the vectors' "a verifier MUST recompute the message id" rule sat in the vectors and forbade the alternative       | The rule moved into §10.1 as a normative MUST, and the alternative it forbade is gone (§10.1)                                                                                                                                                                                                         |
| `ONION-R5-WIRE-8` — the wire version was not bumped although the wire changed                                                         | `protocol_version` moves to `0x0104`, and §Compatibility gains a **v1.4.0 Wire Incompatibility and Migration** entry that lists the three wire changes (the header's offset 132, the route id preimage, the layering and the MAC preimage)                                                            |
| `ONION-R5-CRYPTO-7` — the header's unprotected `hop_count` and `layered_route_root` let an attacker void the relay's commitment check | Both fields are now in the hop MAC's preimage (§3.1 step 2k), which makes the **route-commitment check** meaningful again. It does not make header tampering harmless in general: the `dest_ephemeral_public` is still uncovered, and the exit hop can re-MAC — see §3.3 and §Security Considerations |

**The twelve MEDIUMs and ten LOWs** are closed in the same revision: the payload blob's
length delimiter in the preimage (`CRYPTO-19`) and the two new preimage fields
(`CRYPTO-7`); the AAD length (`CRYPTO-14`, `WIRE-9`); the `CoverEnvelope` struct
(`WIRE-16`); the cover traffic's identifier namespace (`CRYPTO-12`); the epoch that no relay
can check (`CRYPTO-11`); the relay's replay-cache lookup as an unauthenticated oracle
(`CRYPTO-13`); the two rules for advancing the high-water mark (`CRYPTO-17`); the
zeroization of a value whose erasure carries no weight (`CRYPTO-18`); the zeroization
bullet's replacement (`CRYPTO-18`); the residual-risk cell's contributory-behaviour claim
(`CRYPTO-9`); the code-defect enumeration — **five** live defects, not four (`CRYPTO-20`); the
assumption A2 (`CRYPTO-16`, `WIRE-10`); the size-analysis row's padding claim (`CRYPTO-8`,
`WIRE-12`); the work bound, which understated the payload blob by the size of the nested
records it carries (`WIRE-13`); the §Error Handling hop-count rows (`WIRE-15`); the two
cross-references (`WIRE-14`); and the "the four round-2 CRITICALs" undercount (`CRYPTO-20`).

**What the round-5 findings have in common.** Three of the CRITICALs were not arithmetic
errors; they were **claims the document made about itself**. The forward-secrecy claim, the
`message_id` uniqueness claim and the "header tampering cannot cause an envelope to be
accepted" claim were each stated as properties of the construction, and the construction did
not have them. The v1.3.x closure table marked the corresponding findings "**Yes, in the
spec**". The lesson the table now records is the one the whole review has been teaching
since round 2: **a closure claim is a claim about the code and the text, and the text must be
re-derived, not read.** Every closure in this revision is accompanied by a value that
reproduces from the text, produced by an implementation written against the text and nothing
else.

### Round 6 — two independent lenses over v1.4.0

Round 6 ran **two independent lenses** over v1.4.0, in parallel and without sight of each
other's work: a **wire-format and layering** lens (22 findings — 2C/4H/7M/9L) and a
**cryptographic soundness** lens (21 findings — 0C/5H/9M/9L). **43 findings between them:
2 CRITICAL, 9 HIGH, 16 MEDIUM, 18 LOW.** v1.4.1 closes all of them.

**What the round confirmed first, by execution rather than by reading.** Both lenses rebuilt
the vectors independently and **every value reproduces byte-for-byte** under the v1.4.0
preimage: the route id (with the nonce), the three hop leaves, all six inclusion-path slots,
the route commitment, the diversity digest, the three message ids, both published hop key
sets, the destination key material, all three hop MACs, the destination descriptor and layer,
the three instruction blocks, the three hop records, the three payload blobs, the 172-byte
outer header, the replay key, both halves of Vector 4's XOR demonstration, and Vector 12's
roots and paths at hop counts 5 and 6. The crypto lens separately **executed** the
forward-secrecy withdrawal and confirmed it is true as withdrawn: `X25519(relay_static_priv,
cleartext_ephemeral_public)` reproduces the published `shared_secret` at hops 0 and 2 — the
agreement is ephemeral-static, exactly as §3.3 now says.

**The two CRITICALs were both stale restatements of the v1.3.x text**, and both would have
left the document asserting two things at once:

- `ONION-R6-WIRE-1` — §10.2 still said the hop MAC covered only `route_id`, `message_id`
  and `freshness_witness`, and that "the other header fields are not covered". v1.4.0 had
  put `layered_route_root` and `hop_count` into the preimage precisely to close the attack in
  which an attacker rewrites them and voids the relay's route-commitment check. The stale
  paragraph asserted that the exploit was still open, and the round-5 closure row asserted
  that it was closed. **Both were true only because the paragraph had not been updated.**
- `ONION-R6-WIRE-2` — §3.2 step 10, the procedure a relay actually follows, still
  enumerated only part of the preimage. A peer following it literally would have computed a
  different MAC and **dropped every honest envelope**. The defect was in the procedure, not
  in the specification: §3.1 step 2k was right.

**The round's other lessons.**

- **The v1.3.x text survives in places nobody re-reads.** The summary, the threat model's
  relay-key row, the threat coverage table's forward-secrecy row, the design goals G1 and G4,
  the Tor comparison in the compatibility section, implementation phase 4.4 and the `zeroize`
  dependency's rationale all
  still asserted a forward secrecy the revision had withdrawn. A reviewer that checked only
  the sections the previous round touched would have missed every one of them.
- **The v1.4.0 amendment introduced two of its own defects.** §6.1's cover-traffic rule
  required the cover `message_id` to use "its own salt and label", which §10.1's
  recomputation rule makes **unacceptable** — every conforming peer would have rejected every
  cover envelope. And the Common inputs block published the pre-`route_nonce` `message_id`
  while every vector used the new one, so the document published **two** message ids for one
  route. Both are v1.4.0's own, and both are what the round found.
- **A closure claim needs a call site.** §10.1's "a verifier MUST recompute the message id"
  was a MUST with no procedure attached to it. v1.4.1 gives it one: §3.2 step 6a, and the
  destination's own steps.

### Round 7 — two independent lenses over v1.4.1

Round 7 ran **two independent lenses** over v1.4.1: a **wire-format and layering** lens
(10 findings — 0C/2H/4M/4L) and a **cryptographic soundness** lens (20 findings —
1C/8H/8M/3L). **30 findings between them: 1 CRITICAL, 10 HIGH, 12 MEDIUM, 7 LOW.** v1.4.2
closes all of them.

**What the round confirmed by execution.** The wire lens rebuilt **every** published value
from the text with an independent implementation and **every value reproduced byte-for-byte**
— the route id with the nonce, the hop leaves, all six path slots, the commitment, the
diversity digest, the message ids, both published hop key sets, the destination material, the
descriptor and layer, all three records, blobs and instruction ciphertexts, both hop MACs,
the outer header, the replay key and the envelope length. The crypto lens separately
**built a proof of concept**: it minted a destination layer of its own, substituted it for
the source's, and the destination **accepted** it — "destination ACCEPTED payload =
ATTACKER PAYLOAD".

**The CRITICAL — the exit relay can replace the payload.** The destination layer is keyed
by the destination's **static** key and the **source's** ephemeral. The destination's static
**public** key is public, so **anyone** who holds it can mint a layer the destination will
open. The exit relay holds it, holds `mac_key[exit]`, assembles the final wire form
`outer_header || destination layer`, and can rewrite the header's `dest_ephemeral_public`
because the hop MAC does not cover it. It can therefore substitute the payload wholesale and
**every check the destination performs passes**.

The construction's real property is: the destination layer gives the payload
**confidentiality against the relays** and **no authenticity at all**. §3.3 now states that
in those words, §2.3, the roles table, §Security Considerations, §Threat coverage and
§Adversary Analysis have been corrected to match, the destination's replay set is recorded
as writable by an unauthenticated party, and the remedy — a **source-authentication key** in
the destination layer, which is a descriptor format change and therefore a wire change — is
F11 in §Future Work.

**The other CRITICAL-shaped finding the round surfaced by consequence.** Once the exit can
mint a layer, the claim that "header tampering cannot cause an envelope to be accepted" is
false **for the exit hop** and true only for a keyless network attacker. The round-7 crypto
lens found that claim surviving in three places, including a closure row this document
itself had written in round 5. It is corrected in all three.

**What else round 7 found.**

- **The `transport_vector_root` encoding was deferred, and that is an interop failure, not a
  degraded check.** The field is an input to `hop_leaf`, and therefore to the route root,
  and therefore to the route id, and therefore to **every derived key**. Two conforming
  implementations that computed it differently would derive different keys and drop every
  envelope at the first hop. v1.4.2 pins the encoding here, byte for byte, and names the
  divergence from RFC-0856 §5.3's route-level Merkle root — the two values share a name and
  are not the same object.
- **`hop_count = 1` broke §2.3's invariant.** At one hop the single relay is simultaneously
  the entry and the exit, so it holds the source's transport peer address **and** the
  destination. The minimum is now **2**, in the header's range, in §3.4's bounds and in
  §2.7.7's carrier arithmetic.
- **Deterministic route selection is itself an unlinkability cost**, and no section said so.
  If the DRS inputs are derivable by any node, the relay set for a (source, destination,
  epoch) triple is computable by anyone who knows the two identities. v1.4.2 records the
  cost in §2.3, in the threat model and as assumption A13 — and states plainly that this
  revision does not specify the DRS input set, so the assumption cannot be discharged here.
- **The relay's mark is now keyed by (`route_id`, `hop_index`)**, because nothing forbids a
  route from naming the same gateway twice and one relay would otherwise hold two marks for
  one route.
- **A retransmission is not a retry.** The witness is the counter, so a resend carries the
  same witness and is rejected exactly as the original was; a source that wants to resend
  MUST allocate a new counter, a new `message_id` and a new key set.
- **The route nonce's "auditable" claim was vacuous** — three of the route id's preimage
  fields are neither on the wire nor published, so nobody can recompute the route id from the
  header. The claim is deleted; the nonce exists only to make the route id unique per
  (source, route instance).
- **The live code defects are eight, not five.** The round-7 crypto lens found three more in
  the shipped tree: **no AAD at all** (every AEAD call passes an empty AAD), **no destination
  layer** (the code encrypts the bare payload), and the hop MAC preimage missing the fields
  the specification requires. The AAD omission is the most severe of the eight and was
  named nowhere.

### Threat coverage

The "Verification" column below states what exists today. "Specified" means the requirement
exists in this RFC (v1.3.0) and no test exercises it yet; "Not implemented" means there is
neither a requirement nor a test.

| Threat                       | Impact   | Mitigation                                                                                                                                                                                                                                                   | Verification (as of v1.4.0)                                                                                          |
| ---------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------- |
| Global passive adversary     | Critical | **Stated, not mitigated.** A global passive adversary sees every envelope and every route id; §Threat Model says ORR does not protect against it. Cover traffic hides the presence of real traffic, not the route structure                                  | Specified; no test exists                                                                                            |
| Entry relay compromise       | High     | Does not know destination                                                                                                                                                                                                                                    | Specified in §3.2 Decryption at Each Relay; no test exists                                                           |
| Exit relay compromise        | High     | Does not learn the payload's **contents**, but **can substitute the payload** — the destination layer carries no source authentication, so the exit can mint a layer the destination accepts (§3.3, the destination layer's limits)                          | Specified (destination layer); **not implemented**                                                                   |
| Route poisoning              | High     | DRS determinism + the destination's own policy                                                                                                                                                                                                               | Specified in §2.6 Route Commitment and §8; **not implemented**; the commitment is a consistency check, not a defence |
| Cover traffic fingerprinting | Medium   | Indistinguishable format                                                                                                                                                                                                                                     | Not implemented                                                                                                      |
| Timing correlation           | High     | Jitter + cover traffic                                                                                                                                                                                                                                       | Not implemented                                                                                                      |
| Sybil relay majority         | Critical | Trust scoring + diversity                                                                                                                                                                                                                                    | Not implemented                                                                                                      |
| Replay of old routes         | High     | Source-side `message_id` uniqueness + the relay's replay window                                                                                                                                                                                              | Specified in §10.1 and §10.2; **not implemented**                                                                    |
| MAC forgery                  | Critical | BLAKE3-keyed MAC under a separated key                                                                                                                                                                                                                       | Specified in §3.1 step 2k and §4.1; **not implemented**                                                              |
| Forward secrecy violation    | High     | **Stated, not mitigated.** The protocol has no forward secrecy against a relay's key compromise, so there is no invariant to violate: §3.3 Key Freshness states the property the construction does and does not have, and §Future Work F9 records the remedy | Specified in §3.3 Key Freshness; **not implemented**                                                                 |
| Nonce reuse across purposes  | Critical | One nonce per purpose, distinct info strings                                                                                                                                                                                                                 | Specified in §4.2 Nonce Construction; **not implemented**                                                            |
| Nonce reuse across messages  | Critical | Durable per-route `message_id` counter                                                                                                                                                                                                                       | Specified in §10.1; **not implemented**                                                                              |
| Small-order shared secret    | High     | All-zero shared-secret rejection                                                                                                                                                                                                                             | Specified in §3.1, §3.2, §3.3; **not implemented**                                                                   |
| Envelope tampering           | Medium   | AEAD integrity, hop MAC, header cross-checks                                                                                                                                                                                                                 | Specified; a tampered header is denial of service, not forgery                                                       |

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
- Forward secrecy — **not**: Tor's per-circuit ephemerals are erased, and the onion's
  ephemeral-**static** agreement is not (see §3.3 Key Freshness)
- Multi-hop routing (like Tor circuits)

Differences: multi-transport (Tor is TCP-only), deterministic route selection (Tor uses path selection algorithms), mission-scoped domains (Tor has no concept).

### v1.4.0 Wire Incompatibility and Migration

**Added in v1.4.0.** v1.3.x onions and v1.4.0 onions are **not** interchangeable, for three
reasons, and the onion's protocol version moves to `0x0104`:

1. **The outer header's offset 132 now carries the `route_nonce`** (§2.1, §2.7.1) instead of
   the route-level `transport_vector_root`, which no participant could check and which no
   participant used. The **width** is unchanged, so the header is still 172 bytes and every
   size formula in §2.7.7 and §3.4 is unchanged; the **contents** changed.
2. **The route id's preimage now binds the `route_nonce`** (§2.1). A v1.3.x peer that
   recomputes a route id from public inputs will compute a **different** value, and a v1.4.0
   envelope's route id is not reproducible by a v1.3.x implementation. Because the route id is
   an input to every key derivation, a v1.3.x peer cannot derive any key of a v1.4.0 envelope.
3. **The layering model changed in v1.3.2 and the hop MAC's preimage changed in v1.4.0**: each
   hop's record is nested inside the previous hop's payload blob (§2.7.5, §3.1 step 2j), and
   the hop MAC covers the payload blob as received, tag included, together with the outer
   header's `layered_route_root` and `hop_count` and a 4-byte length delimiter (§3.1 step
   2k). A v1.3.x peer parses a v1.4.0 envelope into the wrong structures, and a v1.3.2 peer
   computes a different MAC for the same envelope.

A v1.3.x peer therefore rejects a v1.4.0 envelope at the version gate, and a v1.4.0 peer
rejects a v1.3.x envelope at the version gate. There is no on-the-wire negotiation and no
mixed-route mode: a route is either v1.3.x or v1.4.0 from end to end, and a source MUST NOT
mix the two on one route. Because the route id is derived from the route's construction and
the source's `route_nonce` (§2.1), a source that changes version draws a new route nonce, so
the route id and therefore every key on the route change with it; there is no way to run a
v1.3.x route through a v1.4.0 relay.

### v1.3.0 Wire Incompatibility and Migration

**Revised in v1.3.0.** v1.2.0 onions and v1.3.0 onions are **not** interchangeable. The
onion's protocol version is a `u16` at **offset 96** of the outer header (§2.7.1,
§2.7.6). That revision's value was `0x0103`; the current value is `0x0104` (§2.7.6). A peer
MUST read it before any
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

**Revised through v1.4.1.** The vectors below are **byte-exact**: every value is the exact
byte string a conforming implementation MUST produce, computed with the HKDF-BLAKE3
instantiation of §Key Derivation Function. `hop_index` and `epoch` are big-endian. The
vectors were last rebuilt by an independent implementation written against the text alone,
and every value below reproduces from the text.

**What changed between v1.3.1 and v1.4.1, and why.** The reader who wants the current values
needs this list only to understand why they differ from an earlier copy of this document.

- **The `message_id` is no longer a free input.** v1.3.1 published the literal `BB x 32` as
  the `message_id` of Vectors 1 to 10 while §10.1 defines a `message_id` as the BLAKE3 digest
  of the route id and the per-route counter. The two are incompatible: `BB x 32` is not the
  message id of **any** counter on this route, so the `(message_id, freshness_witness)` pair
  the outer header carries was **unreachable** — no conforming source could emit it. The
  vectors use the **derived** message id of counter 0 (Vector 11) with
  `freshness_witness = 0`, so the pair is exactly the one a conforming source emits for its
  first message on this route.
- **The route id binds the source's `route_nonce`.** Since v1.4.0 the route id preimage ends
  with a 32-byte nonce the source draws per route instance (§2.1), so the route id is
  unique per (source, route instance) and the message id namespace that hangs off it is
  sound. **Every value below that depends on the route id changed with it**: the message id,
  every hop's session key, MAC key and nonce, the destination key and nonce, the hop MACs,
  the instruction blocks' ciphertexts, the hop records, the payload blobs, the outer header
  and the envelope.
- **Vector 4 is stated at the exit hop.** v1.3.1's Vector 4 encrypted a bare 24-byte payload
  at hop 0 and called the result "hop 0's layer". That was not a layer of the onion described
  by §2.7.5: §2.7.5 nests each hop's **record** inside the next hop's ciphertext, so hop 0's
  payload plaintext is `record[1] || blob[1]`, not the payload. Vector 4 is stated at the
  **exit hop**, where the payload plaintext is exactly the destination layer (Vector 10) and
  the demonstration is byte-exact without inventing a chain.
- **Vector 4's instruction block is 96 bytes.** v1.3.1 published a block with a 30-byte
  reserved region where §2.7.3 specifies 26, and labelled it "128 bytes". The block is now
  the same 96-byte block as Vector 8.
- **The hop MAC's preimage covers more than it did.** v1.3.1's `hop_mac` reproduced only when
  the 8-byte `freshness_witness` was **left out** of the §3.1 step 2k preimage — and the
  witness is not optional, because §10.2's replay defence depends on it. Since v1.4.0 the
  preimage also covers the outer header's `layered_route_root` and `hop_count` and a 4-byte
  length delimiter for the payload blob (§3.1 step 2k), and every published `hop_mac` is
  computed over the whole of it.
- **Vector 9's hop record, Vector 10's destination layer and Vector 1's negative half were
  recomputed**, for the reasons above.

Everything else — the hop leaves, the Merkle shapes and paths, the route commitment, the
diversity digest, the `route_nonce` and the message-id derivation itself — is a function of
the route's public inputs and the counter, and does not depend on the `message_id`.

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
route_nonce             = 7e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c8
                         (the source's per-route-instance nonce; §2.1)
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
message_id       = 3c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e5
freshness_witness = 0            (8 bytes, big-endian: 0000000000000000)
```

`message_id` is the §10.1 derivation for **counter 0** on this route
(`BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter(u64 BE))`, Vector 11), and
`freshness_witness` is that same counter. A conforming source emitting its first message on
this route therefore puts exactly these two values on the wire, and every vector below is
the envelope that source would emit.

The `route_id` these vectors use is the one of **this** source's route instance: §2.1 binds
a per-source, per-route-instance `route_nonce` into the route id preimage, so the route id is
**not** a function of the route alone. Two sources that select the same relay list have
different route ids, and a source that re-selects a route it has used before has a
different route id again — which is what makes the counter restart of §10.1 safe.

### Vector 1 — route id binds the ordered hop list

```text
hop_leaf[0]           = 92a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c81
hop_leaf[1]           = 9d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f00056
hop_leaf[2]           = 9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e48239
layered_route_root    = adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878
route_id              = 73482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b4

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
route_id              = 674f529ebe2b9b6839205e79a0a1c960d0f5151937c5edf375914732538f805f
```

The route id MUST differ from the one above. A route id that ignores the middle hops is the
defect this vector exists to pin down.

### Vector 2 — hop 0 key material (one KDF family, separated nonces)

```text
ephemeral_private     = 16267334ba77c50c8dd1a016f117d85e3aa2a0239071c64ee390c8c8620c52c5
ephemeral_public      = 2b094a379238f7a56a92edc420f2136088348844c19493d593fe61362037bd33
shared_secret         = 7df22a1daee7bbbc212b3e82cac219b786be11d634967d7944453809234aae29
session_key           = 10803c6d48c52284bac32470d628be10b06559ca3a28be9fc5acd57712ce1f19
nonce_payload         = 77a8f9811320eb40dd0c2664
nonce_instructions    = ff6555ac0d9ca88b4bf2db7a
mac_key               = ee729e88c2acf60246547eeeed95c99385a28a1f5cf2acab9205169700f0c1bb
aad_payload           = 6f63727970743a6f6e696f6e3a76323a616164000073482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e500
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a616164000073482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e501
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
ephemeral_private     = 51471a60b0121e5a5017af4ce6c8754052215c5510d3bff48eec477cf8dd2370
ephemeral_public      = 82a62c50ae85838f630642f6d2dd09e2ba64ddb13d7bdfbd1e8a7d95570b602c
shared_secret         = c9db27eb40eaf07e5e9508788056f7f2bbe9ee656e0027d29cd7892cece8514b
session_key           = dbb1ece5c4d3af46695be9c58aaf3351f899ce8b174db08ce63b82dc1705ce15
nonce_payload         = 87ce650f73cf82ebcd353ae4
nonce_instructions    = c7295d4f8ed757cf91378700
mac_key               = 9577597cdf589bf712e4426a864bf4def735b7cffc527bfc405e7387e0118f04
aad_payload           = 6f63727970743a6f6e696f6e3a76323a616164000273482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e500
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a616164000273482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e501
```

`nonce_payload` and `nonce_instructions` at hop 2 differ from hop 0's, and `session_key` at
hop 2 differs from hop 0's: the hop index is in the derivation's info string, so two hops
never share a key or a nonce.

### Vector 3 — destination layer

```text
destination_static_public = 0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20
dest_ephemeral_private   = 45fbd1c54b596fb8dc2f33fd35fe76236c516bebbb1efd8d0024ed7e5544a454
dest_ephemeral_public    = 97835168b4c206bf319c83565b803e32a02de75f2c680862a010b7f885cfe507
dest_shared_secret       = 233bb324a6745195d09ec663a35d36ea880133f7faa8e7d20e29989f13c89f77
dest_key                 = 3de744d18506abddf5bc12576be6806c0e23100506bcff8e3aab53d37578dace
nonce_destination        = 30dcf52622bbd9266f570692
aad_destination          = 6f63727970743a6f6e696f6e3a76323a616164ffff73482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e502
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
corrected_ct_payload     = 9ef6b41e5738da306f6ee160531244caddf8b1064b655318a38bd855974471dc6ba695fdef54518b4ab497515f9b43f7d93279cc3bae84386dc3007141db0fe136fcb7d4dd6c51d2e3d0067ef1942ad8a5aafaed86a16b0c4a835427ea1281fad505f5b4fb3773d87dacb2267f020433a2b948ae19b782150555d3a1e572648bfb751fd3f793b03f23cd85a144d51c4f2fa57f930d9d45ec5633f670060269c446770cef3dcce147a0395899be2e0083e5ac5b20da2cbf8de2188f01
                           (188 bytes = 172-byte ciphertext + 16-byte tag)
corrected_ct_instructions = 78ade8086ba3b282d6b57da1427f394021c23c1bd3608fc500ac8c126fdc14e062493c31d1d13442f3ef24f69ad6569e604a7057925d701ee21bdeeca4e77d07739ab86bf7a93d1c5c04fff11c9ffc4ec32b47cd856f8a9cc9d34d36fe97fa4b3f028cf41405269ff422b2b0dec8125d
                           (112 bytes = 96-byte ciphertext + 16-byte tag)
encrypted_next_hop       = 78ade8086ba3b282d6b57da1427f394021c23c1bd3608fc500ac8c126fdc14e062493c31d1d13442f3ef24f69ad6569e604a7057925d701ee21bdeeca4e77d07739ab86bf7a93d1c5c04fff11c9ffc4ec32b47cd856f8a9cc9d34d36fe97fa4b3f028cf41405269ff422b2b0dec8125d00000000000000000000000000000000
                           (128 bytes — the on-wire field of §2.7.3: ciphertext,
                           tag and 16 zero padding bytes)

corrected_ct_payload[0..24] XOR corrected_ct_instructions[0..24]
                        = e65b5c163c9b68b2b9db9cc1116d7d8afc3a8d1d9805dcdd
destination layer[0..24] XOR instructions plaintext[0..24]
                        = 0a2f0298dd6d3e5cf03577675beba4cc50778eb689a75e27
```

The two values are **different**: the keystreams are not shared.

**The hop MAC** (BLAKE3-keyed, §3.1 step 2k; the PREIMAGE covers the header's `route_id`,
`message_id` and `freshness_witness`, the hop record's cleartext fields, this hop's payload
blob as received — ciphertext **and** tag — and the whole 128-byte `encrypted_next_hop`
field):

```text
hop_mac = fe5695aa061b774e5fc3809ea89c852eeed2c5cf338fae73205a640ba622c570
```

**Legacy construction (v1.1.0) — one nonce for both plaintexts.** The legacy derivation is
pinned here so that the negative half is executable:

```text
legacy_nonce = HKDF-BLAKE3(salt="ocrypt:nonce:v1", ikm=session_key,
                            info="ocrypt:nonce:v1" || hop_index(u16 BE), length=12)
             = b58615c063304b94a627c55e
legacy_ct_payload     = 541503185395ff98d1a4ef4198be5749a3b5bf1198c233d7d3487cf4358a1a5ef371054f146dca8f97cf05c9d7133a0bd7873d947d05cb863b6f370e0c10749b387df827f3cd8e675dbe0318e202dddd7bc396d313100fb66c06bf5eefc5801d67c8d7f08775927b1bf866affbd12a6d36f9e049946eb7c0af200be152c49bbac47291b2e71f21c6e0b7eeaefc94db325b37d7943ca754469a811aedfd786dcfc6a4c197a20efa6542048a419982615b4a4ef1153656f9342a10d3b6
                        (188 bytes; empty AAD)
legacy_ct_instructions = 5e3a01808ef8c1c421919826c355f385f3c231a711656df01ee25b222c2ee4453aab3bed2ab5500b93552df48eb791ef0a6c4c66bcc84ba3b8919e7162a63d56a707080cbf43eb5db1a3c15af5174437a6f1e8d1ba8a3de8907761c028b4ec4483aa4d46c0e9589eac91819ac80ea7bf
                        (112 bytes; empty AAD)

legacy_ct_payload[0..24] XOR legacy_ct_instructions[0..24]
                      = 0a2f0298dd6d3e5cf03577675beba4cc50778eb689a75e27
destination layer[0..24] XOR instructions plaintext[0..24]
                      = 0a2f0298dd6d3e5cf03577675beba4cc50778eb689a75e27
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
replay_key = 4afe99728c88e1ac905044d19faa42a62d6d0d96cc24679aff8072a8c81a851a
```

computed over `route_id`, `message_id` and `hop_index = 0` as specified in
§10.2 What a relay keeps, and when it checks.

### Vector 7 — the outer header on the wire (172 bytes)

The outer header of the common route, serialized as §2.7.1 prescribes:

```text
outer_header = 73482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e5adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e8780104000397835168b4c206bf319c83565b803e32a02de75f2c680862a010b7f885cfe5077e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c80000000000000000
```

which decodes as:

```text
73482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b4   route_id
3c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e5   message_id
adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878   layered_route_root
0104                                   protocol_version = 0x0104 (v1.4.0)
0003                                   hop_count = 3
97835168b4c206bf319c83565b803e32a02de75f2c680862a010b7f885cfe507   dest_ephemeral_public
7e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c8   route_nonce (the source's per-route-instance nonce, §2.1)
0000000000000000                       freshness_witness = 0 (the per-route counter)
```

The header is **172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8. There is no
`route_commitment` field: the commitment does not travel on the wire (§2.6 Route
Commitment, §2.7.1). There is no `transport_vector_root` field either: the route-level
transport binding is not on the wire, because no single hop can check it (§2.7.1).

The `message_id` and the `freshness_witness` in this header are **the pair a conforming
source emits for counter 0 of this route** (Vector 11): the message id is the §10.1
digest and the witness is the counter itself. §10.1 makes the recomputation a normative
MUST on a verifier: a verifier MUST recompute the message id from the header's `route_id`
and `freshness_witness` and MUST reject a header whose `message_id` is not that digest.
There is exactly one construction for the message id (§10.1), so this rule has no
alternative to reject.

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
hop_record_0 = 00000202020202020202020202020202020202020202020202020202020202020202a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a12b094a379238f7a56a92edc420f2136088348844c19493d593fe61362037bd339d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f000567f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc0000000000000000000000000000000000000000000000000000000000000000dca96cf1cd30506f981e7de5850e929188e383bceba0c6a7e77580e1b324ec1854faa3fe0c67758174454a517cb3e4e7938e0fd67733798e9ba131e6175ebc83925d34f72deaa031326d7e59852005110c96cf22f92606a8ec2d376d3c492a50a292fb3551234172cbb553e9f3e1f81e00000000000000000000000000000000f417600f70ea6dbb5bd4247784f20aad68e663545c84076d5cba5e9c1ef3561c
```

The `hop_mac` in that record is

```text
hop_mac = f417600f70ea6dbb5bd4247784f20aad68e663545c84076d5cba5e9c1ef3561c
```

and it is computed over the preimage of §3.1 step 2k, whose last two fields are **hop 0's
payload blob as received** (928 bytes: the AEAD ciphertext of
`record[1] || blob[1]` followed by its 16-byte tag) and the 128-byte `encrypted_next_hop`
field. The blob is:

```text
blob_0 = 77f9ae596440e2663905f0803fe917d72b53005cef2e4687abddda79f45c0b6f15641de146797ff96f0804be969af0da522491246dcf4092ebd92cd6abffadb764bd5628e442231253ee18197eeb7ee7a21acba36f3f71c5554de47ec42114d8811b93349487aa48bfd19a66921aa5984381515c1ee993a04ea0207d8ec8b9020bf81bedec17d5830ee13a13949b50345bf3a7506d1c252fec18a7195c7fb4c7fedec674c393960bc3aacd6ca4d092c08778dabb3686637762a261db16ff5cc75fe2e6c386be0f61f2d95661b38bd17423291803fec9728b958f81475d05d2ad8f70ceec5b643c173f63845600f92e32680edf17f591a44019f9441f1c42eeae17de61e51e07b78e66191bb0e7aea39f50d4c484cc415b08760c132bd97c9aef47537e56d72be659225091aa6087b4de9e1491d1480e50270bbc0ae5a410ee9973ceed07f5ace7816b9e65768884c42264d7e47c66977c90fc0e4b4cc844cc65ec6883c76564db97a79fb6f9c1a23914286e209b138df8ce2acf0cdd6554d379a6dc9cf74847ce6cd611e956a2a9dc78a2bd80e7f0ed559e80a704ce57f0695eb53ecd93ad2a8d4c69d29f4d618b093e92ddc6836424bc2c8fd81bc9372d609ade6a1e73465716795730e94f1a4da3d4c009349632eb9bb1472cc5d4cccc89c2afba804f6aa4056dcae71a4b905f6bdce3161509125f6f70bce3896b01800d70b37b38f66749d9efc2603fd922822e6ee457f43f15133ff80a5fbabdd8aae83d23a9399b36ad9aa84c23af9b4d95b29e3994d1882edc1d74d76b0cdd35302f7caa51f288b004bfac4d7ed59fe7d34341f0930c62e6d8bda3eed47f938131485f8a9c734c16f36a8e7622f88f885a9d765bf3e6887cb84ffc5c6b352f7cbe22e98e551d6bc64caabac6ae998a6d5f65d735605428ddaa0237692a89dd0b602dc1d6fa8ebf009652958a9dc959fea613012057e5c24fbfec643fd17146ff48ed04d95952379492f28887f0249a203c058dc88eeb7d45d9d0bf0fb6e92ee3ed67c791ae3a5f9bb1cb44e6a236b0ba4f148adc7616c1d2d6364814476a5f1cc667f8e6bd1d01ba3243622c7f9a7969cb0350185922910353a0bca7e522d675fa77d95cef164def71943bd3ae5d42dcd8a751e33a98faeb4d0d7074d58a169d3f3569b8e90c7c0ddb8199fd2a3cf7d72357ad1e0a236138ba887d7c0ae6ae402a11005a7d259c91fc3db598309c0ca991bebeaef2bdcf7d5e9b6a111fb2efe79717fadb23151ebd7ffc3cf209f9dc2e4d92e35e038d81009c4a4c32761f03b62f84fb
```

The blobs of the other hops, for completeness:

```text
blob_1 = 01805143265a409ba214fba9b65deadcd9a873aa6f10c447ccb3030e875d6d3837745356441149b13c07d117bf76829d2f31936cc649ba51f0c271509ed6b21d3440fdcb081f896f37f6c9538f97d93520558a5350d63d97fc2b76bafbeb4cc1bd2c806f64e22d2178b003db2d3e57531efad4fd5031b8f6e245d58411d2ecac65697a2dd88f579f514495686b247503492d4edb1d0cccc10123925edcc23e9ebdc577903907fdf455904ecf976ff2dea132d8dbe2962cc89af59e9fc7f79b5ac207b4bf6b9f0a3f428655107599d3ca1c7eb97eb9cadb43d1bde9489769416963bedfa19fab7180fbbbdfe8f190135bcfa87808fdfc1214248f72f96c6920ba1f7c6a067c3892dc2bb89de91c2af09bb765e1272533ad3859e75cbd1e79697dbdd07e6b6737864fd97106420ed37435582e5b8e21a2cd3ffd5cca355b2253f2a54e6ed0529abd64d644cf2e033788884163f343188f4a2d2e65087cf04832f23ee2849909a918f992d2f03946b79b86cb22f9023e5e3fff6d4245d1973f581fb57b618c3321b00321a9198e0ace3b4934e0ce5ecff66c5ea23986e9eeea3d85d05e91d5a93fc311c3555d5008586e93e77108632b678385c79f1c0ed25e656059f6bce87a6b18196a6ac3cc3c0e1cca008f131601bd7675a7d1e8ae4593be5ced06fbf3451de2ed99f2807012caccacfcf425c9a7189615c6ab9f591ddf887676dfa80454ea4fd5c20fd2c72e85910db6bb96dd896d66e8890f2f8f7ab7e171b24545358a4eebeba5e59e228e30
blob_2 = 9ef6b41e5738da306f6ee160531244caddf8b1064b655318a38bd855974471dc6ba695fdef54518b4ab497515f9b43f7d93279cc3bae84386dc3007141db0fe136fcb7d4dd6c51d2e3d0067ef1942ad8a5aafaed86a16b0c4a835427ea1281fad505f5b4fb3773d87dacb2267f020433a2b948ae19b782150555d3a1e572648bfb751fd3f793b03f23cd85a144d51c4f2fa57f930d9d45ec5633f670060269c446770cef3dcce147a0395899be2e0083e5ac5b20da2cbf8de2188f01
```

and the other two hop records:

```text
hop_record_1 = 00010303030303030303030303030303030303030303030303030303030303030303a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a23a074b49e3988001a23c93c2d9c6aa904722b565bb22d0c82bd0df26074d744192a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c817f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc000000000000000000000000000000000000000000000000000000000000000074cccf059c81b737e29d97e023614fd3ec6c47f55a6c431c62cc358276800f5a0a681bfd39458c959262689d2341508b33a339d180ac6f140c1cb7e1e9fc053ff5f5d19bd8d22dd25ce4e70b769454c14016d1734c72956cf63fbaea53f92a84e3b9d0e660b18d518fd5176f9fcded5b0000000000000000000000000000000093ade183b402b0091e251ea8b08278cae89486ef50d9fad5e735b6717fd1aeec
hop_record_2 = 00020404040404040404040404040404040404040404040404040404040404040404a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a382a62c50ae85838f630642f6d2dd09e2ba64ddb13d7bdfbd1e8a7d95570b602c9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e4823989a5a0d4f3a45aa9c0735ddd7e3dc3959512f9e551743f2e92cd9d6f916fb955000000000000000000000000000000000000000000000000000000000000000078ade8086ba3b282d6b57da1427f394021c23c1bd3608fc500ac8c126fdc14e062493c31d1d13442f3ef24f69ad6569e604a7057925d701ee21bdeeca4e77d07739ab86bf7a93d1c5c04fff11c9ffc4ec32b47cd856f8a9cc9d34d36fe97fa4b3f028cf41405269ff422b2b0dec8125d00000000000000000000000000000000fe5695aa061b774e5fc3809ea89c852eeed2c5cf338fae73205a640ba622c570
```

The whole envelope is `outer_header || hop_record_0 || blob_0`, which is
**1454 bytes** — and `320 + 370 × 3 + 24 = 1454`, as §2.7.5 requires.

### Vector 10 — the destination descriptor and the destination layer

The destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4 — the route
id, the message id, the destination's ephemeral public key and the layered route root travel
inside it, and **no** hop descriptor and **no** inclusion path do:

```text
destination_descriptor = 73482da9313080d420f85b68dd917edc029dacb106302f03e06e35442e37c2b43c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e597835168b4c206bf319c83565b803e32a02de75f2c680862a010b7f885cfe507adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e8780000001800112233445566778899aabbccddeeff0102030405060708
                   (156 bytes = 132 + 24)
destination_layer_ciphertext = 0f2a079dd8683b59f53072625eeea1c955728bb38ca25b22c8af22d31ca1fb1ec9d9ed71ed0b4957d749fbee8a7778370e38a221121e53f6502d7aacbd659a1e4ca9f02d4e8c653aec1dc242171599eadd327e02a99a325efc71de9ec7716c5924377fc4feaec5d9327a04a502b2cd7d355d383c9c1eb59bd8f714bc319cbad8bc90f483988c79ed94d8a768bab54793979ca359ed30513a393fbbdc35c6e134232be6e74d20073b2dd0b7f2
                   (172 bytes = 156 + 16)
```

The destination opens it with `dest_key` and `nonce_destination` (Vector 3) and the AAD
`aad_destination`, and then checks the descriptor's `route_id`, `message_id`,
`dest_ephemeral_public` and `layered_route_root` against the outer header's copies.

### Vector 11 — message identifier generation

`message_id = BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter(u64 BE))`
(§10.1 Message identifier uniqueness), for the common route:

```text
counter = 0  message_id = 3c673464f388325bd75e8f2c6806d5fb6d3acad8a6976fd2253c95b3060ce4e5
counter = 1  message_id = 103118cf2adc5c088dcf5deac1cb077406f07fa236290384c359365d3212b4d7
counter = 2  message_id = eb5c3d7f8357745b93ce77243690d12c19fee92907ae5764ab73d8cc9f758f07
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

| Task | Description                                                                                                                                                                                | RFC Dependency |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------- |
| 4.1  | Integrate with DOT envelope transport                                                                                                                                                      | RFC-0850       |
| 4.2  | Integrate with DGP gossip propagation                                                                                                                                                      | RFC-0852       |
| 4.3  | Integrate with DOM onion-wrapped intents                                                                                                                                                   | RFC-0857       |
| 4.4  | Implement key destruction for the session, MAC and destination keys (§3.3 Key Freshness). **Not** forward-secrecy key destruction: the protocol has no forward secrecy to destroy keys for | —              |
| 4.5  | Implement Sybil resistance via trust scoring                                                                                                                                               | RFC-0860       |
| 4.6  | Write adversarial test suite                                                                                                                                                               | —              |
| 4.7  | Write performance benchmarks                                                                                                                                                               | —              |
| 4.8  | Write privacy audit test suite                                                                                                                                                             | —              |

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
| `crates/octo-network/src/orr/mod.rs`              | Module root: export the wire-format types and the version constant `0x0104`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/src/ocrypt/onion.rs`         | **Remove.** A dead, incompatible parallel onion implementation with zero call sites, using the forbidden `"ocrypt:onion:v1"` / `"ocrypt:onion:nonce:v1"` domains and a 32-byte nonce derivation. It is the source of the "two different protocols" finding                                                                                                                                                                                                                                                                                                                                                                                                        |
| `crates/octo-network/src/ocrypt/mod.rs`           | `hkdf_blake3`: replace the `assert!` panic path with a fallible return, and document the construction as BLAKE3 keyed extract-and-expand rather than RFC 5869 HKDF (§4.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `crates/octo-network/src/drs/mission_routing.rs`  | The duplicated `orr:hop_session:v1` session-key derivation must be replaced by the RFC's own family                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `crates/octo-network/Cargo.toml`                  | Dependency rationale comments for the Layer A primitives, and the `zeroize` dependency that §3.3 Key Freshness requires                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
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
- **F9: An ephemeral–ephemeral hop agreement, so that the protocol has forward secrecy**
  (added in v1.4.0, after the round-5 crypto lens established that the current
  **ephemeral-static** agreement provides **none** against a relay's key compromise —
  §3.3). The relay would contribute a per-message ephemeral key, published in the hop
  record, and the shared secret would be computed from the two ephemerals; the relay's
  long-term key would authenticate the relay's ephemeral rather than contribute to the
  secret. The weaker variant — a **per-epoch** relay ephemeral published in the gateway
  directory — yields "forward secrecy up to the relay's next epoch rotation". Either
  changes the hop record's layout and therefore the wire version, and either must come
  with its own adversarial review.
- **F11: Source authentication of the destination layer** (added in v1.4.2, after the round-7
  crypto lens established that the destination layer gives the payload confidentiality but
  **no authenticity at all** — §3.3). The exit relay holds the destination's static public
  key and `mac_key[exit]`, so it can mint a destination layer the destination accepts and
  substitute the payload wholesale. The remedy is to bind a **source-authentication key** to
  the destination layer: the source's identity public key, published in the gateway
  directory (RFC-0851), with a MAC or a signature over the descriptor that the destination
  verifies against a key it trusts. That changes the descriptor's format and therefore the
  wire version, and it needs its own adversarial review — in particular, a review of what
  the destination is allowed to accept when it has no prior relationship with the source.
- **F10: Envelope length hiding** (added in v1.4.0, with the correction of the §Security
  Considerations row that had claimed a padding mechanism this RFC never specified). The
  envelope's length is `320 + 370 × hop_count + payload` and is visible on the wire, so
  the payload length is public. A fixed-size envelope class — the payload rounded up to a
  bucket, with the padding inside the encrypted descriptor — would close it, at the cost of
  bandwidth.

## Rationale

### Why layered encryption instead of single-hop proxy?

Single-hop proxies provide no anonymity — the proxy sees both source and destination. Layered encryption ensures:

1. No single relay has full routing information
2. Compromise of one relay does not expose the other relays' layers
3. Per-message key freshness means a compromised relay cannot decrypt a message it did not
   handle — **but see §3.3: this revision provides no forward secrecy against a relay's
   long-term key compromise, and the goal as stated in v1.3.x was wrong**

### Why deterministic route construction?

Non-deterministic route selection would cause:

1. Different nodes construct different routes for the same request
2. Route verification becomes impossible
3. Proof-of-Relay cannot verify correct path traversal

DRS (RFC-0856) ensures all nodes derive identical routes from identical inputs. The
determinism is of the **hop list**, not of the route id: since v1.4.0 the route id binds a
per-source, per-route-instance `route_nonce` (§2.1), so two sources that derive the same hop
list have different route ids — which is what keeps their `message_id` namespaces and their
relay-side replay state apart. Route _verification_ (§2.6) and Proof-of-Relay (RFC-0860)
verify the hop list and the Merkle root, neither of which depends on the route id.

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
| 1.3.0   | 2026-11-20 | Round 3 adversarial review, **spec-completeness half** (three lenses: consistency 19 findings, gap and acceptance 34 findings, crypto 11 findings — **64 findings**, 7 CRITICAL / 20 HIGH / 28 MEDIUM / 9 LOW). **§2.7 Wire Format (new)** — the single normative definition of the on-wire envelope: the 172-byte outer header (route id, message id, layered route root, the protocol version at offset 96, hop count, the destination layer's ephemeral public key at offset 100, the route-level transport vector root, and the freshness witness at offset 164), the 354-byte hop record (with `encrypted_payload_fragment` deleted and `encrypted_next_hop` fixed at 128 bytes), the 96-byte next-hop instruction block with its byte-by-byte layout — the layout the shipped code builds and parses — with the reserved-region rule and the rule for the 16 bytes after the AEAD tag, the `DestinationLayer` descriptor the destination actually receives, the nested-layer assembly, the envelope size arithmetic (`320 + 370 × hop_count + payload`), the carrier-ceiling bound `MAX_PLAINTEXT` with the source's drop-never-truncate-never-fragment rule and the relay's oversize drop, and the onion's own `protocol_version` field with its version gate (§2.1, §2.2, §2.3, §2.6, §3.1, §3.2, §3.4, §10 now refer to it instead of describing it again). **§2.6 Route Commitment** — the tree rule corrected to odd-level duplication with a sibling and direction rule and the depth formula given for every permitted hop count, the diversity score width pinned to 8 bytes big-endian, and the commitment's worth stated plainly: a consistency check, not a defence against route poisoning. **§10.1 Message identifier uniqueness (new)** — an enforceable mechanism (a durable per-route monotonic counter, or a persistent used-set), with refusal rather than re-derivation on a suspected collision, the counter put on the wire as the header's `freshness_witness`, and its relation to the relay's replay window and to the destination's own duplicate rejection. **§10.2** — the replay check and the replay-key insert are steps 6 and 11 of the §3.2 procedure, the hop index is the relay's own record's index, and a **per-route freshness high-water mark** lets the relay reject a replay without depending on an evictable per-message cache (with the cost of that choice — no tolerance of reordering — stated). **§3.1/§3.2/§3.3** — the hop MAC's preimage is byte-exact and covers the hop record's cleartext fields, the payload ciphertext and the whole encrypted-next-hop field (so the inclusion path is authenticated); the MAC comparison is a constant-time MUST and the shipped unkeyed form is declared non-conformant; the all-zero shared-secret check is required; the destination's lack of forward secrecy against its own static key is stated. **§3.1 step 1** — the destination layer is openable: `dest_ephemeral_public` is on the wire, the destination layer's plaintext is the `DestinationLayer` descriptor — which carries no hop descriptor and no inclusion path — and the exit relay forwards the header with it. **§4.1** — the HKDF claim corrected: the construction is BLAKE3 keyed extract-and-expand, not RFC 5869 HKDF, with what that does and does not provide stated, the RFC-0853 divergence named as an obligation, and the shipped panic path recorded as unreachable from the onion path. **§Compatibility** — the version gate now keys off a field that exists, and the v1.2.0 → v1.3.0 wire changes and migration are listed. **§Test Vectors** — every vector recomputed with an independent implementation written against the text alone; Vector 4's legacy half and Vector 5's diversity digest corrected (the diversity digest needed the **text** fixed, not the bytes: a 4-byte reading of the same scores gives `6a5e6f9a…`); Vectors 7–10 added for the outer header, the instruction block, the hop record and the destination descriptor; Vector 11 for the message id derivation; Vector 12 for the Merkle shape at hop counts 5 and 6. **§Key Files to Modify** — rewritten against the real tree. **§Adversarial Review** — the round-3 record with the three lenses and their finding counts, an honest statement of which earlier findings are closed in code and which are not, the 29-versus-35 and 67-versus-57 counts reconciled, a per-finding closure table, and the explicit record that round 3 found **two** of round 2's "closed in the specification only" constructions still unusable — the `message_id` mechanism and the destination layer. **§Security Considerations** — the `message_id` and hop-index leaks, the destination-layer's ephemeral key in the cleartext header, and header tampering as denial of service rather than forgery. Status remains **Draft**. |
| 1.3.1   | 2026-11-20 | **The six mandatory BLUEPRINT template sections are added**: §Roles and Authorities with the Role/Authority Coverage Table (the knowledge each role may and may not hold), §Implicit Assumptions Audit (ten entries with their blast radius and closure), §Lifecycle Requirements (the route, message and replay-state transitions), §Determinism Requirements (what is deterministic, what is not, and the RFC-0008 class reconciliation), §Error Handling (every failure on the peel path, who acts, and what the peer learns) and §Adversary Analysis (the 5-Question test, separating what the SPECIFICATION provides from what the CODE provides). This closes ONION-R3-CONS-13 and ONION-R3-GAP-27, the last two specification-level findings of round 3.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.3.2   | 2026-11-21 | **Round 4 verification and the round-5 full re-derivation.** **§3.1 step 2j/2k/2l — the layering model now agrees with §2.7.5.** The v1.3.1 text defined every layer's plaintext as `destination_payload`, set the next layer to the previous ciphertext, and named a field `encrypted_payload[i]` that the hop record of §2.7.2 does not contain — under which the hop records of hops 1 to `hop_count - 1` were never transmitted. v1.3.2 states the nesting of §2.7.5: a hop's payload plaintext is the destination layer at the exit and the next hop's record concatenated with the next hop's payload blob everywhere else, the source builds inside out, and the hop MAC covers the payload blob **as received, tag included** (§3.2 steps 10 and 15 aligned). **§10.2 — the freshness high-water mark is absent, not zero**, for a route the relay has not accepted an envelope for; otherwise the rule `witness <= mark` would have dropped the first message on every route, because that message carries witness 0 (§3.2 step 6a aligned). **§2.1, §3.1 step 2a and §3.3 — one formulation of the public-value rule**: a public value MAY be bound into a derivation as context, but the derivation's input keying material MUST be secret, and public values are never sufficient. **§4.1 — the salt truncation is stated**: the salt is truncated to 32 bytes and the info string is not, which matters for the two labels longer than 32 bytes (`ocrypt:onion:v2:nonce:instructions`, 34 bytes, and `ocrypt:onion:v2:nonce:destination`, 33 bytes); their salt column is marked accordingly. **§Test Vectors — rebuilt from the text with an independent implementation.** The vectors now use the **derived** counter-0 message id (`9ca45e7e…`) and witness 0, so the published `(message_id, freshness_witness)` pair is the one a conforming source emits (v1.3.1's `BB x 32` was unreachable); Vector 4 is restated at the **exit** hop, where the payload plaintext is exactly the destination layer, and its instruction block is the 96-byte block of §2.7.3 (v1.3.1's was 98 bytes and labelled 128); the published `hop_mac` values are recomputed **with** the freshness witness in the preimage (v1.3.1's reproduced only without it); Vector 2b publishes the exit hop's key material; Vector 1 publishes all three inclusion paths; Vector 9 publishes all three hop records and all three payload blobs, and the envelope length is shown to be `320 + 370 x 3 + 24 = 1454`. **§Adversarial Review** — the round-4 record (five findings, all closed) and the round-5 record (four structural defects the bounded pass could not reach), and the observation that the round-4 and round-5 defects share one root cause: a document that states a property in prose and publishes a value that does not satisfy it is not self-verifying. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.4.0   | 2026-11-21 | **Round 5 — two independent lenses over v1.3.2 (wire and layering; cryptographic soundness): 36 findings, 3 CRITICAL / 11 HIGH / 12 MEDIUM / 10 LOW, all closed here.** **§2.1 — the route id binds a per-source, per-route-instance `route_nonce`** (32 bytes, CSPRNG, never reused by its source), so a route id is unique per (source, route instance): the counter restart of §10.1 is safe, two sources on the same relay list never collide, and the route id stays recomputable by anyone who knows the route's public inputs. The route id is therefore **no longer** a deterministic function of the route, and §8's DRS determinism is about the hop list, not the route id. **§2.7.1 — the outer header's offset 132 now carries the `route_nonce`** instead of the route-level `transport_vector_root`, which no participant could check and none used; the header stays 172 bytes and every size formula is unchanged. **§2.7.6 and §Compatibility — `protocol_version` moves to `0x0104`**, with a new v1.4.0 wire-incompatibility and migration entry naming the three wire changes. **§3.1 step 2k — the hop MAC's preimage now covers `layered_route_root` and `hop_count`**, which closes the attack in which an attacker rewrote those two cleartext fields and voided the relay's route-commitment check, and carries a **4-byte length delimiter** for the payload blob. **§3.2 — the peel procedure has an exit case**: step 15 distinguishes a relay hop (the next record and the next blob) from the exit hop (the destination layer and nothing else), step 16 gives the two outgoing wire forms, and the exit prose no longer points at the wrong step. **§3.3 — the forward-secrecy claim is withdrawn rather than re-argued.** The hop agreement is **ephemeral-static**, so an adversary with a relay's static private key recovers that relay's past and future hop layers from the cleartext `ephemeral_public_key`. The section is retitled and now states what the construction provides (per-message key freshness, observer confidentiality, per-hop isolation) and what it does not; §Design Goals G2, §Security Considerations, §Rationale and the C2 closure row are corrected to match, and the ephemeral–ephemeral remedy is F9 in §Future Work. **§10.1 — the CSPRNG alternative is removed**, so there is one construction of the `message_id`; the recomputation rule becomes a normative MUST in §10.1 rather than a sentence in §Test Vectors; and the counter's restart is safe because the route id cannot repeat. **§10.2 — the replay defence is stated honestly**: the eviction bounds are flushable by an **authenticated** flood, the attack and its cost are named, and the destination's duplicate rejection is described as **probabilistic, not absolute** under memory pressure; the inner-layer `(envelope_id, payload_hash)` check is removed, because the onion has no inner envelope; and the cache lookup's unauthenticated oracle is stated. **§2.3 — the route length is public for every relay class**; the entry relay's "does not know" list no longer claims otherwise. **§3.4 — the work bound is corrected** to 68290 bytes for the payload blob. **§4.1 — the AAD length is 86.** **§10.2 — the freshness mark's key is the route id, which is now per source.** **§Adversarial Review** — the round-5 record with both lenses' counts, the three CRITICALs, the eleven HIGHs, and the observation that three of the CRITICALs were claims the document made about itself rather than arithmetic errors. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.4.1   | 2026-11-21 | **Round 6 — two independent lenses over v1.4.0 (wire and layering; cryptographic soundness): 43 findings, 2 CRITICAL / 9 HIGH / 16 MEDIUM / 18 LOW, all closed here.** **§10.2 and §Security Considerations — the header-coverage statement is corrected**: the hop MAC covers the header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`, so only the `route_nonce` and the `dest_ephemeral_public` are outside its coverage — v1.3.x's statement, which named four fields, was the v1.3.x text and asserted the exact exploit v1.4.0 closed. **§3.2 step 10 — the hop MAC's preimage is enumerated in full**, in procedure order, because the v1.4.0 text restated only part of it and a peer following the procedure literally would have computed a different MAC and dropped every honest envelope. **§3.2 step 6 gains a third part — the MESSAGE-ID CHECK**: a peer recomputes the `message_id` from the header's `route_id` and `freshness_witness` and drops the envelope if they differ. The binding between the two values is now in the procedure, not only in §10.1, and the destination performs it too. **§3.2 step 15 — the exit's length check is corrected**: the exit can check that the destination layer is at least 148 bytes, and cannot check the exact length, because the payload length is a field of the descriptor the exit cannot open; the destination checks it. **§3.2 step 3 and step 15 — the relay's checks are stated precisely**: the relay reads the whole fixed header but uses only five of its fields; the relay hop's blob length is the remainder of the plaintext. **§3.2 step 11 — the ordering of the mark advance is stated**: the mark is advanced before the commitment and layer checks, and the cost falls only on the sending source, because the route id is bound to one source's route instance. **§Test Vectors — the two stale values are corrected**: the Common inputs' `message_id` was the pre-`route_nonce` value and Vector 1's negative half published the pre-`route_nonce` route id; both are now the values the v1.4.0 preimage produces, and every other vector reproduces byte-for-byte under an independent re-derivation. **§6.1 — the cover traffic's namespace is corrected**: a cover envelope is an ordinary envelope and its `message_id` is the §10.1 digest of its own route id and counter, so the separation comes from the cover route's own `route_nonce`, not from a second digest — the earlier requirement of "its own salt and label" would have made every conforming peer reject every cover envelope. **§10.1 — a counter rewind MUST be detected**: the source keeps a durable high-water mark of the counter and refuses to emit on a route whose restored counter is below it; the counter store's bound and pruning rule are stated. **The claims are corrected where they were still the v1.3.x text**: the summary, the threat model's relay-key row, the threat coverage table's forward-secrecy row, the design goals G1 and G4, the global-passive-adversary row, the route-id row of the determinism requirements, the Tor comparison in the compatibility section, implementation phase 4.4, and the `zeroize` dependency's rationale. **§2.1's `OnionRoute` struct gains the `route_nonce` field**, the §Implicit Assumptions Audit gains A11 and A12 for the nonce and the counter mark, §Error Handling gains the rows for the counter rewind, the message-id mismatch and the commitment failure, and the stale `§2.7.3` cross-reference and the two stale `in v1.3.0` sentences are corrected. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.4.2   | 2026-11-21 | **Round 7 — two independent lenses over v1.4.1 (wire and layering; cryptographic soundness): 30 findings, 1 CRITICAL / 10 HIGH / 12 MEDIUM / 7 LOW, all closed here.** **The CRITICAL: the exit relay can replace the payload.** The destination layer is keyed by the destination's static key and the source's ephemeral, so anyone holding the destination's static public key can mint a layer the destination opens; the exit relay holds it, holds `mac_key[exit]`, assembles the final wire form and can rewrite the header's `dest_ephemeral_public` because the hop MAC does not cover it. The round-7 lens demonstrated it with a proof of concept. The construction's real property — **confidentiality against the relays, no authenticity at all** — is now stated in §3.3, and §2.3, the roles table, §Security Considerations, §Threat coverage and §Adversary Analysis are corrected to match; the destination's replay set is recorded as writable by an unauthenticated party; the remedy is F11 in §Future Work. **The exit hop is excepted from the 'header tampering cannot produce an accepted envelope' claim**, which survives in three places — including a closure row this document wrote itself in round 5 — and is corrected in all three. **The `transport_vector_root` encoding is pinned here, byte for byte**, with the divergence from RFC-0856 §5.3's route-level Merkle root named: the two share a name and are not the same object, and leaving the encoding undefined was an interoperability failure, not a degraded check. **The minimum `hop_count` is 2**, because at one hop the single relay is both entry and exit and holds the source's transport peer address and the destination; the header's range, §3.4's bounds and §2.7.7's carrier arithmetic follow. **Deterministic route selection is recorded as an unlinkability cost** in §2.3, in the threat model and as assumption A13. **The relay's mark is keyed by (`route_id`, `hop_index`)**, and a retransmission is stated to be a replay rather than a retry — a source that resends must allocate a new counter, a new `message_id` and a new key set. **§6.3's cover-traffic requirements are rewritten** to the three properties the document delivers, with timing, size distribution and route construction listed as not delivered. **The `route_nonce`'s vacuous 'auditable' claim is deleted**, its MUST is made absolute, the determinism table's column is renamed and its rows answered consistently, and the clock claim is qualified by the replay cache's age-based eviction. **The live code defects are eight, not five**: no AAD at all, no destination layer, and the missing MAC preimage fields join the five already enumerated. **The wire lens's findings are closed too**: the MAC preimage's enumeration now includes the domain label, §3.1 step 0c uses §10.1's `message_id` construction, the replay section's step references follow the procedure's new third part, the review ledger gains the missing rounds, the assumptions are numbered in order, and the route expiry error is scoped to the source, the only party that can know the epoch. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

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
