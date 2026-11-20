---
title: "RFC-0858: Onion Relay Routing (ORR)"
status: Draft
version: 1.2.0
created: 2026-05-25
updated: 2026-11-20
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
  MUST NOT be used as the only input to any key derivation (§3 Layered Encryption Protocol).

#### 2.2 OnionHop

Each hop in the onion carries encrypted routing instructions:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct OnionHop {
    /// Hop index in the route (0 = entry, hop_count-1 = exit)
    hop_index: u16,
    /// Relay gateway identifier
    relay_gateway: [u8; 32],
    /// Merkle root of remaining route's transport vectors (per RFC-0856 §5.3)
    /// For onion hops, this is the root of transport vectors from this hop to the exit,
    /// known only to the source. Each relay verifies its own transport vector is included.
    transport_vector_root: [u8; 32],
    /// Encrypted next-hop instructions (only decryptable by this relay)
    /// 128 bytes = 96 bytes plaintext instructions + 16 bytes Poly1305 MAC tag + 16 bytes padding
    encrypted_next_hop: [u8; 128],
    /// Encrypted payload fragment (peeled at this hop)
    encrypted_payload_fragment: Vec<u8>,
    /// Hop-level MAC for integrity
    hop_mac: [u8; 32],
    /// Ephemeral public key for this hop's key derivation
    ephemeral_public_key: [u8; 32],
    /// Merkle inclusion path for this hop's leaf in the layered route root.
    /// Added in v1.2.0: fixed 3 slots of 32 bytes, zero-padded; the number of
    /// significant slots is ceil(log2(hop_count)) and is derived from the
    /// public hop_count. Used by the relay to verify the route commitment
    /// (§2.6 Route Commitment) before forwarding.
    inclusion_path: [u8; 96],
}
```

#### 2.3 Relay Knowledge Isolation

Each relay class has strictly bounded knowledge:

| Relay Type   | Knows                                | Does NOT Know                               |
| ------------ | ------------------------------------ | ------------------------------------------- |
| Entry Relay  | Source identity, next hop            | Destination, payload, route length          |
| Middle Relay | Previous hop, next hop               | Source, destination, payload, position      |
| Exit Relay   | Previous hop, destination gateway id | Source, payload, payload origin, full route |
| Destination  | Payload content                      | Source (if anonymous), route                |

**Invariant:** No relay possesses both source and destination information simultaneously.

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
- If a level holds an odd number of nodes, the **last node is duplicated** so that every level
  is a power of two. The duplication is part of the tree shape and MUST be applied identically
  by every party.
- An internal node is `BLAKE3-256(left || right)`.
- The root is the single node of the final level. For `hop_count == 1` the root is the leaf
  itself.
- The tree is **order-sensitive**: the leaf order is the route order.

Commitment computation:

```text
relay_hash      = BLAKE3-256(hop_leaf[0] || hop_leaf[1] || ... || hop_leaf[hop_count-1])
transport_hash  = BLAKE3-256(tvr[0] || tvr[1] || ... || tvr[hop_count-1])
diversity_hash  = BLAKE3-256( for each hop in order:
                             transport_score(u32 BE) || geo_score(u32 BE) ||
                             trust_score(u32 BE)   || org_score(u32 BE)   ||
                             temporal_score(u32 BE) )
commitment      = BLAKE3-256(
    "ocrypt:onion:v2:route_commitment" ||   -- 32 bytes, ASCII
    relay_hash || transport_hash || diversity_hash || layered_route_root ||
    epoch (8 bytes, big-endian))
```

**Verification — who checks, where, and what a mismatch does.** The commitment MUST be
verified by the following parties, at the following points. A relay MUST NOT forward an
envelope whose commitment check fails, and MUST NOT distinguish the failure to the sender.

| Party       | When                                                                                                     | What it checks                                                                                                                                                                                                                                           | On mismatch                                               |
| ----------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| Source      | At construction, before the envelope is emitted                                                          | It recomputes `commitment` from the hop list it selected and compares it with the value it places in the outer header                                                                                                                                    | Abort construction; do not emit                           |
| Each relay  | At its own hop, **after** the hop MAC verifies and the instructions are decrypted, **before** forwarding | It recomputes its own `hop_leaf` from its own gateway id and the transport vector root it just decrypted, recomputes the root from that leaf and its `inclusion_path` (§OnionHop), and compares the result with `layered_route_root` in the outer header | Drop the envelope; do not forward; do not reply           |
| Destination | After the destination layer is opened                                                                    | It recomputes `commitment` from the sub-hashes and the `layered_route_root` carried inside the destination layer, and checks that the `layered_route_root` in the outer header equals it                                                                 | Reject the payload; treat the envelope as unauthenticated |

The `inclusion_path` of hop `i` is the sequence of sibling hashes collected bottom-up while
walking from `hop_leaf[i]` to the root. Its significant length is `ceil(log2(hop_count))`; it is
transmitted in the fixed three-slot field of §OnionHop, unused slots zero-filled, and the
significant length is derived from the public `hop_count`. A relay recomputes the root by
hashing `hop_leaf[i]` with each path entry in bottom-up order.

Because `layered_route_root` is inside the `route_id` preimage (§2.1 OnionRoute) and
`route_id` is an input to every key derivation (§4 Session Key Derivation), substituting a hop,
reordering the hops, or altering a transport vector changes the root, therefore the route id,
therefore the session key — and the envelope fails to authenticate.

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
   b. dest_shared = X25519(dest_ephemeral_private, destination_static_public)
   c. dest_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:destination", ikm=dest_shared,
                             info="ocrypt:onion:v2:destination" || route_id || message_id, length=32)
   d. nonce_destination = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination", ikm=dest_key,
                             info="ocrypt:onion:v2:nonce:destination" || route_id || message_id, length=12)
   e. destination_payload = ChaCha20-Poly1305(dest_key, nonce_destination, payload,
                             aad = "ocrypt:onion:v2:aad" || 0xFFFF(u16 BE) || route_id ||
                                   message_id || 0x02)
   f. The destination layer is the INNERMOST layer: it is the only layer the destination can
      open. The exit relay peels its own layer and forwards the still-encrypted destination
      payload onward; it never sees the plaintext.

2. For each hop i = hop_count-1 down to 0 (exit first, entry last):
   (inner_layer = destination_payload, the result of step 1)
   a. ephemeral_private[i] = HKDF-BLAKE3(salt="ocrypt:onion:v2:ephemeral",
                                ikm=source_onion_secret,
                                info="ocrypt:onion:v2:ephemeral" || i(u16 BE) || route_id ||
                                     message_id, length=32)
      The ephemeral private key MUST be fresh for every message and MUST NOT be derivable
      from public data. `route_id` is public and MUST NOT be an input to this derivation
      (§3.3 Forward Secrecy).
   b. ephemeral_public[i] = X25519_base(ephemeral_private[i])
   c. shared_secret = X25519(ephemeral_private[i], relay_public[i])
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
   h. instructions = the 96-byte next-hop instruction block (see §OnionHop)
   i. encrypted_instructions[i] = ChaCha20-Poly1305(session_key[i], nonce_instructions[i],
                             instructions,
                             aad = "ocrypt:onion:v2:aad" || i(u16 BE) || route_id || message_id || 0x01)
   j. encrypted_payload[i] = ChaCha20-Poly1305(session_key[i], nonce_payload[i], inner_layer,
                             aad = "ocrypt:onion:v2:aad" || i(u16 BE) || route_id || message_id || 0x00)
   k. hop_mac[i] = BLAKE3-keyed(mac_key[i],
                             "ocrypt:onion:v2:mac" || i(u16 BE) || route_id || message_id ||
                             encrypted_payload[i] || encrypted_instructions[i])
   l. inner_layer = encrypted_payload[i]

3. Assemble the envelope: hop descriptors in route order (entry first), the layered payload
   blob, and the cleartext outer header (route_id, message_id, hop_count, layered_route_root,
   the route commitment, the per-hop inclusion paths).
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
1. Receive the onion envelope; read the cleartext outer header
   (route_id, message_id, hop_count, layered_route_root, route commitment)
2. Reject the envelope if it exceeds the protocol bounds (§3.4 Protocol Bounds)
3. Extract ephemeral_public_key from the current hop descriptor
4. shared_secret = X25519(relay_private, ephemeral_public)
5. session_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:session", ikm=shared_secret,
                              info="ocrypt:onion:v2:session" || hop_index(u16 BE) || route_id ||
                                   message_id, length=32)
6. Derive nonce_payload, nonce_instructions and mac_key exactly as in §3.1 Encryption Construction
7. Verify hop_mac in CONSTANT TIME against the received value; on mismatch, drop the envelope
8. Decrypt encrypted_next_hop with nonce_instructions → next gateway + transport instructions
9. Recompute this hop's leaf and verify the route commitment inclusion against
   layered_route_root (§2.6 Route Commitment); on mismatch, drop the envelope and do not forward
10. Decrypt the layer payload with nonce_payload → the inner layer
11. Forward the inner layer to the next hop via the transport vector from step 8
```

**The destination layer.** The exit relay performs steps 1–11 exactly as above. What it
recovers in step 10 is the **destination layer**, still encrypted for the destination — not the
payload. The exit relay therefore knows the destination's gateway id (it is the next hop in the
instruction block) and the payload **contents** remain unknown to it.

The **destination** opens the destination layer with its own static private key:

```text
dest_shared = X25519(destination_static_private, dest_ephemeral_public)
dest_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:destination", ikm=dest_shared,
                       info="ocrypt:onion:v2:destination" || route_id || message_id, length=32)
nonce_destination = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination", ikm=dest_key,
                       info="ocrypt:onion:v2:nonce:destination" || route_id || message_id, length=12)
payload = ChaCha20-Poly1305-open(dest_key, nonce_destination, destination_layer,
                       aad = "ocrypt:onion:v2:aad" || 0xFFFF(u16 BE) || route_id || message_id || 0x02)
```

**Resulting per-hop knowledge property.** With the destination layer present:

| Party        | Learns                                                    | Does not learn                                           |
| ------------ | --------------------------------------------------------- | -------------------------------------------------------- |
| Entry relay  | its own hop, the next hop                                 | destination, payload, route length                       |
| Middle relay | its own hop, the previous and next hop                    | source, destination, payload, route                      |
| Exit relay   | its own hop, the previous hop, the destination gateway id | the payload, the destination's identity keys, the source |
| Destination  | the payload                                               | the source (unless it is the source), the route          |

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
  gateway ids and the hop index are all public and MUST NOT be sufficient inputs. The source
  MUST NOT derive the ephemeral private key from the route id, from the relay public key, or
  from any unkeyed hash of public fields.
- **Zeroization.** The ephemeral private key, the shared secret, the session key, the MAC key,
  the destination key and the destination shared secret MUST be zeroized after use, on every
  path including error paths.
- **Per-message isolation.** Because `message_id` is fresh, the session key, the MAC key and
  the nonces of a hop are fresh per message: no `(key, nonce)` pair is reused across messages
  on a route.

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

#### 3.4 Protocol Bounds

The bounds below are normative. They exist so that a peer cannot force a relay to spend
unbounded work or to hold unbounded state.

| Bound                          | Value                            | Rule                                                                                            |
| ------------------------------ | -------------------------------- | ----------------------------------------------------------------------------------------------- |
| Maximum hop count              | 8                                | A route with `hop_count > 8` MUST be rejected at construction and MUST be dropped at the relays |
| Maximum payload size           | 65536 bytes                      | The plaintext payload MUST NOT exceed 65536 bytes; a larger payload MUST be rejected            |
| Maximum instruction block      | 96 bytes                         | Fixed, as in §OnionHop                                                                          |
| Maximum envelope size          | 65536 + 9 × 16 + hop descriptors | Bounded by the payload bound plus one 16-byte AEAD tag per layer                                |
| Maximum inclusion path         | 3 slots (96 bytes)               | Follows from the maximum hop count                                                              |
| Maximum replay state per relay | 65536 entries                    | §10 Replay Protection                                                                           |

**Work bound.** A relay performs at most two AEAD operations (one instruction block of 96
bytes, one payload of at most 65536 + 8×16 bytes) plus at most one MAC verification per
envelope, i.e. `O(MAX_PAYLOAD)` work per received envelope, independent of anything the peer
controls. The source performs at most `MAX_HOPS + 1` AEAD encryptions over a payload of at most
`MAX_PAYLOAD` bytes. **Amplification:** an envelope is at most
`MAX_PAYLOAD + (MAX_HOPS + 1) × 16 + (hop_count × sizeof(OnionHop))` bytes and is forwarded
essentially unchanged, so the forwarded-to-received byte ratio is bounded by a constant close
to 1. A peer cannot use an onion to amplify work or traffic beyond that constant. A relay MUST
reject an envelope whose declared or measured size exceeds the bounds above **before** any
decryption.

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

**The family.** Every derivation uses a distinct ASCII label as **both** the salt and the
leading bytes of the info string. `hop_index` is 2 bytes big-endian; `route_id` and
`message_id` are 32 bytes each; `epoch` is 8 bytes big-endian.

| Purpose               | Label (ASCII)                        | Length | salt  | ikm                        | info                                                        | Output  |
| --------------------- | ------------------------------------ | ------ | ----- | -------------------------- | ----------------------------------------------------------- | ------- |
| Hop session key       | `ocrypt:onion:v2:session`            | 23     | label | `shared_secret` (32)       | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Payload nonce         | `ocrypt:onion:v2:nonce:payload`      | 29     | label | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12      |
| Instructions nonce    | `ocrypt:onion:v2:nonce:instructions` | 34     | label | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 12      |
| Hop MAC key           | `ocrypt:onion:v2:mac`                | 19     | label | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Destination key       | `ocrypt:onion:v2:destination`        | 27     | label | `dest_shared` (32)         | label ‖ `route_id` ‖ `message_id`                           | 32      |
| Destination nonce     | `ocrypt:onion:v2:nonce:destination`  | 33     | label | `dest_key` (32)            | label ‖ `route_id` ‖ `message_id`                           | 12      |
| Ephemeral private key | `ocrypt:onion:v2:ephemeral`          | 25     | label | `source_onion_secret` (32) | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`             | 32      |
| Route id              | `ocrypt:onion:v2:route_id`           | 24     | —     | —                          | see §2.1 OnionRoute                                         | 32      |
| Route commitment      | `ocrypt:onion:v2:route_commitment`   | 32     | —     | —                          | see §2.6 Route Commitment                                   | 32      |
| Hop leaf              | `ocrypt:onion:v2:hop_leaf`           | 24     | —     | —                          | see §2.6 Route Commitment                                   | 32      |
| Replay key            | `ocrypt:onion:v2:replay`             | 22     | —     | —                          | see §10 Replay Protection                                   | 32      |
| AEAD AAD prefix       | `ocrypt:onion:v2:aad`                | 19     | —     | —                          | label ‖ `hop_index` ‖ `route_id` ‖ `message_id` ‖ `purpose` | 19 + 68 |

The hop MAC key MUST be **separate** from the AEAD key: `mac_key ≠ session_key`, and the MAC
key MUST NOT be used for any AEAD operation and vice versa.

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
  carried in the cleartext outer header of the onion. It MUST be the identifier of the DOT
  envelope that carries the onion (RFC-0850), or a value derived from it. The source MUST NOT
  reuse a `message_id` within a route; a per-route monotonic counter is the recommended
  construction.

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

**What a relay keeps, and when it checks.**

```text
on receiving an envelope:
   if replay_key in replay_cache: drop the envelope (replay)
   ... verify the hop MAC ...
   if the hop MAC verifies: insert replay_key into replay_cache
```

- The check MUST happen **before** any decryption, so that a replay costs the relay no
  cryptographic work.
- The insert MUST happen **only after** the hop MAC has verified. An unauthenticated peer MUST
  NOT be able to fill the relay's cache with entries of its choosing, which would let a peer
  evict honest entries and then replay the evicted envelopes.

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

**Interaction with layered encryption.** The outer replay check is performed on the
cleartext outer header (`route_id`, `message_id`, `hop_index`), which is authenticated by the
hop MAC but not encrypted. This lets a relay reject a replay without decrypting. The
unencrypted header is therefore not a confidentiality channel: it MUST NOT carry anything the
source does not intend to be public, and `route_id` in particular is public (§2.1 OnionRoute
Derivation).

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

| Attack            | Impact   | Mitigation                                   |
| ----------------- | -------- | -------------------------------------------- |
| Key compromise    | High     | Forward secrecy via ephemeral keys           |
| Replay attack     | High     | Route ID + hop index in nonce                |
| MAC forgery       | Critical | BLAKE3-256 MAC verification                  |
| Decryption oracle | Critical | Authenticated encryption (ChaCha20-Poly1305) |

### Traffic Analysis

| Attack              | Impact | Mitigation                    |
| ------------------- | ------ | ----------------------------- |
| Timing correlation  | High   | Cover traffic + jitter        |
| Size analysis       | Medium | Fixed-size envelope padding   |
| Volume analysis     | Medium | Proportional cover traffic    |
| Intersection attack | Medium | Mission-scoped anonymity sets |

### Relay-Level Attacks

| Attack               | Impact | Mitigation                       |
| -------------------- | ------ | -------------------------------- |
| Sybil relays         | High   | Trust scoring + stake (RFC-0860) |
| Selective forwarding | Medium | Proof-of-Relay verification      |
| Route manipulation   | High   | DRS deterministic selection      |
| Eclipse attack       | High   | Multi-transport diversity        |

## Adversarial Review

**Revised in v1.2.0 — this section now records the review rounds that actually happened, and
states plainly which findings are closed in the specification and which are not closed in the
code.**

### Review rounds

| Round                   | Date       | Artifacts                                                                                                                                                                    | Findings                                    |
| ----------------------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------- |
| Rounds 1–4              | 2026-05-27 | `docs/reviews/rfc-0858-adversarial-review-final.md`, `docs/reviews/code-review-r1-ocrypt-dps-pce.md`, `docs/reviews/code-review-r1-mon-drs-dom-orr-porelay.md`               | 35 findings, reported as "fixed"            |
| Round 2 (layered onion) | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r2-crypto.md`, `docs/reviews/orr-layered-onion-review-r2-routing.md`, `docs/reviews/rfc-0858-conformance-and-acceptance-review-r2.md` | 67 findings across three independent lenses |

**The earlier rounds' "35 fixes" were prose-only.** The round-2 reviewers read the code, not
the changelog, and found that the KDF alignment claimed as fixed in the 2026-05-27 revision
was **never applied to the shipped path**: the RFC-canonical derivation lives in
`crates/octo-network/src/ocrypt/onion.rs` with **zero call sites**, while the shipped
`crates/octo-network/src/orr/session.rs` uses the salts `"orr:hop_session:v1"` and
`"orr:hop_nonce:v1"` with the info bytes in the opposite order, and
`crates/octo-network/src/drs/mission_routing.rs` duplicates that second derivation. The
specification and the implementation were two different protocols. The KDF alignment is
**NOT closed in code**.

### The four cross-confirmed CRITICAL findings

Three independent lenses examined the layered onion and agreed on these four. The
cross-confirmation is why they are CRITICAL and not HIGH.

| ID  | Finding                                                                                                                                                                                                                          | Closed in this revision?                                                                                                                             |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| C1  | One `(key, nonce)` encrypts both the payload fragment and the next-hop instructions in every layer, so ChaCha20-Poly1305 reuses the keystream and the Poly1305 key; the reviewer recovered the payload prefix at the entry relay | **Yes, in the spec** — §3.1 Encryption Construction, §4.2 Nonce Construction, Test Vector 4. **Not closed in code**                                  |
| C2  | The per-hop ephemeral private key is derived from the **public** route id, so any observer recomputes every hop's key; there is no forward secrecy                                                                               | **Yes, in the spec** — §3.1 Encryption Construction, §3.3 Forward Secrecy. **Not closed in code**                                                    |
| C3  | The route id does not commit to the middle hops, so two routes share derived keys and nonces                                                                                                                                     | **Yes, in the spec** — §2.1 OnionRoute, §2.6 Route Commitment, Test Vector 1. **Not closed in code**                                                 |
| C4  | The exit relay recovers the plaintext payload (no destination layer), and the RFC's own canonical KDF is dead code while a second, different KDF is shipped                                                                      | **Yes, in the spec** — §3.1 Encryption Construction, §3.2 Decryption at Each Relay, §4 Session Key Derivation, Test Vector 3. **Not closed in code** |

**Status: closed in the specification only.** The code fix is a separate mission,
`missions/deferred/0858b-layered-onion-cryptographic-remediation.md`, which is deferred until
this RFC is Accepted. Until that mission lands, the shipped implementation still exhibits C1,
C2, C3 and C4, and ORR **MUST NOT** be advertised as providing relay-resistant confidentiality.

### Threat coverage

The "Verification" column below states what exists today. "Specified" means the requirement
exists in this RFC (v1.2.0) and no test exercises it yet; "Not implemented" means there is
neither a requirement nor a test. The round-2 conformance review checked each claimed
verification and none of the nine named tests exists.

| Threat                       | Impact   | Mitigation                                   | Verification (as of v1.2.0)                                 |
| ---------------------------- | -------- | -------------------------------------------- | ----------------------------------------------------------- |
| Global passive adversary     | Critical | Cover traffic + multi-transport              | Specified; no test exists                                   |
| Entry relay compromise       | High     | Does not know destination                    | Specified in §3.2 Decryption at Each Relay; no test exists  |
| Exit relay compromise        | High     | Does not know the payload                    | Specified (destination layer); **not implemented**          |
| Route poisoning              | High     | Ordered route commitment + inclusion proof   | Specified in §2.6 Route Commitment; **not implemented**     |
| Cover traffic fingerprinting | Medium   | Indistinguishable format                     | Not implemented                                             |
| Timing correlation           | High     | Jitter + cover traffic                       | Not implemented                                             |
| Sybil relay majority         | Critical | Trust scoring + diversity                    | Not implemented                                             |
| Replay of old routes         | High     | Replay key bound to route and message        | Specified in §10 Replay Protection; **not implemented**     |
| MAC forgery                  | Critical | BLAKE3-keyed MAC under a separated key       | Specified in §4 Session Key Derivation; **not implemented** |
| Forward secrecy violation    | High     | Per-message ephemeral keys, zeroization      | Specified in §3.3 Forward Secrecy; **not implemented**      |
| Nonce reuse across purposes  | Critical | One nonce per purpose, distinct info strings | Specified in §4.2 Nonce Construction; **not implemented**   |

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

**Version bump.** The protocol version moves from v1.1.0 to **v1.2.0**. The version is
carried in the cleartext outer header of every onion, and a relay MUST drop an envelope whose
protocol version it does not implement. A v1.2.0 relay therefore drops v1.1.0 envelopes
cleanly instead of mis-parsing them.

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

**Revised in v1.2.0.** The v1.1.0 vectors restated the algorithm instead of giving bytes, and
none of them was executable. The vectors below are **byte-exact**: every value is the exact
byte string a conforming implementation MUST produce, computed with the HKDF-BLAKE3
instantiation of §Key Derivation Function. `hop_index` and `epoch` are big-endian.

### Common inputs

```text
mission_id              = 0000000000000000000000000000000000000000000000000000000000000000
route_epoch             = 1000            (0x00000000000003E8)
hop_count               = 3
entry_gateway           = 01 x 32         (0x01 repeated 32 times)
exit_gateway            = 04 x 32         (0x04 repeated 32 times)
construction_timestamp  = 20260527        (0x00000000013526AF)
message_id              = BB x 32         (0xBB repeated 32 times)
source_onion_secret     = C3 x 32         (0xC3 repeated 32 times)
hop 0 relay static X25519 private key = 11 x 32
destination static X25519 private key = 22 x 32

ordered hops (entry first):
  hop 0: relay_gateway = 02 x 32, transport_vector_root = A1 x 32
  hop 1: relay_gateway = 03 x 32, transport_vector_root = A2 x 32
  hop 2: relay_gateway = 04 x 32, transport_vector_root = A3 x 32
```

### Vector 1 — route id binds the ordered hop list

```text
hop_leaf[0]           = 92a7e5ea73545e09f303efd64ab74f23b9e22a4b268780b3fe475d3657099c81
hop_leaf[1]           = 9d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f00056
hop_leaf[2]           = 9df7abe42fa4d51c9928c9f181b948df67d4507d75fcf3fa16ca7d9ea3e48239
layered_route_root    = adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878
route_id              = 6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30

inclusion_path of hop 0 (2 significant slots, third slot zero-filled):
  slot 0 = 9d143350f82f285fba07887ce82ee434c5629e140198e3c0924ac61e22f00056
  slot 1 = 7f215f5dd31331009099d939ace5fda763139b267ffce794bc87bbb1d332edfc
  slot 2 = 0000000000000000000000000000000000000000000000000000000000000000

  Recomputing the root from hop_leaf[0] and the two path slots MUST yield
  adb3c3053792db6ffdd6ef85498b83019114feec584625305d4ed9eb7188e878.
```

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
ephemeral_private     = 3a0d89d71115355d3b95b0a38870d8ced0313d4816d882f28c281a982a900d4b
ephemeral_public      = c5726ffe1014282983424418e7c6e7f2b001400a93672b5e8f42d00c02b77630
shared_secret         = 45097297549e5839e49825c4cef215fe944d0d33004cc22fd9afcb7ff252cf51
session_key           = 82bfb0ff88c5fc38fd644f5abdfb2ef7a5c09b8523d9bfa2aecd88bb1d9534d7
nonce_payload         = 3cc27b19256e780cfeb17b98
nonce_instructions    = 1de3e0bd27a4b26b2c0f993c
mac_key               = 7a8dbee0743d2e285ad70a68008c1257047529a4078c9078b95975942ff1f91d
aad_payload           = 6f63727970743a6f6e696f6e3a76323a61616400006ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb00
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a61616400006ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb01
```

Assertions a conforming implementation MUST satisfy for these bytes:

- `nonce_payload ≠ nonce_instructions` (the two purposes are domain-separated).
- `mac_key ≠ session_key` (the MAC key is separated from the AEAD key).
- `session_key` differs from every other hop's session key, and `nonce_payload` differs from
  every other hop's payload nonce.

### Vector 3 — destination layer

```text
destination_static_public = 0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20
dest_ephemeral_private   = ec2eabe4f96ccd0f5d5e8e6be5de20546647d7b620bec60fd82b876fa3cbfd68
dest_ephemeral_public    = 7fbd5fda1d6a40a2c5267182bac1e1e69b8910a52959cb97eac12f854549415d
dest_shared_secret       = 4eb2109268afdb6644f6065e9e06c54c66fa73d7c6af10a5a9752fc092bca51d
dest_key                 = 952ab2bb27c7733b5498653d9cc329dbaa862eb360e4aaaf0994e86c316e2e34
nonce_destination        = a981a0788f2f904457eb1553
aad_destination          = 6f63727970743a6f6e696f6e3a76323a616164ffff6ccc7407a00bec924fc3e34bfed9590660e931572940eba566ccc3ad9d75be30bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb02
```

`dest_key` MUST differ from every hop session key, and `nonce_destination` MUST differ from
every hop nonce.

### Vector 4 — NEGATIVE: the v1.1.0 double-nonce construction is rejected

Inputs (hop 0 of Vector 2):

```text
payload plaintext     = 00112233445566778899aabbccddeeff0102030405060708
instructions plaintext = a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8
```

**Legacy construction** — one nonce for both plaintexts, as prescribed by v1.1.0
(`nonce = HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", hop_index)[0..12]`):

```text
legacy_nonce          = 672f8883caf37737b2629573
legacy_ct_payload     = 05c11290bccea8c4efbdf501db95cc84c7fecd45c58c7239be8901959df06fc4d31500fff42038e3
legacy_ct_instructions = a57192005c3e6814cf8df511bbe58cd4764d7cf2743fc386e94aa492e9f779868ffff6e560998b7643

legacy_ct_payload[0..24] XOR legacy_ct_instructions[0..24]
                      = a0b08090e0f0c0d02030001060704050b1b3b1b7b1b3b1bf
payload plaintext      XOR instructions plaintext
                      = a0b08090e0f0c0d02030001060704050b1b3b1b7b1b3b1bf
```

The two values are **equal**: the legacy construction leaks the XOR of the two plaintexts to
any party holding both ciphertexts — the relay holds both. This is the defect v1.2.0 removes.

**Corrected construction** — one nonce per purpose:

```text
corrected_ct_payload     = 07468e851cb3504a70b6ab5937598d0a6ba16aa7b1e42bd29ed300e44d95093063fa24e3a9c1b3aa
corrected_ct_instructions = 3e1584ecfc9315f197225be80965f729e9d6373f8b1c74c268057ffda18ca50f14ee9fb3724d8ef0fc

corrected_ct_payload[0..24] XOR corrected_ct_instructions[0..24]
                        = 39530a69e02045bbe794f0b13e3c7a2382775d983af85f10
```

The value differs from the plaintext XOR: the keystreams are no longer shared.

**Rejection assertions.** A conforming implementation MUST reject both of these:

```text
AEAD-open(session_key, nonce_instructions, corrected_ct_payload,     aad_payload)      -> FAIL
AEAD-open(session_key, nonce_payload,      corrected_ct_instructions, aad_instructions) -> FAIL
```

The hop MAC over the corrected ciphertexts (BLAKE3-keyed, §Key Derivation Function):

```text
hop_mac = 647147397c37c49d284117a7bb8ad634a2c1f78b6b424a3282d374dd5c019684
```

### Vector 5 — route commitment

```text
relay_hash      = 5683e87429a20e126a33650578ff1ee2c993aab2e0162f763dafc0c3a61a721d
transport_hash  = d4a3c88042d99275f0c59ab300a151adfc20dbeeca4dd46c0874a41968031f28
diversity_hash  = f224e5205425975ffe252dc15c06b2316db3ce3a3bfc3405452f52166be4ace4
commitment      = fc48226a8799d9b3160ecd7a4e98b6e7008fbdec28c2583a6188344f532d3f60
```

`diversity_hash` is computed from the per-hop diversity scores
`transport=3, geo=2, trust=2, org=3, temporal=2`, each as a 4-byte big-endian integer, in hop
order.

### Vector 6 — replay key

```text
replay_key = d05e24d1d254ec6b0cd5756d7aede6f0d1864c83b450b69d7108d3f331abb2d4
```

computed over `route_id`, `message_id` and `hop_index = 0` as specified in
§10 Replay Protection.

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

| File                                          | Change                           |
| --------------------------------------------- | -------------------------------- |
| `crates/octo-network/src/orr/mod.rs`          | ORR module root                  |
| `crates/octo-network/src/orr/route.rs`        | OnionRoute struct                |
| `crates/octo-network/src/orr/hop.rs`          | OnionHop struct                  |
| `crates/octo-network/src/orr/encryption.rs`   | Layered encryption/decryption    |
| `crates/octo-network/src/orr/session.rs`      | Per-hop session key derivation   |
| `crates/octo-network/src/orr/nonce.rs`        | Deterministic nonce construction |
| `crates/octo-network/src/orr/construction.rs` | Onion construction (source side) |
| `crates/octo-network/src/orr/peeling.rs`      | Onion peeling (relay side)       |
| `crates/octo-network/src/orr/relay.rs`        | Entry/middle/exit relay logic    |
| `crates/octo-network/src/orr/cover.rs`        | Cover traffic generation         |
| `crates/octo-network/src/orr/domain.rs`       | Mission-scoped onion domains     |
| `crates/octo-network/src/orr/proof.rs`        | Relay forwarding proofs          |
| `crates/octo-network/src/orr/rotation.rs`     | Route rotation and refresh       |
| `crates/octo-network/src/orr/transport.rs`    | Multi-transport forwarding       |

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

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft — core onion protocol, layered encryption, cover traffic, mission domains                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.1.0   | 2026-05-27 | Round 1 adversarial review — 29 fixes (4C, 8H, 11M, 6L): OCrypt alignment, OrrError, CoverPolicy, RouteCommitment, hop_index, nonce fix                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.2.0   | 2026-11-20 | Round 2 adversarial review (three lenses, 67 findings) — cryptographic remediation of the layered onion. §3.1: one AEAD per message purpose, domain-separated payload/instructions/destination nonces from distinct HKDF info strings, AAD binding, separated hop MAC key, constant-time MAC comparison. §3.3: ephemeral private keys fresh per message, not derivable from public data, zeroized; the forward-secrecy property restated with its explicit limit. §2.1/§2.6: route id preimage now binds the ordered hop list through the layered route root; route commitment and Merkle inclusion proof are verified by the source, by each relay at its own hop, and by the destination. §3.2: the destination layer (innermost, destination-keyed) is specified, with the resulting per-hop knowledge property. §4.1/§4.2: one KDF family (`ocrypt:onion:v2:*`) with exact salts, info layouts and output lengths for the session key, the payload nonce, the instructions nonce, the destination key and nonce, and the hop MAC key. §3.4: protocol bounds (max 8 hops, max 64 KiB payload, work and amplification bound). §10: replay protection bound to the route and message identifiers, with the state a relay keeps and its bound. §Test Vectors: byte-exact vectors, including a negative vector proving the v1.1.0 double-nonce construction leaks. §Compatibility: wire incompatibility and migration story. §Adversarial Review: the round-2 record, stating that the findings are closed in the spec only. §OnionHop: added the Merkle inclusion path field. |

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
