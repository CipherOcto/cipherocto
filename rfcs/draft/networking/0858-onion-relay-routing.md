---
title: "RFC-0858: Onion Relay Routing (ORR)"
status: Draft
version: 1.23.0
created: 2026-05-25
updated: 2026-11-22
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
which is itself an unlinkability cost (§2.3) — mission-scoped anonymity, and a cover-traffic
**rate** specified per domain (§6.2). **Traffic analysis is not resisted in general**: the
envelope's length and the route's length are public on the wire, and the source's volume per
route is public. The cover traffic has **no timing model and no volume equality** (§6.3), so
it does not hide the presence of real traffic (G4, and the list in §What This Protocol Does
Not Do).

ORR provides:

- Multi-hop layered encryption for sender-receiver unlinkability
- Per-relay knowledge isolation (each relay knows only previous/next hop)
- X25519 key agreement with HKDF-BLAKE3 session derivation
- Per-message key freshness: a fresh ephemeral key per message, derived deterministically from
  the source's secret and the message id — fresh in effect, but not random, bound to a fresh
  `message_id`, so no `(key, nonce) pair is reused across messages (§3.3 Key Freshness, §10.1).
  **Not** forward secrecy: the hop agreement is ephemeral-**static**, and §3.3 states exactly
  what that does and does not provide
- **No source authenticity at the destination.** The destination layer gives the payload
  confidentiality against the relays and **no authenticity at all**: **anyone** who holds the
  destination's static public key — not only the exit relay — can mint a layer the destination
  opens, and can therefore substitute the payload wholesale (§3.3). The remedy is F11 in
  §Future Work
- Multi-transport onion paths across heterogeneous carriers
- Cover traffic generation — a **rate**, with **no timing model, no jitter and no volume
  equality** (§6.3), and **off by default**: both cover knobs default to 0 (§6.2,
  §Operational Requirements), so a default deployment emits **no** cover traffic at all. It
  does not resist traffic analysis in general (§What This Protocol Does Not Do)
- Mission-scoped onion domains for isolated anonymity sets
- Integration with DRS (RFC-0856) for deterministic route construction
- Proof-of-Relay (RFC-0860) integration for relay verification

The key innovation: **relays forward encrypted envelopes without learning the payload's contents; no relay learns
the source's onion-level identity, and only the **exit** learns the destination's gateway id
— which it must, to forward.** Each relay peels one encryption layer, learns only the next hop, and forwards the remainder.

## What This Protocol Does Not Do

**Added in v1.4.9.** This is the **single authoritative statement** of what ORR does not
provide. Every other section of this RFC states its own limits in its own words, and a
reviewer reading this document found **six places** where a summary or a threat table asserted
a property the body of the document had already disowned. The cause was structural: there was
nowhere to point to. **This section is that place, and it is normative.**

Where another section of this RFC makes a claim about a property listed below, **this section
governs**. A summary, a goals table, a threat table or a phase list that contradicts this
section is **wrong**, and the fix is to the summary, not to the body.

1. **No forward secrecy against a relay's key compromise.** The hop agreement is
   **ephemeral-static** (§3.3). A relay's static key compromise exposes that relay's **past and
   future** hop layers. The remedy is item F9 in §Future Work.
2. **No source authenticity at the destination.** The destination layer gives the payload
   confidentiality against the relays and **no authenticity at all**: **anyone** who holds the
   destination's static public key — not only the exit relay — can mint a layer the
   destination will open, and can therefore substitute the payload wholesale (§3.3). The remedy
   is item F11 in §Future Work.
3. **No resistance to traffic analysis in general.** The envelope's length, the route's length,
   the source's volume per route and the source's per-route message **ordering** are **public
   on the wire** (§Security Considerations, Traffic Analysis; §2.3's list of what is public). **Cover traffic is a rate with no timing model and no volume equality**
   (§6.3, G4), so it does **not** hide the presence of real traffic and does **not** hide the
   route's structure. There is **no jitter** in this protocol (§6.3). **The cover traffic is
   not indistinguishable from real traffic**: it is the same length and the same format, but
   it is not matched in timing, its size **distribution** is not matched, and its route's hop
   set MAY be the live route's own (§6.3, §Operational Requirements).
4. **No protection against a global passive observer.** An observer who sees every envelope sees
   the route's entry and the route's exit, and can link a source to a destination. What ORR
   provides is that **no single relay** holds both the source and the destination — which is a
   strictly weaker property, and the one the phrase "sender-receiver unlinkability" in §Summary
   means.
5. **No resistance to an adversary controlling all relays simultaneously** (the Threat Model's
   exclusion list).
6. **No route-id auditability.** The route id's preimage includes **five** fields that are
   neither on the wire nor published — the `mission_id`, the `route_epoch`, the
   `entry_gateway`, the `exit_gateway` and the `construction_timestamp` (§2.1) — so **only the
   source** can recompute it, and **no auditor
   can confirm a route id from the header**. The header's `route_nonce` is **not** an audit
   hook (§2.1, §10.2).
7. **No destination-side freshness guarantee against a holder of the destination's public
   key.** Such a holder can mint destination layers with attacker-chosen
   `(route_id, message_id)` pairs and flush the destination's duplicate set (§10.1).
8. **No forwarding proof inside the onion, and none in the carrier envelope either.** The
   Proof-of-Relay is **not** in the onion's layers, whose sizes are pinned (§2.7.5, §3.2), and
   **not** in the carrier envelope either — RFC-0850's envelope has **no proof field** and this
   RFC does not add one (§Proof-of-Relay Integration). (Corrected in v1.9.0: this item said the
   proof "is carried in the carrier envelope's authenticated data", which is the slot that
   section denies.)
9. **No wire-level version distinction between behaviour.** `0x0105` covers every revision from
   v1.4.2 onward, and those revisions differ in **rules**, not in bytes. A version gate will
   not catch a behavioural difference (§Compatibility).
10. **No guarantee that a route spans three or more carriers.** G3 is a **target**, not a
    constraint, and the minimum diversity is a per-domain setting that defaults to zero (§7.2).

## Dependencies

**Layer:** Layer C (specialized node — overlay relay routing) on a Layer A/B substrate. ORR
consumes the Layer A cryptographic primitives of **RFC-0853** (X25519, HKDF-BLAKE3,
ChaCha20-Poly1305) and the Layer B envelope substrate of **RFC-0850** (the deterministic
envelope, the carrier ceilings and the broadcast domains). (v1.4.7 named "RFC-0850 and RFC-0853"
as the Layer B envelope substrate, which misattributed RFC-0853: it is the Layer A
cryptography RFC, and it appears in the Requires list as such.) ORR defines no new
cryptographic primitive; it defines a Layer C routing protocol that composes existing Layer A
primitives.

**Requires:**

- RFC-0850 (Networking): DOT — deterministic envelope format, broadcast domains
- RFC-0853 (Networking): OCrypt — X25519, HKDF-BLAKE3, ChaCha20-Poly1305
- RFC-0856 (Networking): DRS — deterministic route selection
- RFC-0008 (Process): Deterministic AI Execution Boundary — the execution class mapping that
  §Determinism Requirements and the Execution Class Mapping section rely on.
- RFC-0860 (Networking): PoRelay — cryptographic relay proof generation (§Proof-of-Relay
  Integration, §7.2's `min_trust_score`, and the tasks 3.5 and 3.6 of §Implementation Phases
  all require it) (v1.4.8 merged two
  entries for RFC-0008 into one: the second carried the finding reference "(NEW-C1)" and named
  the same RFC and the same requirement.)

**Optional:**

- RFC-0851 (Networking): GDP — gateway discovery for relay selection
- RFC-0852 (Networking): DGP — gossip propagation. **A future integration point, not an onion
  mechanism** (corrected in v1.9.0): v1.8.0 described RFC-0852 as "gossip propagation of onion
  envelopes", and RFC-0852 contains **no** onion mechanism. Carrying an onion over DGP is
  possible — the onion is an opaque carrier payload — but nothing in RFC-0852 specifies it.
- RFC-0857 (Networking): DOM — overlay mempool. **A future integration point, not an onion
  mechanism** (corrected in v1.9.0): v1.8.0 described RFC-0857 as "onion-wrapped intent
  submission", and RFC-0857 specifies no such thing. Submitting a mission intent over an onion
  is possible, but nothing in RFC-0857 specifies it.
- RFC-0854 (Networking): DPS — ZK proof integration for relay verification
- RFC-0104 (Numeric): DFP — deterministic floating point for consensus-critical arithmetic

**RFC-0860 is REQUIRED, not optional (corrected in v1.4.8).** v1.4.7 listed Proof-of-Relay
as an **optional** dependency while three other parts of the document made it mandatory: the
§Proof-of-Relay Integration section, §7.2's `min_trust_score` (which is in RFC-0860's
`RelayScore.composite` **points**, on the scale RFC-0860 §4 defines), and the tasks 3.5 and
3.6 in §Implementation Phases. It is listed
above with the Requires block.

- RFC-0105 (Numeric): DQA — deterministic quant arithmetic for fee/trust computation

## Design Goals

| Goal                                 | Target                                                                                                                                                                                                                                                       | Metric                                                                                                                                                                      |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1: Sender unlinkability             | No relay knows both source and destination                                                                                                                                                                                                                   | Each hop sees only its own neighbours; the **entry** relay does learn the source's transport peer address, which is a transport fact and not an onion-level identity (§2.3) |
| G2: Key freshness per message        | No `(key, nonce)` pair is reused across messages                                                                                                                                                                                                             | A per-message X25519 ephemeral, derived deterministically from the source's secret and a fresh `message_id` (§3.3, §10.1) — fresh in effect, not random                     |
| G3: Multi-transport paths            | Onion spans 3+ carrier types — **a target, not a constraint**: the hop count is 2 to 8 (§2.7.7) and nothing _requires_ three carrier types, so a source that selects a single-carrier route has conformed                                                    | Telegram → Matrix → QUIC → Bluetooth — an example of a three-hop route (§5.1). A domain that wants the target enforced sets `min_transport_diversity` (§7.2)                |
| G4: Cover traffic                    | Same envelope format, and the same **structure** — a cover envelope is an ordinary envelope on a cover route; the **timing** and **volume** equalities are the relay's and are not guaranteed by this RFC (§6.2)                                             | Same envelope format; cover rate per §6.2                                                                                                                                   |
| G5: Deterministic route construction | Identical **route selections** from identical inputs — **not** identical route _instances_: the `route_nonce` is a CSPRNG draw (§2.1), so two sources with the same inputs and the same DRS inputs select the same relay set and then build different routes | DRS-based, integer-only scoring (RFC-0856). The **selection** is deterministic; the **instance** is deliberately not, and §2.1 says so                                      |
| G6: Hop latency                      | <200ms per relay hop — **a design target, not a conformance requirement**: this RFC specifies no measurement procedure, no environment and no percentile, so no implementation can fail it                                                                   | Measured decryption + forwarding time. A deployment MAY set its own SLO; nothing in this RFC is a MUST                                                                      |
| G7: Route diversity                  | Maximum transport/trust/geo diversity                                                                                                                                                                                                                        | Diversity score in route selection                                                                                                                                          |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can we build onion routing over heterogeneous social transport fabrics?**

Research confirms feasibility through:

- **Tor** demonstrates multi-hop onion routing over TCP (but single-transport)
- **Signal** uses forward-secrecy ratchets (but centralized relay)
- **Nostr** demonstrates relay federation (but no onion routing)
- **RFC-0853** provides the cryptographic primitives (X25519, HKDF-BLAKE3, ChaCha20-Poly1305)
- **RFC-0856** provides deterministic route selection compatible with onion construction

ORR extends these by combining onion routing with multi-transport overlay networking — over
heterogeneous social carriers, rather than a single transport. **This is a combination claim,
not a comparative privacy claim**: ORR does not claim privacy properties that other systems
lack (§What This Protocol Does Not Do).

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

| Adversary Capability           | Assumption                                                                                                                                                                                                                                                                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Control of transport carriers  | Yes — platforms may log, censor, or modify                                                                                                                                                                                                                                                                    |
| Control of some overlay relays | Yes — Sybil gateways are assumed                                                                                                                                                                                                                                                                              |
| Passive global observation     | Plausible — and **not resisted**: see the exclusion list below and §What This Protocol Does Not Do, item 4                                                                                                                                                                                                    |
| Active manipulation of routes  | Yes — route poisoning assumed                                                                                                                                                                                                                                                                                 |
| Compromise of relay keys       | **High, and not mitigated** — the hop agreement is ephemeral-**static**, so the relay's static private key recovers that relay's past and future hop layers (§3.3 Key Freshness). The remedy is F9 in §Future Work                                                                                            |
| Traffic analysis               | Yes — **not mitigated**. The cover traffic is a **rate with no timing model and no volume equality** (§6.3, G4), so it hides neither the presence nor the structure of real traffic. The route's length, the envelope's length and the source's volume per route are public (§What This Protocol Does Not Do) |

ORR does NOT protect against:

- **A global passive observer** — an adversary who sees every envelope on every carrier sees
  the route's entry and the route's exit, and can therefore link a source to a destination
  (§What This Protocol Does Not Do, item 4). The protocol's property is the weaker one: **no
  single relay** holds both the source and the destination
- An adversary controlling **all relays simultaneously**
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
        E2[Knows: Own Hop + Next Hop + Cleartext Header]
    end

    subgraph MiddleRelay["Middle Relay"]
        M1[Peel Layer 2]
        M2[Knows: Prev Hop + Next Hop]
    end

    subgraph ExitRelay["Exit Relay"]
        X1[Peel Layer 3]
        X2[Knows: Prev Hop + Destination Gateway + Cleartext Header]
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
    /// Route flags (bitmask) — RESERVED, always zero in this revision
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

**What `entry_gateway` and `exit_gateway` are (stated in v1.6.0).** They are the **route-level
endpoint ids** the source records in `OnionRoute`: the gateways through which the route
**begins** and **ends**. They are **not** the hop records' `relay_gateway` fields — a hop
record names the gateway that _hop_ is, and the route's endpoints are the source's own record
of the route's two ends. The route's **ordered hop list** is bound into the route id by
`layered_route_root` (§2.6) and **not** by these two fields, so **no uniqueness property
depends on them**; they exist so that the route's endpoints are bound and can be checked
against the route's own lifecycle (drain, epoch, rotation). Neither is checkable by a peer,
for the same reason the route id is not (§What This Protocol Does Not Do, item 6).

(The published vectors set `entry_gateway` to `01 x 32` while hop 0's `relay_gateway` is
`02 x 32`, and set `exit_gateway` to `04 x 32`, which **is** hop 2's `relay_gateway`. v1.4.9
never said what the two fields were, so a reader could not tell whether the vector was wrong
or the fields were different things. **They are different things**, and the vector suite
exercises that deliberately: `entry_gateway` is the route's entry endpoint id and hop 0's
`relay_gateway` is the hop record's field.)

**The preimage's `hop_count` MUST equal the number of hops actually built (stated in
v1.4.6).** v1.4.5 bound `hop_count` into the preimage and built §2.6's leaf list as "the
route's `hop_count` leaves", but no rule required the source's **constructed hop list** to have
that many entries — and no peer can check it, because the hop list is inside the layers. A
source that selected three hops and wrote `hop_count = 4` would produce a route id whose
preimage says four, a root over four leaves, and three layers on the wire: §2.6's leaf list
and the wire would then disagree, and the relay's commitment check (§3.2 step 13) would
recompute over a four-leaf tree the source never built. **The source MUST assert that the
length of its selected hop list equals the `hop_count` it places in the preimage and in the
outer header, and MUST refuse to construct when they differ** (§Error Handling,
`InvalidRouteCount { expected, actual }`).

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

**What the epoch is, how long it lasts, and when the source checks it (stated in v1.4.6).**
v1.4.5 made three statements about the epoch without defining it: §2.1 puts a `route_epoch`
(u64) in the route id preimage, §3.3 says "the source MUST rotate `source_onion_secret` per
route epoch", and §10.1 says the source MUST invalidate the route's derived keys "when the
epoch rotates". Nothing said where the epoch's **value** comes from, how long an epoch
**lasts**, how a source learns that "the epoch rotated", or **when** the `RouteExpired` check
of §Error Handling happens. They are:

- **The epoch's value** is the **network's epoch number**, a monotonically increasing u64 that
  the network advances on a fixed schedule. Its source of truth is the network's epoch table
  (RFC-0850 §5, the logical clock), and a source MUST use the network's current epoch, not a
  locally invented one. A source that cannot learn the network's epoch MUST NOT construct a
  route: a route whose `route_epoch` is not the network's would be invalid from the moment it
  is built.
- **An epoch's duration** is a network parameter and is **not** specified by this RFC, **beyond
  the minimum in §Operational Requirements** (at least **1 hour**). (Corrected in v1.5.0:
  v1.4.9 said here that the RFC specified nothing about the epoch's duration, while the
  §Operational Requirements table — which cites "§2.1, §9" as its sources — specified a
  minimum of one hour. The table is the source of the minimum; this section says so.) The
  source MUST treat the current epoch as valid until the network advances it.
- **The expiry check's placement.** The `RouteExpired` check is a **source-side** check
  (§Error Handling) and it happens **once per route construction**, before the route is
  committed — not once per message. A route that is valid when it is built stays valid for the
  lifetime of its epoch; a source MUST NOT re-check the epoch per message, and MUST NOT emit on
  a route whose epoch has passed (it MUST rotate, §9).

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
/// The **logical** view of the hop record (§2.7.2). This struct is **NOT serialisable**:
/// its field order is not the wire order, and an implementation MUST NOT serialise it
/// field-by-field. The wire order is `hop_index`, `relay_gateway`, `transport_vector_root`,
/// `ephemeral_public_key`, `inclusion_path`, `encrypted_next_hop`, `hop_mac` — §2.7.2 is the
/// only place that order is defined, and it is normative (stated in v1.4.6).
struct OnionHop {
    /// Hop index in the route (0 = entry, hop_count-1 = exit).
    /// **Cleartext and public**: the hop index discloses the relay's position and the route
    /// length to every observer of the envelope. See §2.3 Relay Knowledge Isolation.
    hop_index: u16,
    /// Relay gateway identifier
    relay_gateway: [u8; 32],
    /// Transport vector root of this hop, computed over that hop's transport
    /// vector as §2.7.2 pins it. NOT RFC-0856 §5.3's route-level root, which is
    /// a different object with the same name (§2.6). The relay recomputes its
    /// own hop leaf from this field and its gateway id (§2.6 Route Commitment);
    /// the field is authenticated by the hop MAC.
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

| Relay Type   | Knows                                                                                                                                                                                                                                                                         | Does NOT Know                                                              |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Entry Relay  | Its own hop record; the next hop's gateway id; the **route length** (the cleartext `hop_count`, §2.7.1); the transport address it received the envelope from (a transport-level peer address, **not** an onion-level source identity)                                         | Destination, payload, source identity, the intermediate hops               |
| Middle Relay | Its own hop record; the next hop's gateway id; the **route length** (the cleartext `hop_count`, §2.7.1); the transport address it received the envelope from (a transport-level peer address, **not** an onion-level identity)                                                | Source, destination, payload, the identity of the hops beyond the next hop |
| Exit Relay   | Its own hop record; the destination gateway id; the destination layer's ephemeral public key; the **route length** (the cleartext `hop_count`, §2.7.1); the transport address it received the envelope from (a transport-level peer address, **not** an onion-level identity) | The payload, the destination's identity keys, the source, the earlier hops |
| Destination  | The payload; the layered route root; the descriptor's copies of the header's fields; the **route length** (the cleartext `hop_count`, §2.7.1)                                                                                                                                 | The source (if anonymous), the route, the relay identities                 |

**Invariant, stated precisely.** No relay is handed **both** the source's transport peer
address **and** the destination's gateway id. The source's _onion-level_ identity is never
in the envelope at all, so "the source" in the tables above means the transport peer address
the entry relay necessarily sees. **A relay does NOT learn the previous hop's gateway id from
the onion** — §2.7.2's hop record carries **no previous-hop field**, and §3.1's layering means
a relay at hop `i` receives `record[i]` and, after peeling, `record[i+1]`; it never sees
`record[i-1]`, which was inside `payload_blob[i-1]` and was consumed by hop `i-1`. What a relay
observes of the hop before it is the **transport peer address** it was handed the envelope by,
and a gateway-directory lookup (RFC-0851) on that address reveals that gateway's **own**
transport addresses — not the addresses of the peers that connect to it, and therefore not the
source's. The invariant holds at every permitted `hop_count`, which is **2 or more** (§3.4).
(Corrected in v1.9.0: this paragraph said a relay "also learns the **previous** hop's gateway
id from the cleartext hop record", which the hop record does not contain and the layering
does not permit. The privacy conclusion is unchanged — it is in fact **stronger** without the
false premise, because the previous hop's gateway id is not in the onion at all.)
**Deterministic route selection is itself an unlinkability cost (stated in v1.4.2).** §8
Route Construction via DRS makes the **hop list** a deterministic function of the route's
inputs. If the DRS inputs are derivable by any node, then the relay set for a (source,
destination, epoch) triple is computable by **anyone who knows the two identities**, and the
source's choice of route is not private even though the route's **contents** are.
(Corrected in v1.6.0: v1.4.9's version of this paragraph rested on §2.6's then-current
claim that the route commitment is "a function which any node can recompute and audit".
**That claim is false and §2.6 now says so**: the commitment binds source-local diversity
scores and the whole ordered hop list, so **no node but the source can recompute it**, and the
unlinkability cost of deterministic selection stands on its own, without it.) This RFC does not specify the DRS input set and does not say which of
those inputs are secret; §8 forbids randomness in route _selection_, and the `route_nonce`
of §2.1 does not touch the hop list. The cost is recorded here, in the threat model and in
the assumptions audit (A13). A deployment that needs unlinkability against a passive
observer who knows both identities MUST use a route-selection input set with a secret
component; this revision does not specify one.

**What is public, stated once.** **Four** things in the onion are public by construction and the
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
- **The source's per-route message ordering.** `freshness_witness` is a cleartext field of the
  outer header (§2.7.1, offset 164) and it is the source's **per-route counter** (§10.1), so
  every observer of the envelope — and every relay that handles it — learns the **order and the
  spacing** of that route's messages. The keyed `message_id` leaks only the route's message
  **count**; the witness leaks the order as well. It is on the wire because §10.2's replay
  defence depends on it, so the leak is inherent to that defence
  (§Security Considerations → Traffic Analysis; §Implicit Assumptions Audit A10).

#### 2.4 Error Types

```rust
#[derive(Clone, Debug)]
enum OrrError {
    /// Raised by a relay when the envelope's hop indexing is invalid, in either of
    /// two ways: the **relay's own hop index** is not below the header's
    /// `hop_count` (then `index` is the relay's own hop index and `max` is
    /// `hop_count - 1`), or the **header's `hop_count`** is outside the
    /// permitted range 2 to 8 (then `index` is the header's `hop_count` and
    /// `max` is 8). The operator-visible reason name is `invalid_hop_index`
    /// (§Operational Requirements -> Monitoring).
    ///
    /// (Stated in v1.6.0: the second case was previously raised as
    /// `InvalidRouteCount`, which is a **source-side** variant, so the relay's
    /// hop-count bound violation had no relay-side variant and carried the
    /// reason name `malformed_envelope` — one name for two conditions, and a
    /// counter that could not tell a truncated envelope from an out-of-range
    /// hop count.)
    InvalidHopIndex { index: u16, max: u16 },
    MacVerificationFailed { hop_index: u16 },
    DecryptionFailed { hop_index: u16 },
    /// `sequence` is the envelope's `freshness_witness` — the source's per-route
    /// message counter for this message (§2.7.1, §10.1). It is the value the
    /// relay's high-water mark is compared against, and it is NOT a transport
    /// sequence number (stated in v1.4.6).
    ReplayDetected { route_id: [u8; 32], sequence: u64 },
    /// The route's epoch has passed. A SOURCE-side and mission-side error only:
    /// the epoch is inside the route id preimage and the route id is a one-way
    /// digest, so no relay can recover the epoch (§2.1).
    RouteExpired { route_id: [u8; 32], epoch: u64 },
    InvalidRouteCount { expected: u16, actual: u16 },
    TransportFallbackExhausted { hop_index: u16 },
    CoverTrafficGenerationFailed { reason: String },
    DomainIsolationViolation { source_domain: [u8; 32], target_domain: [u8; 32] },
    /// A key-lifetime invariant was violated: a session, MAC or destination key
    /// was used outside the scope it was derived for. The variant NAME is
    /// retained from v1.1.0 for wire and code compatibility, but this RFC
    /// provides **no forward secrecy** against a relay's key compromise
    /// (§3.3) — the name must not be read as a claim of forward secrecy. It
    /// guards key **scoping**, not key **erasure**.
    ForwardSecrecyViolation { detail: String },
    /// Added in v1.3.0: the envelope's protocol version is not one this peer implements
    UnsupportedProtocolVersion { version: u16 },
    /// Added in v1.3.0: the source detected a repeated message id for a route and refused
    /// to emit (see §10 Replay Protection)
    MessageIdCollision { route_id: [u8; 32], message_id: [u8; 32] },

    /// Added in v1.4.7: the envelope exceeded the ceiling of the carrier it was
    /// received on (§2.7.7). The operator-visible reason name is `oversize`.
    Oversize { measured: usize, ceiling: usize },
    /// Added in v1.4.7: the envelope was shorter than the floor for the read being
    /// attempted (§3.2 step 2). The operator-visible reason name is
    /// `malformed_envelope`.
    MalformedEnvelope { expected_min: usize, actual: usize },
    /// Added in v1.4.7: the relay's own hop leaf did not match the
    /// `layered_route_root` in the outer header (§2.6, §3.2 step 13). The
    /// operator-visible reason name is `commitment_failure`.
    CommitmentFailure { hop_index: u16 },
    /// Added in v1.4.7: the X25519 shared secret was all zero, which the protocol
    /// MUST reject (§3.3). The operator-visible reason name is
    /// `invalid_shared_secret`.
    InvalidSharedSecret { hop_index: u16 },
    /// Added in v1.4.7: the destination's descriptor failed one of its checks
    /// (§3.2's destination steps 1 to 5). The operator-visible reason name is
    /// `descriptor_failure`.
    ///
    /// `check` is the **step number** of the destination check that failed:
    /// `1` = the descriptor's `route_id` or `message_id` does not equal the
    /// header's, `2` = the descriptor's `dest_ephemeral_public` does not equal
    /// the header's, `3` = the descriptor's `layered_route_root` does not equal
    /// the header's, `4` = the descriptor's `payload_length` is not the length
    /// of the remaining descriptor bytes, `5` = the descriptor's `payload_length`
    /// exceeds 65536 bytes. The values are fixed by this RFC (stated in
    /// v1.5.0; before that, `check` was unconstrained and a test could not
    /// assert which id a given failure produced).
    DescriptorFailure { check: u8 },
    /// Added in v1.4.7: the relay's high-water mark store was lost, so the relay
    /// can no longer prove the lower bound for any route it knows (§10.2). This
    /// is a **security event for the relay**, not a performance one, and the
    /// relay MUST expose it as a distinct signal.
    HighWaterStateLost { routes: usize },
    /// Added in v1.12.0: the hop record carried in the cleartext names a
    /// `relay_gateway` that is **none** of the gateway ids this relay is
    /// configured to serve as (§3.2 step 5). The record is not addressed to this
    /// relay, so the envelope is not the relay's to open. The operator-visible
    /// reason name is `gateway_id_mismatch`.
    GatewayIdMismatch { hop_index: u16 },
    /// Added in v1.12.0: the **instruction block's** AEAD did not open (§3.2
    /// step 11) — the wrong key, the wrong nonce, a tampered ciphertext, or a
    /// wrong AAD. This is a **distinct** AEAD open from the payload blob's
    /// (§3.2 step 14), and it is distinguished by its AAD's purpose byte:
    /// `0x01` for the instruction block and `0x00` for the payload blob. The
    /// operator-visible reason name is `instruction_decryption_failure`.
    InstructionDecryptionFailed { hop_index: u16 },
    /// Added in v1.12.0: the instruction block's 16 padding bytes or its 26
    /// reserved bytes were **not** zero (§3.2 step 11) — a protocol violation
    /// by the sender, not a cryptographic failure. The operator-visible reason
    /// name is `invalid_instruction_block`.
    InvalidInstructionBlock { hop_index: u16 },
    /// Added in v1.12.0: the transport vector the relay just read from the
    /// instruction block does **not** hash to the `transport_vector_root` in its
    /// own hop record (§3.2 step 12). This is the relay's **own** record, so it
    /// is a different check from `CommitmentFailure`, which compares the relay's
    /// hop leaf against the **header's** `layered_route_root` (§3.2 step 13).
    /// The operator-visible reason name is `transport_vector_mismatch`.
    TransportVectorMismatch { hop_index: u16 },
    /// Added in v1.13.0: the **destination's** AEAD did not open — the
    /// destination layer's own open, whose AAD's purpose byte is `0x02` (§3.2's
    /// destination procedure). This is a **third** AEAD, distinct from the
    /// relay's payload blob (`0x00`) and the instruction block (`0x01`), and it
    /// is the only one of the three that a **destination** performs. The
    /// operator-visible reason name is `destination_decryption_failure`.
    DestinationDecryptionFailed { route_id: [u8; 32] },
}
```

#### 2.5 Cover Policy

```rust
#[derive(Clone, Debug)]
#[repr(C)]
enum CoverPolicy {
    /// Constant rate: minimum envelopes per time period
    Constant { min_rate: u32 },
    /// Proportional: cover traffic as ratio of real traffic (basis points, 10000 = 1.0x;
    /// the field is a u16, so the representable range is 0 to 65535)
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

- Level 0 is the list `hop_leaf[0..hop_count]`, in route order — the route's `hop_count`
  leaves, in route order. (v1.4.3 wrote `hop_leaf[0..hop_count-1]`, which in Rust's range
  notation is **exclusive** of the upper bound and therefore selected one leaf fewer than the
  specification's own prose. The inclusive enumeration `hop_leaf[0]`, `hop_leaf[1]`, …,
  `hop_leaf[hop_count-1]` is the same list and is used elsewhere in this section.)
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
  formula is correct for every permitted hop count (2 to 8). The significant length is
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

**The five diversity scores are source-local (stated in v1.4.6).** v1.4.5 printed the
`diversity_hash` preimage with five scores and defined none of them: not their range, not
their normalisation, not which component computes them, and not how a score for a hop that
has not been selected yet is obtained. They are **the source's own inputs, not a protocol
value**:

- Each of the five is a **u64**, big-endian, in the range 0 to 1000000 inclusive — the same
  0-to-1000000 range RFC-0856 §6.1 uses for its scoring weights.
- The source obtains each score for a **candidate** hop from the **gateway directory**
  (RFC-0851) and from its own local knowledge; a hop the source has not scored MUST NOT be
  selected, and a score the source cannot obtain MUST be treated as 0.
- The scores are **not** on the wire, are **not** in the route id preimage, and are **not**
  checked by any peer. Two sources that score the same relay set differently compute different
  `diversity_hash` and different `commitment` values — and that is harmless, because the
  commitment travels nowhere and no peer recomputes it. The scores' only effect is on the
  source's own route **selection**, through §8's diversity dimensions.

**Therefore the diversity digest does not affect interoperability.** A conforming
implementation that never computes the five scores still produces byte-identical envelopes, and
the §Test Vectors publish the scores as **inputs** (Vector 5) precisely because the digest
cannot be re-derived from anything the vectors publish.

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
the route id **unique per source** and **not recomputable by anyone but the source**. (v1.4.3
said the route id was "recomputable", which contradicts §2.1: the route id's `mission_id`,
`route_epoch` and `construction_timestamp` are neither on the wire nor published, so an
outsider cannot recompute the route id at all. It used to be said that the **commitment**,
unlike the route id, is "a function which any node can recompute and audit" — that is false
too, for the same reason: the commitment binds source-local diversity scores and the whole
ordered hop list, so **no node but the source can recompute it** (§2.6). (Corrected in
v1.6.0.)

**Verification — who checks, where, and what a mismatch does.** **What each party verifies
(stated in v1.4.6).** v1.4.5 opened this subsection with "The commitment MUST be verified by
the following parties", and the table's own "What it checks" column then described something
else for two of the three rows — so the sentence and the table disagreed about what was being
verified and by whom. The correct statement is: **the `commitment` itself is verified by no one,
because it travels nowhere and no party holds the hop list it is computed over.** What the
parties below verify is the **route root** the commitment commits to, and that is the check
that matters:

- The **source** verifies its own construction: it recomputes the `layered_route_root` from the
  hop list it selected and checks it against the root it places in the outer header. The
  `commitment` is recomputed over the same list as a **self-consistency** value — the source
  holds every input, so it can recompute it, but there is **no second commitment value to
  compare it against**, and the check is against nothing. The source MUST therefore treat a
  mismatch between its recomputed root and its header's root as a construction abort, and MUST
  NOT treat the recomputed commitment as a value to be checked against anything.
- Each **relay** verifies **its own leaf**, not the commitment: it recomputes its `hop_leaf`
  from its own gateway id and the `transport_vector_root` field of its own hop record (§2.7.2,
  §3.2 step 13), and checks it against the `layered_route_root` in the outer header. A relay
  cannot recompute the root — it holds only its own leaf — so "the commitment check" at a relay
  is a **root check against one leaf**.
- The **destination** verifies the descriptor/header consistency, not the commitment: it
  compares the descriptor's `route_id`, `message_id`, `dest_ephemeral_public` and
  `layered_route_root` (§2.7.4) with the outer header's copies.

A relay MUST NOT forward an envelope whose commitment check fails, and MUST NOT distinguish the
failure to the sender.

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
  deterministic route selection of RFC-0856 (§8 Route Construction via DRS), which **any node
  that knows the DRS inputs** can recompute — and this RFC does not say who knows them (A13); the mission-scoped onion domain of §7, which is the destination's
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
length prefixes: every length is implied by the structure the field appears in. **The onion's
dependence on the carrier's framing (stated in v1.4.6).** Because the onion carries no length of
its own, it **MUST occupy the whole payload of the carrier envelope** that carries it: the
onion is the DOT envelope's payload and nothing else, and the DOT envelope's **transport framing** (RFC-0850 §8.7.2's `frame_len`) delimits it —
**not a length field inside the envelope**, because RFC-0850's `DeterministicEnvelope` has no
length field: it is a fixed 282-byte structure, and the length that delimits it is one layer
up, in the transport frame (and, in the text-mode DOT transport, not even a numeric field at
all). (Corrected in v1.9.0: v1.8.0 said "the DOT envelope's own length field (RFC-0850)",
naming a field that does not exist.) A carrier message that carries an onion followed by trailing bytes is
malformed, and a peer MUST treat the trailing bytes as part of the onion rather than as a
separate item. This is why the hop MAC's `payload_blob_length` is defined as "the length of the
byte string that followed this hop's 354-byte record in the received envelope" (§3.1 step 2k):
the blob's end is the end of the carrier payload, and there is no other source for it.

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
| 96     | 2      | `protocol_version`      | `u16`      | Onion protocol version (§2.7.6); `0x0105` for this revision                     |
| 98     | 2      | `hop_count`             | `u16`      | Number of relay hops in the route (2 to 8)                                      |
| 100    | 32     | `dest_ephemeral_public` | `[u8; 32]` | Destination layer's ephemeral public key (§3.1 step 1b, §2.7.4)                 |
| 132    | 32     | `route_nonce`           | `[u8; 32]` | The source's per-route-instance nonce (§2.1); binds the route id to this source |
| 164    | 8      | `freshness_witness`     | `u64`      | This message's per-route counter (§10.1); the relay's replay high-water mark    |

**The `route_nonce` field is new in v1.4.0** and replaces the `transport_vector_root` that
occupied offset 132 in v1.3.x. The field's width is unchanged, so the header is still 172
bytes and every size formula in §2.7.7 and §3.4 Protocol Bounds is unchanged — but the
**contents** of the header changed, so the wire protocol version changed to `0x0104`
at that revision — and to `0x0105` across v1.4.2 and v1.4.3 (§Compatibility)
(§2.7.6).

**The header size is 172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8.

**What the header does not carry, stated once.**

- The **route commitment** does **not** travel on the wire, in any revision. It is a construction-time
  artifact of §2.6 Route Commitment, computed by the source over the hop list it selected; no
  party on the path can recompute it, so putting it in the envelope would authenticate a value
  nobody could check. The header carries the `layered_route_root` instead, which the relay and
  the destination **can** check (§2.6, §3.2 step 13).
- The **per-hop inclusion paths** are not header fields. They live in the hop record (§2.7.2)
  and nowhere else.
- The **hop index** is not a header field. It lives in the hop record (§2.7.2) and nowhere else.

**The protocol version is at offset 96, not at offset 0.** The version is the **fourth** field
of the header (`route_id`, `message_id`, `layered_route_root`, `protocol_version`), and a peer
reads it at a fixed offset (§2.7.6). A peer MUST check that the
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
  (§3.2 step 12), and it forwards the envelope to that gateway. The exit therefore knows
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
| 34     | 32     | `transport_vector_root` | `[u8; 32]`  | Transport vector root of this hop, computed over that hop's transport vector as §2.7.2 pins it                                                                                        |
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

**What the block carries, stated once (added in v1.3.2, corrected in v1.4.9).** The block
carries **two** things, and they come from different places and describe **different hops**:
the **next** hop's gateway id, and **this** hop's own forwarding transport vector. (v1.4.8's
topic sentence said "two things about the **onward hop**", and a reader who took it at face
value would have modelled the block as describing the _next_ hop's transport and written a
relay that resolved the next hop's transport from it. It is the opposite: the transport
vector is **this** hop's own, and the **next** hop is named by its gateway id.)

- `next_gateway` is the **next hop's** gateway id. At the **exit** hop there is no next relay:
  the next hop is the **destination**, and `next_gateway` is the destination's gateway id.
  The exit learns the destination's gateway id from this block and forwards the envelope
  there (§3.2 steps 12 and 16).
- **The relay MUST check that the transport vector in this block hashes to the
  `transport_vector_root` in this hop's own hop record** (stated in v1.4.6). The two are the
  same object seen twice — §2.7.2 pins the root as the BLAKE3-256 of exactly these five
  fields — and the relay holds both, so it can compare them. A2 asserts that they agree; this
  is the check that discharges A2 at the relay. A relay that finds a mismatch MUST drop the
  envelope. v1.4.5 required nothing either way, so one implementation verified and dropped
  mismatches while another forwarded over a transport the route commitment never bound.
- The transport fields are **this hop's own forwarding transport** — the transport this hop
  uses to forward onward, and the same vector the route's hop leaf binds (§2.6). The relay
  does **not** take the next hop's transport from this block; it takes the transport it
  forwards over, and the root it checks its leaf against from its own hop record
  (§2.7.2, §3.2 step 13).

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
- The code's `peel_layer` **never performs the transport-vector-root check** that this
  subsection requires: it parses the transport vector out of the instruction block but does
  not compare it against the `transport_vector_root` in the relay's own hop record, and it
  does not even read that field. **The code is not conformant with the check above.**
  (Corrected in v1.15.0: this list omitted the omission.)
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

**The payload MAY be empty (stated in v1.4.6).** `payload_length` MAY be **0**, and a
zero-length application payload is a **valid** envelope: the descriptor is then 132 bytes and
the destination layer is 148 bytes, which is the exit's minimum (§3.2 step 14). v1.4.5 stated
a maximum payload (§3.4) and no minimum, so an implementer had to decide whether an empty
message was legal. It is. The destination MUST deliver a zero-length payload as an empty
payload, not as an error.

**Where it travels.** The descriptor is the plaintext of the **destination layer**, the
innermost AEAD operation of the onion, keyed by `dest_key` and nonce
`nonce_destination` (§3.1 step 1). It therefore travels **encrypted**, at the bottom of the
layered payload blob (§2.7.5). The exit relay peels its own layer, forwards what it peeled,
and never sees the descriptor's plaintext.

**The bytes the destination receives (stated in v1.4.8).** The destination's input is
**exactly the byte string the exit forwards**: the **172-byte outer header** followed by the
**still-encrypted destination layer** — the ciphertext and its 16-byte tag — and nothing else.
The gateway forwards the onion's bytes **verbatim** inside a carrier envelope and MUST NOT parse
or alter them (§2.7's rule that the onion occupies the whole carrier payload). The
destination's **values** — the ones it uses — are the outer header's `route_id`,
`message_id`, `dest_ephemeral_public` and `layered_route_root`, together with the
descriptor's copies of all four, **plus the header's `hop_count`** (the route length), which
it reads but does not cross-check (the descriptor carries no copy of it).

**What the destination receives.** The whole **172-byte outer header** — the destination is
handed exactly the byte string the exit forwards, so every header field is in its input —
**plus the descriptor**, once it has opened the destination layer (the route commitment does
not travel on the wire in any revision). Of the header, it **uses five values**:

1. the outer header's `route_id`;
2. the outer header's `message_id`;
3. the outer header's `dest_ephemeral_public`;
4. the outer header's `layered_route_root`;
5. the outer header's `hop_count` — the **route length**, which is public (§2.3, §2.7.1). The
   destination **reads** it and MUST NOT **check** it: the bound of 2 to 8 is a relay's check,
   and the destination layer's AAD does not bind `hop_count` (§3.2's destination step 8).

(Corrected in v1.5.0: v1.4.9 said "exactly three things" and listed three, while the
paragraph above it named **four** header fields and §3.2's destination steps 1 to 3
cross-check **four** of them. A test asserting "exactly three" contradicted the procedure.
**Corrected again in v1.11.0**: the text said "exactly **four** header values", which was
still wrong — the destination receives the whole header, and `hop_count` is a fifth value it
uses, and which §2.3's and §3.2's tables already gave it.)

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

For the maximum route (`H = 8`) and the maximum payload (65536 bytes) the envelope would be
**68816 bytes**, which exceeds every **finite** carrier ceiling RFC-0850 defines (Webhook and
QUIC are listed as "Unlimited" — §2.7.7).

**Whether that maximum is constructible depends on the route's carriers (corrected in
v1.6.0).** §2.7.7 caps the payload at `MAX_PLAINTEXT(route)`, and the `min` is taken over the
route's **finite** ceilings only. So there are **two** maxima, and a document that quotes one
of them as _the_ maximum is wrong:

- **On a route with at least one finite carrier** — every route a real deployment builds, since
  RFC-0850's "Unlimited" carriers are the exception — the payload is capped by the
  tightest finite ceiling, and the largest value any carrier permits at `H = 8` is Matrix's
  **61974** bytes (Vector 13). The **largest constructible envelope on such a route is 65254
  bytes** — Matrix's 65536-byte ceiling minus the 282-byte DOT overhead.
- **On a route whose hops are all unbounded** (Webhook, NativeP2P, QUIC and TCP), §2.7.7 applies the
  **protocol maximum of 65536 bytes**, and the **68816-byte envelope is constructible** after
  all.

(v1.5.0 said the 68816-byte maximum "is not constructible" and published 65254 bytes as _the_
largest constructible envelope. That was **false on the document's own terms**: §2.7.7's rule
about an all-unbounded route makes 68816 constructible, and a test that asserted 65254 as the
maximum would fail against a conforming all-unbounded route.) §2.7.7 states
the bound that keeps an envelope inside its carrier's ceiling and what a source does when the
bound is exceeded.

#### 2.7.6 Protocol version and version gating

The outer header's `protocol_version` field (offset 96, §2.7.1) is the **onion protocol
version**: a `u16`, big-endian, whose value is `0x0105` for this revision (major 1, minor 5).
The encoding is `(major << 8) | minor`.

- A peer MUST read the version **before any decryption**. The field is at a fixed offset, so
  the peer first checks that the envelope is at least 100 bytes long, then reads the two bytes
  at offset 96.
- A peer that does not implement the version MUST drop the envelope and MUST count it as an
  **unsupported-version drop** — a distinct outcome from a MAC failure, a commitment failure
  or an oversize drop.
- **The version field is bound by no key and no MAC (stated in v1.7.0).** The
  `protocol_version` is in **three** of the header's uncovered fields (§10.1): no AAD
  contains it, the hop MAC's preimage does not contain it, and the destination's descriptor
  does not carry it. **The version gate is therefore a cleartext gate**, and an active
  attacker who rewrites the version to a value the peer does not implement makes the peer
  **drop** the envelope — a denial of service that costs the attacker two bytes and no key
  material. It is **not** a forgery vector: a rewritten version never makes an envelope
  **accepted**. The gate's other failure mode is the **downgrade** the field exists to
  prevent, and it is **not** protected: a future peer that implements more than one version
  can be downgraded by the same two-byte rewrite. **A peer MUST NOT treat the version field
  as an authenticated statement** — it is a hint about how to parse the envelope, and the
  only authenticated facts about the envelope are the ones the hop MAC and the AEADs
  cover. (Binding it would mean changing the hop MAC's preimage and every AAD, which is a
  **wire change** and is therefore carried to §Future Work rather than made here.)
- The version a peer MUST accept is the one it implements. A v1.4.2 peer accepts
  `0x0105`. It MUST NOT accept a version it does not implement, and MUST NOT attempt to parse
  the rest of the envelope.
- **§Compatibility's version-gated drop keys off exactly this field** — the onion's own
  `protocol_version` at offset 96 of the outer header. No other field, and no other field of
  another envelope, is the onion's version.
- The RFC-0850 carrier envelope has its **own** `version` field, and it is a **different**
  field with a **different** meaning: it versions the DOT envelope, not the onion inside it.
  The onion's version gate MUST NOT key off the carrier's. An implementation MUST NOT use
  **RFC-0871's carrier-envelope version check** for this purpose: that check is over the
  carrier envelope, and using it as the onion's gate would accept a v1.2.0 onion inside a
  current carrier envelope and mis-parse it. (Corrected in v1.9.0: v1.8.0 cited
  `NodeEnvelope::verify_version` by name, and **RFC-0871 defines no such symbol** — its version
  handling is prose, not that entry point.)

#### 2.7.7 Carrier ceiling, the oversize rule, and fragmentation

RFC-0850 defines a per-carrier maximum payload (`max_payload_bytes`) in **two** tables: its
**§8.5** ("Carrier-Specific Fragmentation"), which lists **244 bytes (BLE)**, 256 (LoRa), 512
(IRC), **2000 (Discord)**, 4096 (Telegram), **40000 (Slack)** and 65536 (Matrix, Nostr, Signal,
WhatsApp, WebRTC), and its **platform table**, which is where **NativeP2P** and **TCP** live.
**This RFC uses §8.5's values where the two tables disagree** — the two disagree about
**BLE**, which §8.5 gives as 244 bytes and the platform table as 512. **Four carriers have no
finite ceiling**: **Webhook, NativeP2P, QUIC and TCP** are listed as "Unlimited".

**The platform table adds three more byte-valued ceilings, and they are covered by this
section's rule (stated in v1.9.0).** v1.8.0's version of this paragraph named only the
platform table's two **Unlimited** carriers, and did not account for the rest of it. The
platform table states three further ceilings in **bytes** — **Twitter (~206 bytes)**, **Bluesky
(~221 bytes)** and **UDP (65535 bytes)** — and the rest in **characters** (QQ 2000, WeChat
2048, Reddit 10000, DingTalk 20000, Lark 30000), which are **not** byte ceilings. Two
consequences follow, and both are stated here rather than left to the reader:

- **Five carriers are below the exclusion threshold at every permitted hop count** — **Twitter**
  (~206 bytes), **Bluesky** (~221), **BLE** (244), **LoRa** (256) and **IRC** (512) are all
  below the 1342-byte threshold at `H = 2`, and therefore at every `H`. All five are
  **excluded from onion routes**, and none of them **ever binds**. (Twitter's and Bluesky's are
  the two smallest finite ceilings RFC-0850 defines, so leaving them out of this rule would have
  let a route commit over a carrier that cannot carry a two-hop onion.)
- **UDP's 65535-byte ceiling is one byte below Matrix's 65536**, so **Matrix remains the
  largest finite byte ceiling** and the published `MAX_PLAINTEXT` figures are unchanged.
- **A ceiling stated in characters is not a byte ceiling.** This RFC derives its bound from
  **byte-valued** ceilings only, and a carrier whose limit RFC-0850 states in characters
  (QQ, WeChat, Reddit, DingTalk, Lark) is therefore **not** bounded by the `min` below. A
  source MUST separately check an envelope's size against such a carrier's limit before
  committing a route over it; the failure mode of not doing so is a **dropped message** at that
  hop, not a mis-delivery. (RFC-0850 §3.3 is the Deterministic
  Envelope, not the carrier table — the citation in v1.4.3 was wrong and is corrected here.
  **The counts and the carrier list are corrected in v1.8.0**: v1.4.9 said "**Two** carriers have
  no finite ceiling" and named two of them — **RFC-0850's two tables together list four**. The set matters: a
  route over NativeP2P or TCP is as unbounded as one over Webhook or QUIC, and §2.7.7's
  all-unbounded rule applies to it.)

**One number in RFC-0850 disagrees with itself, and this RFC uses §8.5's (stated in v1.8.0).**
RFC-0850's **platform table** gives Bluetooth a maximum payload of **512 bytes**, while
RFC-0850's **§8.5** gives BLE **244 bytes**. This RFC cites **§8.5** and uses **244** — and the
difference has no effect here, because **both** are below the 1342-byte threshold at the
minimum permitted route, so BLE is excluded from every onion route at either figure.
The DOT envelope itself occupies a fixed **282 bytes** of that budget (the serialized RFC-0850
`DeterministicEnvelope` without its payload).

**The bound.**

```text
DOT_OVERHEAD      = 282 bytes
ONION_OVERHEAD(H) = 320 + 370 * H                              -- everything but the payload

MAX_PLAINTEXT(route) = min over the route's hops i of
                       ( carrier_max_payload(i) - DOT_OVERHEAD - ONION_OVERHEAD(H) )
```

`carrier_max_payload(i)` is the ceiling of the transport named by hop `i`'s transport vector,
from the RFC-0850 **§8.5** table. For the largest **finite** carrier ceiling RFC-0850 defines
(65536 bytes) and the longest permitted route (`H = 8`), `MAX_PLAINTEXT` is **61974 bytes**.

**Which carriers the `min` runs over, and which one actually binds (stated in v1.4.6).** The
formula takes the minimum over **every hop of the route**, and the ceiling for hop `i` is the
ceiling of the transport named by hop `i`'s own transport vector — which is **hop `i`'s
forwarding transport**, the one it uses to forward onward (§2.7.3). Two facts make the rule
conservative rather than exact, and v1.4.5 stated neither:

- **The onion shrinks as it travels.** The full envelope travels on the **source → entry**
  link; every relay receives and forwards an **inner layer**, and the exit forwards only the
  destination layer (§2.7.5). A hop's own carrier therefore never carries the whole onion,
  and the per-hop ceilings do not bind as hard as the formula suggests.
- **The binding carrier is the source → entry link, and no hop's vector names it.** No hop's
  transport vector describes the transport the _source_ used to reach the entry relay, because
  that transport is a source-side fact and is not on the wire.

The rule is therefore a **conservative bound**: taking the minimum over every hop never
under-estimates the requirement, but it does **not** bound the source → entry link. **A source
MUST additionally check the envelope's size against the ceiling of the transport it is about to
use to reach the entry relay**, which it knows as a source-side fact. An implementation that
applies only the formula above can construct an envelope that exceeds the source → entry
carrier's ceiling; that envelope is dropped by the entry relay as an **oversize drop**
(§Error Handling), so the failure is a dropped message and not a mis-delivery — but the source
should not produce it.

**Two more rules about the `min`.** A carrier with **no finite ceiling** (Webhook, NativeP2P,
QUIC and TCP)
imposes no bound, so the `min` is taken over the route's **finite** ceilings only; if every
hop on the route is unbounded, the source's own payload limit governs — and that limit is
**65536 bytes**, the protocol maximum of §3.4. And `MAX_PLAINTEXT` **may be negative**: a
hop whose ceiling is below the route's overhead makes the route unusable, and the exclusion
rule below removes such a hop **before** the route is committed. (Corrected in v1.5.0:
v1.4.9 said the value was "**never negative**", which contradicted this section's own
published table in Vector 13, where the Discord carrier at `H = 8` computes to **-1562** and
a negative value is given a defined meaning — the route is inadmissible.) A source MUST NOT compute a
`MAX_PLAINTEXT` of zero or less and proceed: a `MAX_PLAINTEXT` of exactly zero means the
carrier can carry the onion and **no payload at all**, and the source MUST treat that hop as
**excluded by the same rule** rather than emit a message it must drop. (Corrected in v1.6.0:
v1.5.0 wrote the threshold's form here — "the exclusion threshold is therefore `>=`, not `>`"
— while the exclusion rule below said "**below**", so the two disagreed exactly at equality,
and equality is where the published thresholds sit: a carrier whose ceiling is exactly 1342
bytes at `H = 2`, or exactly 3562 at `H = 8`, was admissible under one rule and excluded
under the other. **One rule, one inequality**: a carrier whose ceiling is **≤**
`DOT_OVERHEAD + ONION_OVERHEAD(H)` cannot carry an `H`-hop onion **with any payload** and
MUST be excluded; equivalently, the route is admissible only when `MAX_PLAINTEXT(route) ≥ 1`.)

**What a source MUST do (drop, never truncate, never fragment silently).**

- A source MUST compute `MAX_PLAINTEXT` for the route before constructing an envelope.
- If the payload exceeds `MAX_PLAINTEXT`, the source **MUST drop the message**: it MUST NOT
  truncate the payload, MUST NOT emit a partial onion, MUST NOT shorten the route to make it
  fit without the route being re-selected and re-committed, and MUST NOT fragment the onion
  itself.
- A source MUST NOT select a hop whose carrier cannot carry the onion at all. **The threshold
  depends on the route's own hop count**: a carrier whose ceiling is **≤**
  `DOT_OVERHEAD + ONION_OVERHEAD(H) = 282 + (320 + 370 * H)` bytes cannot carry an `H`-hop
  onion **with any payload**, and such a transport MUST be excluded from onion routes by route
  selection (RFC-0856). For the minimum permitted route (`H = 2`) the threshold is **1342
  bytes**; for the maximum (`H = 8`) it is **3562 bytes**. (The inequality is **≤**, so a
  carrier whose ceiling is _exactly_ the threshold is excluded too — it could carry the onion
  and no payload, and a route with no payload is not a route.) A source MUST apply the threshold **for the route
  it is building**, and MUST NOT select a hop whose ceiling is below it — otherwise that route's
  `MAX_PLAINTEXT` is negative or zero and the source has no admissible payload at all.

**What a relay MUST do.**

- A relay MUST drop an envelope whose measured size exceeds the ceiling of the carrier it was
  received on, **before any decryption**, and MUST count it as an **oversize drop** — not as
  an attack, and not as a MAC failure. **What "measured size" means (stated in v1.4.6).** The
  relay measures **the onion's own bytes** — the byte string the transport handed it — and
  compares that against the carrier's ceiling. The carrier's ceiling is a budget for the
  **DOT envelope plus the onion**, because the DOT envelope occupies a fixed 282 bytes of it,
  so a relay MUST subtract those 282 bytes from the ceiling before the comparison. A relay
  that compared the onion's bytes against the **whole** ceiling would be 282 bytes laxer than
  the carrier actually is, and would accept an envelope its carrier could not carry; a relay
  that compared the DOT envelope plus the onion against the **onion-only** ceiling would be
  282 bytes stricter and would drop envelopes that fit. The bound the relay enforces is the
  **carrier's** ceiling minus the DOT overhead, which it learns from the transport it received
  the envelope on; it is **not** the source-side `MAX_PLAINTEXT(route)` of this section, because
  that bound additionally subtracts the onion's own overhead and the relay sees neither. The two bounds
  differ, and the relay's is the one that applies to it.
- A relay MUST drop an envelope whose declared `hop_count` is **less than 2 or greater
  than 8** (§3.4 Protocol Bounds), before any decryption. A relay MUST NOT forward an
  envelope whose `hop_count` is 1: at one hop the single relay is simultaneously the entry
  and the exit, so it holds the source's transport peer address and the destination, and
  §2.3's invariant does not hold (§3.4).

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
      §10.1 specifies — `BLAKE3-keyed(source_onion_secret,
      "ocrypt:onion:v2:message_id" || route_id || counter(u64 BE))`, a **keyed** digest under
      the source's secret (§3.1 step 1a), with the counter being this message's per-route
      counter — and the counter itself travels on the wire as the outer header's
      `freshness_witness` (§10 Replay Protection, §10.1)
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
      blob, and the relay learns it only by opening that blob (§3.2 step 14).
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
      tamper-proof: the header's `route_nonce`, `dest_ephemeral_public` **and
      `protocol_version`** are outside the MAC's coverage (§10.1) — the first is a no-op, the
      second fails only at the destination's AEAD, and the third is caught by the version
      gate —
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
   (§2.7.1, §2.7.6). If the envelope is shorter than 100 bytes, DROP it with
   `MalformedEnvelope { expected_min: 100, actual }` and the reason name
   `malformed_envelope`. If the peer does
   not implement the version, DROP the envelope with `UnsupportedProtocolVersion { version }`
   and the reason name `unsupported_version`. Do
   not parse the rest of the envelope.
   **The minimum lengths, in full (stated in v1.4.6).** v1.4.5 stated only the 100-byte floor
   for the version read, and the peel procedure's step 5 had no length guard of its own, so an
   implementer had to invent one. The floors are:

   | What the peer is about to do              | Minimum length                   | On a shorter envelope         |
   | ---------------------------------------- | -------------------------------- | ----------------------------- |
   | Read the version and the hop count        | **100 bytes**                    | DROP (`malformed_envelope`)    |
   | Read the whole outer header               | **172 bytes**                    | DROP                         |
   | Locate and read this hop's 354-byte record | **526 bytes** (172 + 354)       | DROP                         |
   | Read the record's `encrypted_next_hop` and the payload blob that follows it | **670 bytes** (526 + 128 + 16) — the floor for **this read**; the smallest **conforming** envelope is larger still (**1060 bytes** at the minimum route of 2 hops and a zero-length payload, §2.7.5), so an envelope between the two is malformed and is rejected by the AEAD at step 14 in any case | DROP |
   | Open the payload blob at a **relay** hop (§3.2 step 14) | **518 bytes** of plaintext, after decryption | DROP    |
   | Open the payload blob at the **exit** hop (§3.2 step 14) | **148 bytes** of plaintext, after decryption (the 132-byte descriptor plus the 16-byte tag) | DROP |

   A peer MUST check the applicable floor **before** the read it guards, and MUST NOT read
   past the end of the received envelope. Every one of these drops is a **malformed-envelope
   drop**, not an oversize drop and not a MAC failure (§Error Handling), and each one MUST
   raise `MalformedEnvelope { expected_min, actual }` with the floor that was violated and the
   length actually present, counted under the reason name `malformed_envelope`
   (§Operational Requirements → Monitoring). (Stated in v1.5.0: v1.4.9 prescribed the drop and
   the reason name but named **no error variant** for it, so the variant that carries
   `{ expected_min, actual }` was unreachable by any documented step and the §Error Handling
   table had no row for the most common malformed input.)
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
   **What "the protocol bounds" means here (stated in v1.11.0).** For a relay, the bound is
   the header's `hop_count`: it MUST be **2 to 8 inclusive** (§3.4), and an envelope whose
   `hop_count` is outside that range MUST be dropped with the variant
   `InvalidHopIndex { index: hop_count, max: 8 }` and the reason name `invalid_hop_index`.
   (v1.10.0's step 4 said only "the protocol bounds", with the range and the variant stated
   only in §2.7.7's bullet list — so the procedure step named neither, while the reason-name
   registry and §Error Handling both cited *this* step as the place the bound is enforced.)
   An envelope that exceeds the **carrier** ceiling is a different condition: it is dropped
   with `Oversize { measured, ceiling }` and the reason name `oversize`.
5. Locate this hop's record: it is the hop record carried in the cleartext with the
   envelope. If its relay_gateway is not **one of the gateway ids this relay is configured to
   serve as**, DROP the envelope with `GatewayIdMismatch { hop_index }` and the reason name
   `gateway_id_mismatch`. (Stated in v1.4.8: a relay process may terminate several
   gateway ids, so "this relay's own gateway id" was singular and left an implementer to decide
   whether a record naming any of the relay's ids is accepted or only one of them. A relay MUST
   accept a record whose `relay_gateway` equals **any** of its configured gateway ids and MUST
   drop one that equals **none** of them. The relay's own `transport_vector_root` in that same
   record must correspond to the gateway id it matched, because the relay's hop leaf is computed
   over the gateway id.)
   This hop's hop_index is the index field of that record; it is not an outer-header field.
   **The relay MUST also check that this hop's `hop_index` is not less than the header's
   `hop_count`** (stated in v1.4.8). If it is, DROP the envelope and raise
   `InvalidHopIndex { index, max: hop_count - 1 }` (§Error Handling), counted under the reason
   name `invalid_hop_index` (§Operational Requirements → Monitoring). (v1.4.7 required the
   error variant to be raised in exactly this situation but no step of the procedure performed
   the check, and step 14's exit test — "this hop's index is the exit" — had no defined outcome
   for an out-of-range index, because neither of its two branches could be true. The index is an
   input to the replay key and to the session key's info string, so an accepted out-of-range
   index produces relay state keyed on a hop the route does not have, and it breaks §2.3's
   invariant that the entry and the exit are different relays.)
6. REPLAY CHECK, in two parts. Both MUST happen before any decryption, so that a replay
   costs the relay no cryptographic work.
   a. FRESHNESS-WITNESS CHECK. The header's `freshness_witness` is this message's per-route
      counter (§10.1). If the relay holds a high-water mark for this (`route_id`,
      `hop_index`) and that mark is greater than or equal to the witness, DROP the envelope
      with `ReplayDetected { route_id, sequence: freshness_witness }` and the reason name
      `replay` (§10.2).
      A route the relay has no mark for is **not** a replay — the mark is absent, not zero
      (§10.2). The high-water mark is one counter per (route, hop), not a cache entry per message,
      so this check does not weaken when the cache is evicted.
   b. REPLAY-KEY CHECK. Compute
        replay_key = BLAKE3-256("ocrypt:onion:v2:replay" || route_id || message_id ||
                               hop_index(u16 BE))
      and check it against the relay's replay cache (§10 Replay Protection). If it is
      present, DROP the envelope with `ReplayDetected { route_id, sequence: freshness_witness }`
      and the reason name `replay`, and do not decrypt.
7. shared_secret = X25519(relay_private, ephemeral_public_key from this hop's record).
   If shared_secret is all zero (a small-order point), DROP the envelope with
   `InvalidSharedSecret { hop_index }` and the reason name `invalid_shared_secret`.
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
    32 bytes. On mismatch, DROP the envelope with `MacVerificationFailed { hop_index }` and
    the reason name `mac_failure`.

    The enumeration above is the whole preimage. A peer that omits a field — in particular
    the outer header's `layered_route_root` and `hop_count`, or the blob's length — computes
    a different MAC and drops every honest envelope. The normative definition is §3.1 step
    2k; this step restates it in procedure order.
11. Decrypt encrypted_next_hop with nonce_instructions → the 96-byte instruction block
    (§2.7.3). On failure, DROP the envelope with `InstructionDecryptionFailed
    { hop_index }` and the reason name `instruction_decryption_failure`.
    **The AAD is not optional and is the same one §3.1 step 2i used to seal the block**
    (stated in v1.4.8):
    `aad = "ocrypt:onion:v2:aad" || hop_index(u16 BE) || route_id || message_id || 0x01`.
    A peer that opens with an empty AAD opens **nothing** — every envelope fails here — and the
    shipped code does exactly that (live defect 6, in the code-defect enumeration in §Adversary Analysis).
    Check that the 16 padding bytes of the field are zero; if they are not, DROP the
    envelope with `InvalidInstructionBlock { hop_index }` and the reason name
    `invalid_instruction_block`. (The MAC already covers them; this is a protocol-violation
    check.)
    Check that the 26 reserved bytes of the instruction block are zero; if they are not,
    DROP the envelope with the same variant and reason name.
12. From the instruction block, read next_gateway and the transport vector. `next_gateway`
    is the next hop's gateway id — at the exit hop, the destination's. The transport vector
    is this hop's own forwarding transport, the one the relay forwards over. The transport
    vector root of this hop is the `transport_vector_root` field of this hop's own record
    (§2.7.2), which the hop MAC has authenticated; the instruction block does not carry a
    root (§2.7.3).
    **The relay MUST check that the transport vector it just read hashes to the
    `transport_vector_root` in its own hop record** (stated in v1.4.8, and required by §2.7.3):
    recompute `BLAKE3-256(transport_type(u16 BE) || domain_id || priority(u16 BE) ||
    bandwidth_class(u8) || censorship_score(u8))` over the block's five transport fields and
    compare it with the record's `transport_vector_root`. On a mismatch, DROP the envelope
    with `TransportVectorMismatch { hop_index }` and the reason name
    `transport_vector_mismatch`, and do not forward. (v1.4.6 stated this check in §2.7.3 and v1.4.7's procedure still did not
    perform it, so an implementation that coded the procedure as written forwarded over a
    transport the route commitment never bound — precisely the divergence §2.7.3's check
    exists to prevent. The two are now the same rule, stated in both places.)
13. Recompute this hop's leaf (BLAKE3-256("ocrypt:onion:v2:hop_leaf" || relay_gateway ||
    transport_vector_root)) from the two fields of this hop's own record, and verify the
    route commitment inclusion against layered_route_root (§2.6 Route Commitment); on
    mismatch, DROP the envelope with `CommitmentFailure { hop_index }` and the reason name
    `commitment_failure`, and do not forward.
14. Decrypt this hop's payload blob with nonce_payload → the plaintext of this hop's layer
    (§3.1 step 2j). **On failure, DROP the envelope with `DecryptionFailed { hop_index }` and
    the reason name `decryption_failure`** (stated in v1.13.0 — the step stated the AAD but
    not the variant, so the procedure carried no instruction for the protocol's most likely
    rejection). **The AAD is not optional and is the same one §3.1 step 2j used to seal the
    blob** (stated in v1.4.8):
    `aad = "ocrypt:onion:v2:aad" || hop_index(u16 BE) || route_id || message_id || 0x00`.
    What that plaintext **is** depends on the hop:

    - At a **relay** hop (this hop's index is not the exit), the plaintext is the next hop's
      hop record followed by the next hop's payload blob. The relay MUST check that the
      plaintext is at least 354 bytes plus 164 bytes — a whole hop record and the smallest
      blob a conforming envelope can contain, which is the exit's 148-byte destination layer
      plus its 16-byte tag — and MUST DROP the envelope otherwise, with
      `MalformedEnvelope { expected_min, actual }` and the reason name `malformed_envelope`. (v1.4.3 said "354 bytes
      plus 16 bytes"; a 370-byte plaintext cannot occur in a conforming envelope, and the
      looser bound let a malformed one be forwarded rather than dropped here.) The blob's length is the remainder of the
      plaintext; the relay MUST NOT need to parse the blob itself, because the next hop
      parses it.
    - At the **exit** hop (this hop's index is the exit), the plaintext is the
      **destination layer** (§3.1 step 1g) and nothing else. There is no next hop's record
      and no next payload blob. The exit MUST check that the plaintext is **at least 148
      bytes** — a 132-byte descriptor plus the 16-byte tag — and MUST DROP the envelope
      otherwise, with `MalformedEnvelope { expected_min, actual }` and the reason name
      `malformed_envelope`. The exit **cannot** check the exact length: the payload length is a field
      of the descriptor, and the descriptor is what the exit cannot open (§3.1 step 1g). The
      exact length is checked by the **destination**, which opens the layer, reads the
      descriptor's `payload_length` field and checks it against the length it received
      (§3.2, the destination's steps).
15. RECORD THE REPLAY STATE. Now that the hop MAC has verified **and the layer has
    opened**, insert replay_key into the relay's replay cache (§10 Replay Protection) and
    advance the relay's freshness high-water mark for this (`route_id`, `hop_index`) to
    `max(mark, freshness_witness)`, where `mark` is the mark before this envelope (§10.2).

    **This step runs after the layer check, and that ordering is required (changed in
    v1.4.2, after the round-8 crypto lens demonstrated the attack the earlier ordering
    permitted).** The v1.3.x text advanced the mark as soon as the hop MAC verified, and
    argued that the cost fell only on the sending source. It does not. The `message_id` is
    an **unkeyed** digest of public values in the v1.3.x construction, so a third party who
    has seen one envelope knows the route id and can compute the message id of any counter,
    derive the hop's session key from the relay's **public** key, and build an envelope whose
    hop **MAC verifies** — while its payload blob is garbage. Under the earlier ordering that
    envelope advanced the victim's mark to an enormous witness, and every later envelope on
    that route was dropped as a replay: a permanent denial of service against one source's
    traffic on one route, at the cost of one forged envelope. Advancing the mark only after
    the layer has opened removes it, because a forged blob never opens.

    The replay defence is unaffected: the mark is consulted at step 6a, **before** any
    decryption, so a genuine replay of a genuine envelope is still rejected without
    decrypting anything. An envelope whose mark was evicted and whose cache entry was
    evicted is decrypted once more before the cache catches it — that is the price, and it
    is the price of not letting a forged envelope write the relay's state.
16. Forward, via the transport vector from step 12:

    - At a **relay** hop: `outer_header || next hop's record || next hop's payload blob`.
    - At the **exit** hop: `outer_header || destination layer` — the exit forwards the
      **still-encrypted destination layer** to the destination's gateway id, and nothing
      else. The exit does not forward a hop record, because there is no next hop.

    **The relay does NOT check `next_gateway` against the next hop's record, and must not**
    (stated in v1.4.8). The next hop's record is **inside** the blob the relay has just
    decrypted, and it is **encrypted for the next hop** — the relay cannot read the next hop's
    gateway id without opening a layer that is not its own. A relay that tried would be
    performing the next hop's step 5. **The relay's own check of the next hop's identity is
    the `next_gateway` it forwards to**, and the next hop performs step 5 on what it receives.
    The relay MUST forward to the `next_gateway` in the instruction block it decrypted and MUST
    NOT attempt to verify it against the blob's contents.
    **The relay forwards BYTES, not re-serialized fields** (stated in v1.4.8). The outer header
    MUST be forwarded exactly as received, and the next hop's record MUST be forwarded as the
    **plaintext bytes the relay decrypted**, unmodified. A relay MUST NOT re-serialize the record
    from parsed fields: the next hop's `hop_mac` covers its own record's fields — including the
    96-byte `inclusion_path` with its zero-filled unused slots — and a re-serialization that
    drops or renumbers anything fails the next hop's MAC.
```

**The relay's own hop index.** Step 5 is where the v1.2.0 contradiction is resolved: the hop
index is a field of the hop record (§2.7.2) and of nothing else. §10 Replay Protection keys
the replay check on that index, and the outer header carries no index.

**The destination layer.** The exit relay performs steps 1–15 exactly as above. What it
recovers in **step 14** — not in step 10, which is the hop MAC check — is the **destination
layer**, still encrypted for the destination: not the payload. The exit relay therefore knows
the destination's gateway id (it is the next hop in the instruction block) and the payload
**contents** remain unknown to it. The exit forwards `outer_header || destination layer` to
that gateway (step 16), and the destination receives the outer header together with the
destination layer (§3.1 step 1h).

The **destination** opens the destination layer with its own static private key. It receives
the outer header together with the destination layer (§3.1 step 1h). Before opening anything it MUST check its `(route_id, message_id)` set for a duplicate
(§10.1) — the message id is a keyed digest, so no peer can recompute it, and the set is
exactly what the destination's replay defence is. **A hit at this pre-open check is a
REJECTION** (stated in v1.4.8): the destination MUST reject the envelope without opening the
layer and MUST count it as a duplicate — with `ReplayDetected { route_id, sequence:
freshness_witness }` and the reason name `replay`. What this check MUST NOT do is **insert** the pair —
the pair is inserted only after the destination's **step 6** has passed — that is, only after
the duplicate check of step 6 and only immediately before the payload is delivered. (Corrected
in v1.5.0: v1.4.9 said the insertion happened "after the destination's numbered steps 1 to 5
have all passed, that is, only immediately before the payload is delivered", and the two
clauses are **not** the same rule — step 6, the duplicate check, sits between them, so an
implementation that inserted after step 5 found the pair already in the set at step 6 and
rejected **every** envelope it accepted.) A pre-open check that inserted would let
a peer who knows the destination's static public key flush the set at will (§10.1).

```text
route_id, message_id = the outer header's route_id and message_id
dest_ephemeral_public = the outer header's dest_ephemeral_public       -- §2.7.1
dest_shared = X25519(destination_static_private, dest_ephemeral_public)
   If dest_shared is all zero (a small-order point), REJECT the envelope with
   `InvalidSharedSecret { hop_index: 0xFFFF }` and the reason name
   `invalid_shared_secret`.
dest_key = HKDF-BLAKE3(salt="ocrypt:onion:v2:destination", ikm=dest_shared,
                       info="ocrypt:onion:v2:destination" || route_id || message_id, length=32)
nonce_destination = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:destination", ikm=dest_key,
                       info="ocrypt:onion:v2:nonce:destination" || route_id || message_id, length=12)
descriptor = ChaCha20-Poly1305-open(dest_key, nonce_destination, destination_layer,
                         aad = "ocrypt:onion:v2:aad" || 0xFFFF(u16 BE) || route_id || message_id || 0x02)
   On failure, REJECT the envelope with `DestinationDecryptionFailed { route_id }` and the
   reason name `destination_decryption_failure` (stated in v1.13.0 — the procedure stated the
   open but not its failure, so the destination's one AEAD carried no instruction for the
   case that matters most to it).
```

The destination MUST then, before accepting the payload:

1. Check that the descriptor's `route_id` and `message_id` equal the header's. A mismatch means
   the header's copy does not match the layer's own copy — a malformed or substituted
   envelope.
2. Check that the descriptor's `dest_ephemeral_public` equals the header's.
3. Check that the descriptor's `layered_route_root` equals the header's (§2.7.4). This is the
   destination's consistency check: the descriptor's copy is authenticated, and the
   comparison authenticates the header's copy. The route commitment does not travel on the
   wire and the destination cannot recompute it (§2.6 Route Commitment).
4. Check that the descriptor's `payload_length` is the length of the remaining descriptor
   bytes.
5. **Check that the descriptor's `payload_length` does not exceed 65536 bytes** (§3.4), and
   reject the envelope if it does (stated in v1.4.8). The destination is the **only** party that
   knows the payload's length — the exit cannot, because the length is inside the descriptor it
   cannot open (§3.2 step 14) — so the destination is the only party that can enforce the
   maximum, and §3.4's "a larger payload MUST be rejected" said nothing about who rejects it.
   Without this check a peer holding only the destination's static public key can mint a
   destination layer declaring a payload of up to 2^32 − 1 bytes (§3.3, §10.1) and have it
   accepted. **The check MUST happen before the payload is buffered or delivered.**
6. Reject the envelope if it has already accepted this `(route_id, message_id)` pair
   (§10 Replay Protection), with `ReplayDetected { route_id, sequence: freshness_witness }`
   and the reason name `replay`.
7. **Insert the pair into the destination's set** (§10.1). The insertion happens **here**: after
   the duplicate check of step 6 and before the payload is delivered. A pair that fails any of
   steps 1 to 6 is **not** inserted; a pair that passes them and is then inserted is **spent**.
8. **The destination does NOT check the header's `hop_count`** (stated in v1.4.8). The bound of 2
   to 8 (§2.7.7) is a **relay's** check; the destination learns the route length (§2.3) but the
   length is not its concern, and the destination layer's AAD does not bind `hop_count`, so an
   out-of-range value in a minted layer is not something the destination can attribute to the
   source. The destination MUST NOT treat an out-of-range `hop_count` as a reason to reject an
   envelope whose descriptor checks all pass.

**What a failed check raises (stated in v1.5.0).** A rejection at **any** of steps 1 to 5 MUST
raise `DescriptorFailure { check }` (§2.4), where `check` is the **number of the step that
failed**, counted as §2.4's variant documents it: `1` for the `route_id` or `message_id`
mismatch, `2` for the `dest_ephemeral_public` mismatch, `3` for the `layered_route_root`
mismatch, `4` for the `payload_length` that is not the length of the remaining descriptor
bytes, `5` for the `payload_length` over 65536 bytes. The rejection is counted under the reason
name `descriptor_failure` (§Operational Requirements → Monitoring). (v1.4.9 named no variant
for any of these rejections, and its `DescriptorFailure` doc comment scoped the variant to
"steps 1 to 4" — a fifth check existed and had no variant at all.)

**The destination's version gate (stated in v1.4.8).** §2.7.6 requires a **peer** to read the
version before any decryption and to drop an envelope whose version it does not implement. The
destination **is** such a peer: it MUST read the version at offset 96, MUST drop an envelope
whose version it does not implement, and MUST count that as an `unsupported_version` drop. The
gate happens **before** the destination's pre-open duplicate check and before any decryption.
The destination is not given the rest of the header's contents it does not need, but the two
version bytes are at a fixed offset and cost nothing to read.

**What the destination is not given.** The destination receives the header's `route_id`, the
header's `message_id`, the header's `dest_ephemeral_public`, the header's
`layered_route_root` and the descriptor — and nothing else it can use. It is **not** given
the hop descriptors and **not** given the inclusion paths (§2.7.4), and it therefore cannot
learn the route, the relay identities or the route commitment.

**What the destination still cannot do.** It cannot recompute the route commitment, because
it does not hold the hop list, and it cannot learn the route. §2.6 Route Commitment states
what the commitment is and is not, and this list is the destination-side statement of it.

**Resulting per-hop knowledge property.** With the destination layer present:

| Party        | Learns                                                                                                                                                                                                                                                                                    | Does not learn                                                                         |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Entry relay  | its own hop record, the next hop, the **route length** (the cleartext `hop_count`), the transport peer address it received it from                                                                                                                                                        | the source's identity, the destination, the payload                                    |
| Middle relay | its own hop record, the next hop's gateway id, the **route length** (the cleartext `hop_count`), the transport peer address it received it from                                                                                                                                           | the source, the destination, the payload, the identity of the hops beyond the next hop |
| Exit relay   | its own hop record, the destination gateway id, the destination layer's ephemeral public key, the **route length** (the cleartext `hop_count`), the transport peer address it received it from                                                                                            | the payload, the destination's identity keys, the source, the earlier hops             |
| Destination  | the payload, the layered route root, the destination descriptor, the header's `route_id` and `message_id` (which it cross-checks against the descriptor's copies, steps 1 to 3 above), the destination layer's ephemeral public key, and the **route length** (the cleartext `hop_count`) | the source's identity — the envelope carries none — and the relay identities           |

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

| Bound                                   | Value                                     | Rule                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------------------- | ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Minimum hop count                       | 2                                         | A route with `hop_count < 2` MUST be rejected at construction and MUST be dropped at the relays. **The minimum is 2, not 1**: at `hop_count = 1` the single relay is simultaneously the entry and the exit, so it holds the source's transport peer address **and** the destination, and the §2.3 invariant — no relay possesses both source and destination information — is false for a permitted configuration                                                                                                      |
| Maximum hop count                       | 8                                         | A route with `hop_count > 8` MUST be rejected at construction and MUST be dropped at the relays                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Maximum payload size                    | 65536 bytes                               | The plaintext payload MUST NOT exceed 65536 bytes; a larger payload MUST be rejected                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Effective payload size                  | `MAX_PLAINTEXT(route)`                    | The payload MUST NOT exceed the carrier-derived bound of §2.7.7; the source MUST drop the message rather than truncate it                                                                                                                                                                                                                                                                                                                                                                                              |
| Instruction block                       | 96 bytes plaintext, 128 bytes on the wire | Fixed, as in §2.7.3                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Outer header                            | 172 bytes                                 | Fixed, as in §2.7.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Hop record                              | 354 bytes                                 | Fixed, as in §2.7.2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Destination descriptor                  | 132 + payload bytes                       | Fixed apart from the payload, as in §2.7.4                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Maximum envelope size                   | 320 + 370 × hop_count + payload           | Per §2.7.5; the **arithmetic** maximum is 68816 bytes (H = 8, payload 65536) and it EXCEEDS every **finite** carrier ceiling RFC-0850 defines. It is **constructible on a route whose hops are all unbounded** (Webhook, QUIC), where §2.7.7 applies the protocol maximum. On a route with any finite carrier the **largest constructible** envelope is **65254 bytes** (Matrix at `H = 8`, `MAX_PLAINTEXT` = 61974; 65254 + the 282-byte DOT overhead is exactly Matrix's 65536-byte ceiling). §2.7.7's bound governs |
| Maximum inclusion path                  | 3 slots (96 bytes)                        | Follows from the maximum hop count (`ceil(log2(8)) = 3`)                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Maximum high-water mark state per relay | 65536 routes                              | §10.2. At most 65536 **routes**, each holding at most 8 (route, hop) pairs — so at most 524288 pairs, 42 bytes each (21 MiB)                                                                                                                                                                                                                                                                                                                                                                                           |
| Maximum replay cache per relay          | 65536 entries                             | §10.2. At most 65536 entries of 32 bytes (2 MiB)                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

**Work bound.** A relay performs at most two AEAD operations (one instruction block of 96
bytes, one payload blob of at most **68290** bytes — the nested hop records and the
destination layer of the longest permitted route at the maximum payload, `354 × 7 + 132 +
65536 + 32 + 16 × 7` — plus at most one MAC verification per envelope), i.e. `O(MAX_PAYLOAD)`
work per received envelope, independent of anything the peer controls. The v1.3.x bound of
"65536 + 8×16 bytes" understated the payload blob by the size of the nested records it
carries. The source performs at most **`2 × hop_count + 1`** AEAD encryptions per message —
**17 at the maximum route of 8 hops** — of which at most `hop_count + 1` are over a payload
of at most `MAX_PAYLOAD` bytes: one destination-layer encryption (§3.1 step 1g),
`hop_count` instruction-block encryptions over 96 bytes each (§3.1 step 2i) and
`hop_count` payload-blob encryptions (§3.1 step 2j). (Corrected in v1.7.0: v1.6.0 said "at
most `MAX_HOPS + 1` AEAD encryptions", which counted only the destination layer and the
payload blobs and so understated the source's per-message work by nearly a factor of two.
`MAX_HOPS` was also used in that sentence and **defined nowhere** in this RFC; the bound is
the **8** of §3.4's table.) **Amplification (revised in v1.3.0 — the bound is now in bytes, not in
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
- **Conformance obligation (closed in v1.9.0).** RFC-0853 §1.1 described its HKDF as RFC 5869
  with HMAC-BLAKE3, and RFC-0853 §10 prescribed the `"ocrypt:onion:v1"` and
  `"ocrypt:nonce:v1"` domains that this section forbids. **That divergence was real and it is
  now resolved**: RFC-0853 was amended to **v1.2.0**, whose §1.1 defines HKDF-BLAKE3 as
  BLAKE3's extract-and-expand construction — the one this section specifies — and whose §10
  uses the `"ocrypt:onion:v2"` domains. **RFC-0853 v1.3.0 is the normative reference for this
  RFC's primitive** (v1.2.0 introduced the correction and v1.3.0 kept it), and an implementation MUST NOT use the `"ocrypt:onion:v1"` or
  `"ocrypt:nonce:v1"` domains, nor substitute an RFC 5869 HKDF. (Corrected in v1.9.0: this
  paragraph said the divergence was still open and that "RFC-0858 does not amend RFC-0853
  itself" — it did, in the same round.)
- **The panic path in the shipped implementation is not reachable from the onion path.** The
  shipped `hkdf_blake3` asserts that the requested output is at most 8160 bytes
  (`crates/octo-network/src/ocrypt/mod.rs`); every derivation in this section requests 12 or
  32 bytes, so the assertion cannot fire on the onion path. The assertion is nonetheless a
  panic inside a Class A function and MUST be replaced by a fallible return in the code
  change (§Key Files to Modify); this is a code-quality obligation, not a live hazard in the
  protocol.

**The family, and its three kinds of member.** The family has **three kinds of member**, and
the table's `salt` column says which is which. A **family derivation** — a row whose salt
column reads "label" — uses a distinct ASCII label as **both** the salt and the leading bytes
of the info string. A **family derivation with a truncated salt** — a row whose salt column
reads "label truncated to 32 B" — is the same thing for a label longer than 32 bytes, and the
rule is the one stated below: the **salt** is truncated, the **info** is not. A **prefixed
hash** — a row whose salt column reads "—" — is a single BLAKE3
digest in which the label is a **prefix of the message**: it has no salt and no info string,
and it MUST NOT be run through the extract-and-expand primitive. (The **AEAD AAD prefix** row
is a **fourth** kind: it is not a derivation at all but a byte string that begins the
additional authenticated data (§3.1), and it is listed in the family because the same
exhaustiveness obligation applies to it.) The table is exhaustive
across **both** kinds, and the conformance obligation covers both: **every derivation in this
RFC uses a label from this table and no other**. (Corrected in v1.12.0: that sentence was read
as "every derivation is in this table", and it is not — five **unlabelled** `BLAKE3-256`
constructions sit outside it and are **not** members of this family: the `transport_vector_root`
(§2.7.2), the Merkle tree's internal node (§2.6), and the `relay_hash`, `transport_hash` and
`diversity_hash` (§2.6). They are single digests with **no label, no salt and no info string**,
they are **not** run through the extract-and-expand primitive, and they are **not** covered by
this table's obligation. The obligation's true scope is: **every derivation that carries a
label uses a label from this table and no other** — the table is exhaustive over the _labelled_
derivations.) `hop_index` is 2 bytes big-endian; `route_id`
and `message_id` are 32 bytes each; `epoch` is 8 bytes big-endian. (Corrected in v1.5.0:
v1.4.9 said "**Every** derivation uses a distinct ASCII label as **both** the salt and the
leading bytes of the info string", while six of the derivations the same section tabulates are
prefixed hashes with no salt and no info string. An implementation that took the sentence as
the rule would have run the route id, the route commitment, the hop leaf and the replay key
through `HKDF-BLAKE3` — different route ids, different roots, different MAC preimages.)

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

| Purpose               | Label (ASCII)                        | Length | salt                    | ikm                        | info                                                                                                                     | Output       |
| --------------------- | ------------------------------------ | ------ | ----------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------ | ------------ |
| Hop session key       | `ocrypt:onion:v2:session`            | 23     | label                   | `shared_secret` (32)       | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`                                                                          | 32           |
| Payload nonce         | `ocrypt:onion:v2:nonce:payload`      | 29     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`                                                                          | 12           |
| Instructions nonce    | `ocrypt:onion:v2:nonce:instructions` | 34     | label truncated to 32 B | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`                                                                          | 12           |
| Hop MAC key           | `ocrypt:onion:v2:mac`                | 19     | label                   | `session_key` (32)         | label ‖ `hop_index` ‖ `route_id` ‖ `message_id`                                                                          | 32           |
| Destination key       | `ocrypt:onion:v2:destination`        | 27     | label                   | `dest_shared` (32)         | label ‖ `route_id` ‖ `message_id`                                                                                        | 32           |
| Destination nonce     | `ocrypt:onion:v2:nonce:destination`  | 33     | label truncated to 32 B | `dest_key` (32)            | label ‖ `route_id` ‖ `message_id`                                                                                        | 12           |
| Ephemeral private key | `ocrypt:onion:v2:ephemeral`          | 25     | label                   | `source_onion_secret` (32) | label ‖ `hop_index` ‖ `route_id` ‖ `message_id` — **the destination's uses `0xFFFF` in place of `hop_index`**, see below | 32           |
| Route id              | `ocrypt:onion:v2:route_id`           | 24     | —                       | —                          | see §2.1 OnionRoute                                                                                                      | 32           |
| Route commitment      | `ocrypt:onion:v2:route_commitment`   | 32     | —                       | —                          | see §2.6 Route Commitment                                                                                                | 32           |
| Hop leaf              | `ocrypt:onion:v2:hop_leaf`           | 24     | —                       | —                          | see §2.6 Route Commitment                                                                                                | 32           |
| Replay key            | `ocrypt:onion:v2:replay`             | 22     | —                       | —                          | see §10 Replay Protection                                                                                                | 32           |
| AEAD AAD prefix       | `ocrypt:onion:v2:aad`                | 19     | —                       | —                          | label ‖ `hop_index` ‖ `route_id` ‖ `message_id` ‖ `purpose`                                                              | 19 + 67 = 86 |
| Message id            | `ocrypt:onion:v2:message_id`         | 26     | —                       | —                          | see the note below                                                                                                       | 32           |
| Cover domain key      | `ocrypt:onion:v2:cover_domain`       | 28     | —                       | —                          | see the note below                                                                                                       | 32           |

**The destination's ephemeral uses `0xFFFF` where the table says `hop_index` (stated in
v1.6.0).** The table's `Ephemeral private key` row gives the info string as
`label ‖ hop_index ‖ route_id ‖ message_id`, and that is the **hop** ephemeral. The
**destination's** ephemeral (§3.1 step 1a) uses the same label and the same `route_id` and
`message_id`, but **`0xFFFF(u16 BE)` in place of the hop index** — because the destination is
not a hop and has no hop index. **`0xFFFF` is chosen precisely because no hop index can equal
it**: `hop_count` is at most 8, so every hop index is at most 7. An implementation that
derived the destination's ephemeral with a hop index — `0`, or the exit hop's index — would
derive a **different** ephemeral, and every message to the destination would fail at the
destination's AEAD with no diagnostic.

**The separation is carried by a VALUE, not by a LABEL (stated in v1.7.0).** The
destination's ephemeral shares the hop ephemerals' label, salt, ikm and the tail of its info
string, and the **whole** of the separation is the two bytes where the hop index sits. That
is safe today, because §3.4 bounds `hop_count` at 8 — but a value separation breaks
silently when the bound moves, and §3.4's hop-count bound is the kind of number a future
revision may raise. **The rule this RFC therefore carries: `hop_count` MUST NOT exceed
65534 while the destination's ephemeral is separated by the reserved value `0xFFFF`.** A
revision that raises the bound MUST give the destination its own label and its own salt
instead. (The same applies to the destination layer's AAD, whose `0xFFFF` is likewise a
reserved index value; its purpose byte `0x02` already separates it from the hop AADs.)

**Six members of the family are not extract-and-expand derivations.** They are listed here so
that the family is **exhaustive**, and an implementation MUST NOT run any of them through the
extract-and-expand primitive.

- **The route id** — `BLAKE3-256` over the label and the preimage of §2.1.
- **The route commitment** — `BLAKE3-256` over the label and the preimage of §2.6.
- **The hop leaf** — `BLAKE3-256` over the label and the preimage of §2.6.
- **The replay key** — `BLAKE3-256` over the label and the preimage of §10.2.
- **The message id** — `BLAKE3-keyed(source_onion_secret, …)` over the label and the preimage
  of §10.1, a **keyed** digest.
- **The cover domain key** — a `BLAKE3-256` over the label and the preimage of
  §Operational Requirements; the 28-byte label is not truncated, and the `domain_key` is its
  message.

**What this table is normative for (restated in v1.7.0).** For a **family derivation** — a
row whose salt column reads "label" or "label truncated to 32 B" — this table is normative
for the **label**, the **salt**, the **ikm** and the **info string**. §3.1 and §3.2 restate those derivations in full, as a
construction has to; **where a restatement disagrees with this table, the table wins**, and
an implementation MUST follow the table.

For a **prefixed hash** — a row whose salt column reads "—" — there is no info string here
at all, and the **preimage** is defined by the section that owns it and is **not** restated
here: §2.1 for the route id, §2.6 for the commitment and the leaf, §10.1 for the message id,
§10.2 for the replay key, §Operational Requirements for the cover domain key.

**Why the prefixed hashes' preimages are not restated here (corrected in v1.6.0).** A
repeated preimage is a second copy to drift: v1.5.0's version of the route-id bullet did
repeat it, and it repeated it **wrongly** — it named four of the preimage's eight fields, in
the wrong order, so an implementer who built from the table derived a different route id, and
therefore different session keys, nonces and MAC keys, and every envelope was dropped at the
peer's hop MAC. **The preimage of a prefixed hash is normative in the section that defines
it, and nowhere else.**

The **AEAD AAD prefix** row is not a derivation at all: it is a byte string that begins the
additional authenticated data (§3.1), and it is listed in the family because the same
exhaustiveness obligation applies to it. The `source_onion_secret` is the message id's key and
MUST NOT be used for any other derivation, and the `domain_key` is the cover domain key's key
and MUST NOT be used for any other derivation. (Restructured in v1.5.0: v1.4.9 explained only
the message id and the cover domain key as non-extract-and-expand, and left the route id, the
route commitment, the hop leaf and the replay key — four prefixed hashes it tabulates with a
"—" salt — with no statement of what they were.)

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

**The `TransportVector` of §5.2 is this RFC's own type, and it is not RFC-0856 §5.2's.**
RFC-0856 §5.2 defines `{ transport_type: u16, transport_class: u16, reliability_score: u32,
censorship_score: u32, cost_class: u32 }` — **no `domain_id`, no `priority`, no
`bandwidth_class`**, and a `u32` `censorship_score` where §5.2 has a `u8`. §2.7.2's
`transport_vector_root` is computed over **this RFC's** shape, so an implementation that
reads RFC-0856 §5.2 computes a different root. The divergence is named here because §2.7.2's
comment already distinguishes this RFC's per-hop root from RFC-0856 §5.3's route-level root of
the same name, and the underlying type divergence is the more fundamental of the two.

#### 5.2.1 Where this RFC's `TransportVector` comes from (stated in v1.4.7)

**This is not RFC-0851's `OverlayEndpoint`, and it is not RFC-0856's `TransportVector`.**
RFC-0851 §4 defines `{ transport_type: u16, endpoint_hash: [u8; 32], priority: u16,
bandwidth_class: u16, flags: u64 }` and RFC-0856 §5.2 defines the five-field vector above.
Neither is the struct §5.2 pins, and the differences are **not cosmetic**: they change the
bytes the `transport_vector_root` is computed over, and therefore the hop leaf, the layered
route root, the route id and **every derived key** (§2.6, §2.7.2). v1.4.6 named the type
divergence but did not say where the struct comes from, so an implementer had to guess.

| §5.2's field       | Type       | Source                                                                                           |
| ------------------ | ---------- | ------------------------------------------------------------------------------------------------ |
| `transport_type`   | `u16`      | RFC-0851 §4's `OverlayEndpoint.transport_type`, as-is                                            |
| `priority`         | `u16`      | RFC-0851 §4's `OverlayEndpoint.priority`, as-is ("lower = preferred")                            |
| `bandwidth_class`  | `u8`       | RFC-0851 §4's `OverlayEndpoint.bandwidth_class`, which is a **`u16`** there — see the rule below |
| `domain_id`        | `[u8; 32]` | **Source-local** — see below                                                                     |
| `censorship_score` | `u8`       | **Source-local** — see below                                                                     |

(Restated in v1.6.0: v1.4.9's §5.2 field comment called `domain_id` an "opaque, **published**"
value "that the source obtains from the gateway directory (RFC-0851)", while this table calls
it **source-local**. The two are not compatible, and an implementer had to guess which to
build. **This table is right**: RFC-0851 publishes no per-hop `domain_id` and no censorship
score, so this RFC fixes no provenance for either, and both are opaque source-local values.
§5.2's comment has been corrected to match.)

**The `bandwidth_class` width conflict is a rule, not a remark.** RFC-0851 types the field as
a `u16` and documents its range as 0 to 255. RFC-0858's `u8` is therefore the same quantity
**only while it is ≤ 255**, and the source MUST **reject** an endpoint whose
`bandwidth_class` exceeds 255 rather than truncate it, because truncating it would compute a
root that no longer matches the directory's value.

**The two source-local fields, and why that is safe.** RFC-0851 publishes **no** per-hop
`domain_id` (its one mention of the name is a DGP gossip-scope field, not a transport-vector
field), and neither RFC-0851 nor RFC-0860's `RelayScore` publishes a **censorship score** at
all. This RFC therefore **fixes no provenance for them**: they are **opaque, source-local
values**, and the source MUST hold each one **stable for the lifetime of a route** so that the
`transport_vector_root` it publishes stays the root of the vector it committed to.

**That the provenance is source-local does not break interoperability, and the reason is
§2.1's, not an accident.** The `transport_vector_root` is **on the wire**, in the hop record;
the relay recomputes its own `hop_leaf` from **that** field and its own gateway id (§3.2
step 13), so no peer ever needs to know how the root was computed. The route id is unique
per source and per route instance (§2.1's `route_nonce`), and **nothing in this RFC requires
two nodes to agree on a route id**. Two sources that choose different `domain_id`s or
censorship scores therefore produce different route ids for the same relay set — which is
already true of them for the `route_nonce`, and which changes nothing on the wire, because
neither value travels and neither is checked by anyone but the source that chose it. **A
future revision may want to bind these two fields to directory data; that is carried to
§Future Work as F14, and it is a change of the source's inputs, not of the wire.**

#### 5.2 Transport Selection

Transport vectors are selected during route construction:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(C)]
struct TransportVector {
    /// Transport type (per RFC-0850 platform types)
    transport_type: u16,
    /// Broadcast domain for this hop (BLAKE3-256 hash, 32 bytes). The preimage
    /// of that hash is **not specified by this RFC** (stated in v1.4.6): the
    /// field is an **opaque, source-local** value whose provenance this RFC
    /// does not fix (see §5.2.1: RFC-0851 publishes no per-hop `domain_id`),
    /// and the source MUST hold it **stable for the lifetime of a route** so
    /// that the `transport_vector_root` it publishes stays the root of the
    /// vector it committed to. Two sources that chose different `domain_id`s
    /// for the same hop would compute different transport vector roots — and
    /// therefore different route ids and different keys — which is why the
    /// field is carried in the vector rather than recomputed.
    ///
    /// (Stated in v1.6.0: v1.4.9's comment called the field an "opaque,
    /// published" value "that the source obtains from the gateway directory",
    /// while §5.2.1 called it **source-local** and argued from that. §5.2.1 is
    /// right — RFC-0851 publishes no per-hop `domain_id` — so the comment is
    /// corrected here and the table in §5.2.1 needs no change.)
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

**This is a transport-layer procedure, not an onion procedure (stated in v1.4.6).** v1.4.3
placed the pseudocode here without saying where the fallback list comes from, and there is
nowhere to put it: the hop record (§2.7.2) carries a `transport_vector_root` and no list, and
the 96-byte instruction block (§2.7.3) is **fully allocated** — `next_gateway`,
`transport_type`, `domain_id`, `priority`, `bandwidth_class`, `censorship_score` and a
26-byte reserved region that **MUST** be zero. There is no fallback list on the wire.

The procedure is therefore **the relay's transport policy**, taken from the **gateway
directory** (RFC-0851) or from local configuration — **not** from the envelope. A relay MUST
NOT expect a fallback list in the envelope and MUST NOT treat the absence of one as an error.
Two consequences follow, and v1.4.3 stated neither:

- **"Route reconstruction via DRS" is not something a relay can do.** A relay holds no hop
  list, no DRS inputs and no route id preimage; §2.1 requires the route id to bind the
  ordered hop list, and the relay cannot supply it. A relay whose forwardings all fail
  therefore **drops the envelope** and counts it as a transport failure. The DRS-based
  reconstruction in the pseudocode above is the **source's** remedy, at the next route
  construction, and it is listed here for that reason.
- **`OrrError::TransportFallbackExhausted { hop_index }` is raised by the transport layer, not
  by the onion path.** A relay's onion path never exhausts a fallback list, because it never
  reads one. The variant is retained for the transport adapter's use, and the
  §Error Handling table's attribution of it to the relay is corrected accordingly.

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
    // Note: a cover envelope is an ordinary envelope on a COVER ROUTE —
    // one whose route_nonce is disjoint from the live route's — and it MUST NOT
    // be emitted on the live route's id (§6.1). Its length follows the same
    // formula as a real envelope's, `320 + 370 x hop_count + payload`, and the
    // cover route's `hop_count` MUST equal the live route's, so that the cover
    // envelope's length is the same: a cover envelope of a DIFFERENT length
    // would be a size-analysis oracle, which is what an observer separates
    // cover from real traffic by (§Security Considerations, Traffic Analysis;
    // §Operational Requirements).
}
```

**The cover envelope carries no cover-specific field in this revision (stated in v1.4.5).**
v1.4.0's `CoverEnvelope` carried the comment "cover flag is encrypted in the innermost layer,
visible only to the destination", and that comment described a field this RFC **never
specified**: "cover flag" occurred exactly once in the whole document, and the flag was not a
field of the destination descriptor (§2.7.4), of the outer header (§2.7.1) or of the hop
record (§2.7.2). Two conforming implementations could have encoded it differently and no
published value could have caught it, because there is no cover-envelope vector at all. The
comment is **withdrawn** and the field is **not** part of the format. **How the destination
distinguishes a cover envelope from a real one — if it must — is not specified by this RFC**
and is carried to §Future Work as F12. Until it is specified, a cover envelope is an ordinary
envelope on a cover route, and the destination MUST treat it as an ordinary message.

**The cover traffic's identifier namespace (added in v1.4.0, corrected in the same
revision's review).** A cover envelope is an **ordinary envelope**: it MUST satisfy the same
§10.1 construction, so its `message_id` is the §10.1 **keyed** digest of **its own** route id
and its own counter, under the same `source_onion_secret`. No peer recomputes that digest —
the message id is keyed and the peer-side recomputation rule was withdrawn in v1.4.3 (§10.1,
§Error Handling) — so a cover envelope is accepted on exactly the same terms as a real one:
its hop MAC MUST verify and its `freshness_witness` MUST be above the receiver's high-water
mark. The namespace separation therefore comes from the **route**, not from a second digest:
the cover route's `route_nonce` MUST be disjoint from the live route's, so the cover route's
route id — and with it the cover route's `message_id` namespace and its replay keys — is
distinct from the live one. The source MUST NOT reuse a live `route_nonce` for a cover route,
and MUST NOT emit a cover envelope on the live route's id. The source MUST keep the cover
route's counter durable and separate from the live counter, for the same reason the live one
is durable: a counter that rewinds repeats a `message_id` and a `(key, nonce)` pair.

An earlier draft of this revision required the cover traffic to use "its own salt and label"
for its `message_id`. That was wrong and is withdrawn: a `message_id` that is not the §10.1
digest of a route id and a counter is rejected by every conforming peer, so every cover
envelope would have been rejected.

#### 6.2 Cover Traffic Generation

**The source** generates cover traffic based on:

- **Constant rate:** Minimum cover envelopes per time period
- **Proportional rate:** Cover traffic proportional to the source's own real message **rate**
  (not its volume — the quantity is a rate in messages per second)
- **Burst matching:** **not in this revision.** §6.3 specifies no burst model and no detection
  threshold, and the mapping table below gives `Burst { sensitivity }` **no cover traffic at
  all** in this revision, with `sensitivity` carrying no defined meaning. It is carried to
  §Future Work as F15. (Corrected in v1.9.0: v1.8.0's list offered burst matching as a
  supported mechanism, which its own mapping table two paragraphs below denies.)

```text
cover_rate = max(
    MIN_COVER_RATE,
    real_traffic_rate * COVER_RATIO / 10000
)
```

**The scale, and the rounding (corrected in v1.5.0).** `COVER_RATIO` is a **basis-point**
quantity, so the division by **10000** is part of the formula, not an implementation detail:
v1.4.9 printed `real_traffic_rate * COVER_RATIO` with no division, which — read against the
same section's statement that 10000 = 1.0× — is **four orders of magnitude** wrong. The
division is by integer division and the result is **rounded down** (floor), so a domain's
cover rate is never larger than the proportional term implies. `real_traffic_rate` is a
message count per second and `cover_rate` is a message count per second; the product is
divided by 10000 to restore the unit.

**The constants, their units, and who sets them (stated in v1.4.6).** v1.4.5 printed the
formula without saying what either constant is, in what unit `real_traffic_rate` is measured,
or over what period — so two gateways configured the same way could emit different cover
rates. They are:

- **`real_traffic_rate`** is the source's **real** message rate **per second**, measured over
  the preceding **60 seconds** — the rate window. It is a rate of the source's own messages,
  counted over the same window, and it is **not** the rate of the network's traffic.
- **`COVER_RATIO`** is the multiple of `real_traffic_rate` to cover, in **basis points**
  (10000 = 1.0×), so a value of `15000` means cover traffic is one-and-a-half times the real
  rate. It is the domain's `CoverPolicy::Proportional { ratio }` field (§2.5) and MUST be in
  the range **0 to 65535 inclusive** — the range of the `u16` that carries it. (Corrected in
  v1.4.9: v1.4.8 stated a range of 0 to 100000, and the upper half of that range is not
  representable in the field the range refers to, so an implementer would have had to clamp
  silently.) The unit is basis points: **10000 = 1.0×**, and the same convention appears in
  §2.5's field comment. Its **default is 0** — with no ratio configured, the proportional term
  is zero and only the floor applies.
- **`MIN_COVER_RATE`** is the floor, in **messages per second**, that the source emits even
  when it has no real traffic at all. It is the domain's `CoverPolicy::Constant { min_rate }`
  field (§2.5), and it MUST be in the range **0 to 1000000 inclusive** — the range of the
  §Operational Requirements table. Its **default is 0** — a source that is not configured for a
  floor emits no cover traffic below the proportional term.

**Which `CoverPolicy` selects which formula (stated in v1.4.6).** v1.4.5 defined the
`CoverPolicy` variants (§2.5) and mapped **none** of them onto the formula above, so the
variants were inputs to nothing. The mapping is now:

| `CoverPolicy` variant    | `MIN_COVER_RATE` | `COVER_RATIO` | Effect                                                                                                                                                                                                                                        |
| ------------------------ | ---------------- | ------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Constant { min_rate }`  | `min_rate`       | 0             | A fixed floor; the proportional term is ignored                                                                                                                                                                                               |
| `Proportional { ratio }` | 0                | `ratio`       | A multiple of the real rate, with no floor                                                                                                                                                                                                    |
| `Burst { sensitivity }`  | 0                | 0             | **No cover traffic in this revision** — §6.3 specifies no burst model and no detection threshold, so the variant has no defined behaviour here. It is carried to §Future Work as F15, and `sensitivity` has **no defined meaning** until then |
| `Disabled`               | —                | —             | No cover traffic at all; the source MUST NOT emit cover envelopes                                                                                                                                                                             |

The `Proportional` variant MUST take the **maximum** of the two terms above, so a domain that
configures `Proportional` with no floor emits no cover traffic while idle. **The cover rate is
a rate, not a schedule**: §6.3 says in terms that this RFC specifies no timing model and no
jitter, so a source MUST NOT assume that cover envelopes are emitted at any particular instant.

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
  from the same DRS inputs as a real route may have the **same hop set**, which is itself a
  distinguisher. A cover route must therefore be a **separate route instance**, and **the
  construction is specified in §Operational Requirements**: the cover route MUST have the
  **same `hop_count`** as the live route's and a **fresh `route_nonce`**, so it has a different
  route id, different keys, a different counter and a different replay namespace, and its
  envelopes are the **same length** as the live route's. (Corrected in v1.6.0: v1.5.0 required
  a **different** `hop_count`, which made every cover envelope a multiple of 370 bytes away
  from every real envelope and handed the observer a length oracle; and v1.4.9 still said here
  that "this RFC does not specify how a source produces one", which was stale — v1.4.7 had
  already specified the construction, and round 14's closure corrected the §Operational
  section's quotation of this sentence but not the sentence itself.)

  **The cover traffic is NOT indistinguishable, and this RFC does not claim that it is.**
  "Indistinguishable" is a property of a **deployment** at best, and this RFC states the
  properties it does provide: a cover envelope is **structurally identical** to a real one, it
  is the **same length**, and it travels on a **separate route instance** with its own keys
  and its own replay namespace. What it does **not** provide is timing indistinguishability, a
  matched size **distribution**, or a hop set that is distinct from the live route's — and an
  observer who correlates a cover envelope's route, its timing and its size against the real
  traffic can separate the two. §What This Protocol Does Not Do, item 3, **governs over this
  section**.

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

**What the protocol actually enforces (stated in v1.4.5).** v1.4.3 stated one sentence here
— "Routes within one mission domain MUST NOT be routable from another domain" — and **no
mechanism**, and defined four fields that no derivation in this RFC consumes. An implementer
reading this section had to guess both what the sentence meant and what the struct was for.

**The sentence is too strong as written.** The properties the protocol actually provides are
these three, and they are about **keys** and **route selection**, not about relays refusing
traffic.

1. **A route is scoped to a mission by its `route_id`.** §2.1 binds the `mission_id` into the
   route id preimage, and the route id is an input to every key derivation (§4.1). A route
   selected under one mission therefore has different session keys, nonces, MAC keys and
   message ids from a route selected under another, and **neither domain can open the
   other's layers**. This is the isolation the protocol provides. It is a property of the
   **keys**, not of the relays: a relay forwards any envelope whose hop MAC verifies, whatever
   mission it belongs to.
2. **A domain's route selection is not shared with another domain.** The `domain_key` SHOULD
   be the source's **sole** entropy input to route selection (§8), so that two missions over the
   same relay set do not select the same route and so that the relay set of one mission is
   not inferable from another's. Two domains with different `domain_key`s therefore select
   different routes over the same relays, and an observer who knows one domain's route cannot
   infer another's. (A route id is already unique per source per route instance — §2.1's
   `route_nonce` — so this is about **selection**, not about the identifier.)
   **Corrected in v1.4.9: v1.4.8 said MUST, and a MUST here is a requirement the source
   cannot discharge and a verifier cannot check.** This RFC does not specify the DRS input set
   (A13) and RFC-0856's selection is not required to accept a domain key at all, so the rule
   as a MUST was unsatisfiable. SHOULD keeps it a requirement of the construction without
   asserting a property of a selection function this RFC does not specify.
3. **A domain's participation thresholds are the source's to enforce.** `min_trust_score` and
   `min_transport_diversity` are constraints on **route selection**, not on relays: the
   source MUST NOT select a hop whose RFC-0860 `RelayScore.composite` is below
   `min_trust_score` — the threshold is in **composite points**, on the scale RFC-0860 §4
   defines, and not on a 0-to-1000 scale (§Operational Requirements) — and
   MUST NOT select a route whose transport diversity (§8's dimensions) is below
   `min_transport_diversity`. `cover_policy` selects the cover-traffic policy of §6 for the
   domain; it MUST NOT change the wire format, and a cover policy of one domain MUST NOT be
   observable by another.

**What is NOT provided, and is not claimed.** A relay does not know which mission an envelope
belongs to, and does not refuse an envelope on that basis: the envelope carries no mission id
(§2.7.1), and `mission_id` is not on the wire. An envelope of another domain is therefore
**relayed** by a relay of this domain — it is simply **unopenable** by anyone holding only
this domain's keys. If the requirement is that a relay must _refuse_ to carry another
domain's traffic, that needs a field on the wire and is carried to §Future Work as **F13**.

### 8. Route Construction via DRS

Onion routes are constructed using RFC-0856 deterministic route selection. The route MUST
have **2 to 8** hops (§3.4): at one hop the single relay would be simultaneously the entry
and the exit, and §2.3's invariant would not hold. Route selection maximizes diversity along multiple dimensions:

| Dimension      | Metric                           | Weight |
| -------------- | -------------------------------- | ------ |
| Transport type | Distinct carrier types           | 0.30   |
| Geographic     | Distinct regions                 | 0.25   |
| Trust source   | Distinct trust authorities       | 0.20   |
| Organizational | Distinct gateway operators       | 0.15   |
| Temporal       | Distinct gateway creation epochs | 0.10   |

**These weights are this RFC's own diversity objective, not RFC-0856's canonical scoring
function.** RFC-0856 §6.1's `ScoringWeights` scores five **different** dimensions — trust,
bandwidth, latency, censorship resistance and cost — and RFC-0856 does not define the five
diversity dimensions above. The two weight sets are separate: RFC-0856's chooses a route, and
the table above ranks the routes this RFC accepts by how well they spread the observer's
viewpoint. An implementation MUST NOT read RFC-0856 §6.1 as the source of these weights.

**Forbidden dependencies:** local randomness, wall-clock jitter, OS scheduler behavior, transport timing.

### 9. Route Rotation

Onion routes SHOULD rotate periodically. Rotation triggers:

- Elapsed epoch threshold
- Trust degradation of any relay
- Censorship detection at any hop
- Relay compromise suspicion
- Mission policy change

The **epoch's duration** is a network parameter (RFC-0850's logical clock, §5) and is **not**
specified by this RFC, **beyond the minimum in §Operational Requirements** (at least **1
hour**); the "elapsed epoch threshold" trigger means the route's
`route_epoch` (§2.1) is older than the current epoch.

**What rotation MUST do (stated in v1.4.5).** v1.4.3 listed the five triggers above and no
requirements, while the requirements themselves lived in three other sections — §2.1, §3.3 and
§10.1. An implementer reading §9 alone had a list of reasons to rotate and no rules for what
rotation _is_. They are these:

1. **A fresh `route_nonce`.** The source MUST draw a new 32-byte `route_nonce` for the new
   route instance (§2.1), from a CSPRNG, and MUST NOT reuse the old one. This is the step
   that makes the rotation safe: without it the new route id could equal the old one and the
   counter restart of §10.1 would repeat every `message_id` on the route.
2. **A new `route_id`.** The route id is derived from the preimage of §2.1, so a fresh
   `route_nonce` yields a fresh route id. The new route id MUST differ from the old one; a
   source that cannot guarantee that MUST NOT rotate onto the old route id.
3. **A re-key.** Every derived value — the session keys, the nonces, the MAC keys, the
   ephemeral private keys and the `message_id`s — is a function of the route id (§4.1,
   §10.1), so a new route id re-keys the route **completely**. A rotation that kept any
   derived value from the old route MUST be treated as a nonce-reuse defect.
4. **A counter restart at 0.** The new route id's counter starts at 0 (§10.1), and that is
   safe **only** because the route id is new. A source that rotates onto a route id it has
   used before MUST NOT restart the counter.
5. **A recomputed route commitment.** The commitment is computed over the new hop list
   (§2.6), and a commitment carried over from the old route MUST NOT be. **There is nothing to
   re-publish**: §2.6 states that the commitment **travels nowhere** and that **no peer
   recomputes it**, so it exists only inside the source's own route construction.
   (Corrected in v1.9.0: v1.8.0 said the commitment "MUST be re-published for it", which
   presumes a publication that the format does not have.)
6. **Invalidation of the old route's derived keys.** The old route's keys MUST be invalidated
   (§3.3 Key Freshness) when the epoch rotates, and the old route's counter store MUST be
   retained or discarded under the source's own policy, subject to §10.1's rule that a pruned
   nonce MUST NOT be reused.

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
  `BLAKE3-keyed(source_onion_secret, "ocrypt:onion:v2:message_id" || route_id || counter)` —
  a **keyed** digest under the source's secret, not an unkeyed digest of public values. It is
  **not** the DOT envelope identifier of RFC-0850; the DOT envelope identifier is a separate
  field of the transport envelope, and deriving one from the other is what made the two
  sections of this RFC contradict each other in v1.3.x.

#### 10.1 Message identifier uniqueness — the enforceable mechanism

**The requirement.** The source MUST NOT reuse a `message_id` within a route. This is not a
recommendation and it is not a bare MUST: v1.2.0 said "a per-route monotonic counter is the
recommended construction" and left the mechanism unenforced, which is a defect, because a
repeated `message_id` on a route reproduces that hop's ephemeral private key, its session key
and both of its nonces — which reintroduces exactly the `(key, nonce)` reuse that the v1.2.0
nonce separation removed, and makes the onion replayable.

**The mechanism (normative).** The source MUST generate `message_id` for a route as follows.

```text
message_id = BLAKE3-keyed(
    source_onion_secret,               -- the source's 32-byte secret (§3.1 step 1a)
    "ocrypt:onion:v2:message_id" ||    -- 26 bytes, ASCII
    route_id                     ||    -- 32 bytes
    counter (8 bytes, big-endian)       -- the per-route message counter
)
```

**The message id is a KEYED digest, and that is the point (changed in v1.4.3).** The v1.3.x
text derived the message id as an **unkeyed** digest of two public values, the route id and
the counter. That made the anti-replay namespace **forgeable**: anyone who had seen one
envelope knew the route id, could compute the message id of any counter they liked, could
derive that hop's session key from the relay's **public** key — the session key's derivation
binds the message id, the route id and the hop index, and all three are public — and could
therefore build an envelope whose hop **MAC verifies**. Two attacks followed, and the round-8
crypto lens demonstrated both:

- **Mark poisoning.** The forged envelope's payload blob is garbage, so under the v1.3.x
  ordering — which advanced the mark as soon as the MAC verified — it advanced the victim's
  mark to an enormous witness, and **every** later envelope on that route was dropped as a
  replay. One forged envelope, a permanent denial of service against one source's traffic on
  one route.
- **Set pre-emption.** The same forgery mints destination layers with attacker-chosen
  `(route_id, message_id)` pairs (§3.3's destination-layer limits), and the destination's
  duplicate set is keyed by exactly that pair, so the attacker could fill the victim's
  counters before the victim used them.

A **keyed** digest fixes both: only the source can produce a message id, so a third party
cannot mint a name in the source's namespace, cannot derive a hop session key for it, and
cannot forge an envelope that verifies. The relay's and the destination's replay state is
therefore keyed by values an outsider cannot compute.

**The price, stated.** A keyed digest cannot be recomputed by a peer, so the v1.4.1 rule
that "a verifier MUST recompute the message id from the header's `route_id` and
`freshness_witness`" is **withdrawn**, and with it §3.2's message-id check. No peer verifies
that the message id and the freshness witness correspond; that correspondence is a
**source-side** invariant. What the peers' defence actually rests on is the other half: the
message id is unforgeable, so the replay key and the destination's duplicate set cannot be
pre-empted, and the witness is compared against the relay's own high-water mark before any
decryption.

The source MUST place the **counter itself** on the wire, as the outer header's
`freshness_witness` field (§2.7.1, offset 164, 8 bytes big-endian):

```text
freshness_witness = counter
```

The witness is the freshness handle that a relay can high-water-mark (§10.2); the
`message_id` is the identifier that a relay and the destination use to key their replay
state. The two are the same number in two forms, and the source MUST place the counter of
the message it is emitting — never the counter of another message, and never a counter it
has not yet durably recorded (§10.1, property 2).

**The binding between the two values is a source-side invariant (v1.4.0, withdrawn in
v1.4.3).** v1.4.0 made it a normative MUST on any peer that holds the header: recompute the
message id from the header's `route_id` and `freshness_witness` and reject a header whose
message id is not that digest. It is **withdrawn**, because the message id is now a keyed
digest and no peer can recompute it — and because the rule was the thing that made the
namespace forgeable in the first place. The correspondence between the message id and the
witness is now guaranteed by the source's construction (§3.1) and by nothing else. The
peers' defence does not depend on it: the replay key and the destination's duplicate set are
keyed by the message id, which is unforgeable, and the witness is compared against the
relay's own mark. The rule was stated only in
§Test Vectors in v1.3.x, where it bound nothing; it is now a requirement of the protocol,
and it is the reason the construction below has **no alternative**.

The source MUST also maintain, **for each `route_id`**, a message counter with these
properties:

1. **Monotonic.** The counter for a route starts at 0 and increases by exactly 1 for each
   message the source emits on that route. It MUST NOT be reset while the `route_id` is
   unchanged.
2. **Durable.** The source MUST record the counter value in durable storage **before** it
   emits the message that uses it, and MUST NOT emit the message if the durable record
   cannot be written. A source that restarts MUST read the persisted counter and continue
   from the next value. A counter that resets to 0 on restart is a nonce-reuse bug, and the
   v1.2.0 text did not rule it out.
   **What the durable record holds (stated in v1.4.6).** The record holds the **counter value
   of the message most recently reserved** — the "last used" value — **not** the next value to
   use. The source reserves `N` (rule 5), derives the `message_id` from `N`, places `N` in the
   `freshness_witness`, and durably records `N` **before** emitting; the next message reserves
   `N + 1`. On restart the source reads `N` and continues from `N + 1`, so **no counter value
   is ever used twice**, and a crash between the durable write and the emission leaves `N`
   durably consumed — the source skips it rather than reusing it. The alternative convention,
   where the record holds the next value to use, would leave `N` unrecorded if the source
   crashed between reserving and writing, and the record therefore states the first
   convention: **the record is the value in use, and a value that is in the record is spent.**
   The first message on a route is therefore counter `0` with `freshness_witness = 0`, which
   is what the published vectors show (§Test Vectors, Vector 11).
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
5. **Exclusive.** The counter value MUST be **reserved atomically** before the source derives
   the `message_id` that uses it: **two concurrent emissions on the same route MUST NOT
   receive the same counter value.** (Added in v1.4.5.) Rules 1 to 4 are stated per message
   and say nothing about concurrency, so a source that reads the counter, derives the
   `message_id`, and writes the incremented value afterwards satisfies all four — and two
   concurrent emissions both take value `N`, both derive the same `message_id`, and therefore
   the same ephemeral private key, the same session key and the same `(key, nonce)` pair.
   That is the same catastrophic failure as a counter reset, reached by a different route. The
   reservation and the durable write MUST be **one atomic operation** from the counter's point
   of view: a compare-and-swap, a mutex, or a single-writer queue satisfies this; a plain
   read-then-write does not. A source that detects the collision MUST refuse to emit (see
   below), but detection is a backstop and not a substitute for exclusivity.

**There is no alternative construction (changed in v1.4.0).** v1.3.x permitted a source to
draw `message_id` from a CSPRNG with a persistent used-set. That alternative is **removed**,
for two reasons the round-5 review established: under it there was no counter, so the
normative requirement to put "the counter itself" on the wire as the `freshness_witness` was
unimplementable — the alternative could not emit a conforming envelope at all; and it
contradicted the verifier rule, because a CSPRNG `message_id` is not the digest the rule
computes, so the RFC simultaneously permitted and forbade the same construction. The
counter-based construction above is the **only** one, it supplies the freshness witness
directly. **It is not checkable by any verifier that holds the header** — the digest is keyed,
so a verifier that does not hold `source_onion_secret` can neither recompute it nor confirm
that the header's `message_id` and `freshness_witness` correspond. (v1.4.3 still said "it is
checkable by any verifier that holds the header", a residual sentence from the withdrawn
v1.4.1 rule; the withdrawal is stated above.)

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
mark is one 8-byte counter per (route, hop), so evicting cache entries does not, by itself, let a
replayed envelope through.

**How this interacts with the relay-side replay window.** The two defences are one mechanism
seen from two sides, and they are **not** equally strong:

- The **source-side** guarantee above is what makes the nonce-uniqueness argument hold. It is
  global to the route and it does not depend on any relay's memory.
- The **relay-side** defence has two parts (§10.2): the **freshness high-water mark**, which
  is per (route, hop) and survives cache eviction, and the **replay cache**, which is a bounded,
  evictable per-message cache. When a relay evicts a cache entry, the cache no longer
  recognises that replay — but the high-water mark still rejects any envelope whose witness
  is not newer than the mark. A replayed envelope carries the same `(key, nonce)` pairs as
  the original message, so it cannot be used to encrypt a **different** plaintext — the
  nonce-uniqueness argument survives the eviction — but the replayed message may still be
  delivered a second time to a destination that has evicted its own record of it.
- The **relay's** mark store MUST be **durable** (stated in v1.4.8), for the same reason the
  source's counter store is: a mark that is lost is a mark that can be re-used. A relay MUST
  persist a route's mark before it advances it, and a relay that loses its store MUST follow
  the loss procedure in §Operational Requirements — it MUST NOT silently continue as though the
  cache alone sufficed. A relay MAY keep the store in memory only if it accepts that a restart
  resets every route's replay defence to the cache-only state, and MUST record that it has done
  so.
- The **destination** therefore MUST also keep a **bounded, persistent set** of the
  `(route_id, message_id)` pairs it has accepted, and MUST reject a destination layer whose
  pair is already in that set. **When the pair is inserted, and which of the two duplicate
  checks binds (stated in v1.4.6).** The destination performs **two** duplicate checks and they
  are not the same check. The **first** is a pre-open check on the **cleartext header's**
  `(route_id, message_id)`, made **before any decryption** (§3.2's destination **preamble**, the pre-open duplicate check). It is a
  cheap rejection of a plainly replayed envelope, and because it reads unauthenticated bytes it
  is **advisory**: it MUST NOT on its own cause a pair to be inserted into the set, because a
  peer who knows the destination's static public key can put any pair it likes in the header
  and would otherwise flush the set at will. The **second** is the binding one: after the
  destination layer opens and the descriptor's copies of `route_id` and `message_id` have been
  checked against the header's (§3.2's destination step 1), the destination MUST reject the
  envelope if the pair is already in the set, and **MUST insert the pair only after every
  check of §3.2's destination steps 1 to 6 has passed** — that is, only after the duplicate
  check of step 6 and only when it is about to accept the payload. (Corrected in v1.5.0:
  v1.4.9 said "steps 1 to 5", which put the insertion **before** the duplicate check and made
  the destination reject every envelope it accepted.) A pair that fails a check is **not**
  inserted. A pair that passes every check and is then inserted is spent; the destination MUST
  NOT accept it a second time.
  **The set's entry format, its bound, and its eviction order (stated in v1.4.8).** An entry is
  the **64-byte pair** `route_id ‖ message_id`, and the set is bounded at **65536 entries**
  (4 MiB — §Operational Requirements). The destination has **no clock** — the epoch is not on
  the wire and the destination cannot recover it (§2.1) — so it **cannot** age an entry by
  time and MUST NOT pretend to: the eviction order is **insertion order**, oldest first, and
  the destination MUST track it. A destination that evicted by a timestamp it cannot obtain
  would be evicting by a value it guessed. **Evicting the oldest entry is the weakness this
  protocol has already named** (§10.1: an attacker who knows the destination's public key can
  mint a layer with an attacker-chosen pair and flush honest entries) — the bound makes the
  flush cheap, and **no ordering rule fixes that**; it is a stated limit of the construction,
  and the remedy is the destination's source authentication, which item F11 in §Future Work carries.
  **A rejection on either duplicate check MUST be counted under the reason name `replay`** and
  raised as `OrrError::ReplayDetected { route_id, sequence }`, where `sequence` is the
  envelope's `freshness_witness` (§2.4). **That set is writable by anyone who knows the destination's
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
   if the hop MAC verifies AND the layer opens: insert replay_key into replay_cache
```

This is **step 6** and **step 15** of the numbered relay procedure in §3.2 Decryption at Each
Relay, in that order: the check happens before any decryption, and the insert happens only
after the hop MAC has verified **and the layer has opened**. (v1.4.5's version of this
pseudocode and the bullet below said only "after the hop MAC has verified", which was the
pre-v1.4.2 wording and contradicted §3.2 step 15. The ordering matters: a relay that inserts
on MAC validity alone lets a forged blob — one that authenticates but does not decrypt — occupy
a replay-cache slot and advance the freshness mark, which is the permanent denial of service
that §3.2 step 15's reordering removed.) The `hop_index` in the replay key is the index of the relay's
own hop record (§2.7.2); it is not an outer-header field.

- The check MUST happen **before** any decryption, so that a replay costs the relay no
  cryptographic work.
- The insert MUST happen **only after** the hop MAC has verified **and the layer has opened**
  (§3.2 step 15). An unauthenticated peer MUST NOT be able to fill the relay's cache with
  entries of its choosing, which would let a peer evict honest entries and then replay the
  evicted envelopes; and a peer that authenticates but cannot decrypt MUST NOT be able to
  occupy a slot or advance the mark.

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
  (§3.2 step 6a).
- The relay MUST advance the mark **only after the layer has opened** (§3.2 step 15) — which
  is after the hop MAC has verified (§3.2 step 10),
  and then only to `max(mark, witness)`. A relay MUST NOT advance the mark for an envelope
  it dropped, and MUST NOT advance it on the strength of an unauthenticated witness: the
  witness is covered by the hop MAC (§3.1 step 2k), so a rewritten witness fails the MAC and
  the mark is left alone.
- The mark is **per (route, hop)**: at most one 8-byte counter plus the 32-byte `route_id`
  and the 2-byte hop index per known route and hop — **42 bytes per (route, hop) entry**. A
  relay MUST bound the number of routes it remembers (at most 65536 routes) and MUST evict the
  least recently used route's mark when the bound is reached. **What "least recently used"
  means, and what is evicted (stated in v1.4.8).** The bound is on **routes**, not on
  (route, hop) pairs, and a route's eviction removes **all** of that route's marks — every hop
  the relay kept for it — not one of them. "Least recently used" means the route whose **most
  recent** envelope activity is oldest; the relay MUST track that activity per route and MUST
  evict the route with the oldest such timestamp. The bound is on routes because a route's
  marks are only useful together: a mark for one hop of a route with no mark for the others is
  a partial defence, and keeping partial routes to fill a per-hop budget would be the wrong
  trade. **The state bound is therefore
  42 bytes per (route, hop) entry, not per route**: a relay that remembers a route's mark for
  each of that route's hops holds up to 8 entries per route, so 65536 routes is at most
  **21 MiB** of high-water state in the worst case and **2.625 MiB** (2752512 bytes, 2.75 MB)
  for a single-hop-per-route
  relay. (v1.4.3 stated "at most 2 MiB of high-water state" for 65536 routes, which is the
  _replay cache_ figure from the paragraph below and is wrong for the mark: 65536 routes times
  42 bytes is 2752512 bytes — 2.625 MiB, which v1.4.9 and v1.6.0 called "2.75 MiB" (that is
  the decimal megabyte figure) — and the mark is per (route, hop). The bound is corrected here and the
  number of routes a relay remembers is the normative limit; the byte figure is derived.) Evicting a route's mark lowers the relay back to the cache-only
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
v1.4.0).** The replay-cache lookup of step 6b happens **before** the hop MAC verifies,
because a relay that checked the cache only after the MAC would do the MAC's work for every
probe. The consequence is that a peer that presents an envelope with a chosen `message_id`
can learn, from the relay's behaviour — accepted, dropped, or dropped later — whether the
relay has previously seen that `message_id` on that route. The oracle is bounded: the
freshness high-water mark of step 6a is an O(1) check that rejects a replayed witness
**before** the cache is consulted, so the oracle only distinguishes "witness is newer than
the mark" from "witness is not"; it does not expose the cache's contents. A relay that must
not offer even that MUST consult the cache only after the MAC verifies, at the cost of doing
the MAC's work for every unauthenticated envelope. This RFC does not mandate that.

**State and its bound.** A relay's replay cache holds at most **65536** replay keys of 32
bytes each, i.e. at most **2 MiB** of replay state per relay, plus the associated insertion
metadata. A relay MUST evict entries when the cache is full. Eviction MUST be deterministic:

1. First, entries the route's **high-water mark has moved past** by **at least** the replay
   window `ORR_REPLAY_WINDOW` are evicted, oldest first. The predicate is exact: an entry
   whose witness is `e` is evictable on age grounds once the route's mark `m` satisfies
   `m >= e + ORR_REPLAY_WINDOW` — the mark has advanced **at least** `ORR_REPLAY_WINDOW`
   messages past the entry's witness. **The window is counted in
   MESSAGES, not in time** (corrected in v1.4.9). v1.4.8 gave this rule in two incompatible
   forms: a clock-based one here ("age exceeds the replay window, measured on the logical
   clock of RFC-0850") and a witness-based one in §Lifecycle Requirements, and the witness
   form was **vacuous** as written — an accepted entry's witness is by construction at or below
   the route's mark, so no accepted entry ever became "above the route's mark" and nothing was
   ever age-evicted, which meant the cache grew without bound. The rule is now stated once, and
   it is the **witness-based** one, because the relay has **no clock it shares with the
   source** and the protocol's determinism rules forbid relying on one. An entry is evictable
   once the route's mark has advanced **at least `ORR_REPLAY_WINDOW` messages** past the
   entry's witness.
2. Then, if the cache is still full, the oldest remaining entries are evicted, with the
   lexicographic order of the `replay_key` bytes as the tiebreaker.

**What the window's unit change does and does not affect.** The replay **defence** does not
weaken: §10.2 is explicit that the **high-water mark** — not the cache — is what rejects a
replay, and the mark is unaffected by the cache's eviction rule. What changes is the cache's
occupancy: a relay whose route advances quickly evicts sooner, and a relay whose route is
quiet keeps its entries longer. **`ORR_REPLAY_WINDOW` is a network value, and every relay
MUST use the network's** (§Operational Requirements).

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
`layered_route_root` and the `hop_count` (through the PREIMAGE of §3.1 step 2k), but **three**
of the header's eight fields are not covered: the `route_nonce`, the `dest_ephemeral_public`
**and the `protocol_version`**. (Corrected in v1.6.0: v1.4.9 and v1.5.0 said "**two**", which
is wrong — the header has eight fields and the MAC covers five. A reader who took the count
would conclude that the version is MAC-covered and could skip the version gate; it is not
covered, and **nothing protects it** — §2.7.6 says so in terms: the version gate is a
**cleartext gate**, and a peer MUST NOT treat the version field as an authenticated
statement.) The three uncovered fields are **not** equivalent, and no two accounts of them may
disagree:

| Uncovered field         | Effect of a rewrite                                                                                                           |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `route_nonce`           | **Nothing.** No receiver's computation changes, so the envelope is neither accepted as forged nor dropped (§below)            |
| `dest_ephemeral_public` | The **destination's** AEAD fails, so the envelope is dropped **at the destination**, after the whole route has been traversed |
| `protocol_version`      | The **version gate** rejects it (§2.7.6) — a cleartext gate, and a two-byte denial of service                                 |

None of them can cause an envelope to be **accepted** as forged: the values that matter for
acceptance are either inside the AEAD ciphertexts or bound into the `route_id` and the keys.
Header tampering is therefore a **denial-of-service vector at worst** — and for one of the
three fields not even that — and **never a forgery vector**, and it is stated as such.

**Rewriting the `route_nonce` is neither (corrected in v1.6.0, restated in v1.7.0).** The `route_nonce` is not an
input to any derivation the receivers perform: the receivers take the **header's `route_id`**
as given, and the `route_id` — which the `route_nonce` feeds into — is itself covered by the
hop MAC. A rewrite of the `route_nonce` therefore changes **nothing** that any receiver
computes: the MAC still verifies, the keys are unchanged, and the envelope is neither
**accepted** because it was forged nor **dropped** because it was broken. It is a **no-op**,
and the `route_nonce`'s role is the audit-hook question below, not a tampering one.

v1.3.x left **four** header fields uncovered, and two of them were exploitable: `hop_count`
and `layered_route_root` are the two inputs to the relay's route-commitment check (§2.6,
§3.2 step 13), and an attacker who rewrote them could void that check entirely. v1.4.0 puts
both into the hop MAC's preimage, which is why the remaining uncovered fields cannot
produce an accepted envelope. (v1.4.8 called them "innocuous" outright. They are not: both
are denial-of-service vectors against the destination, and the `route_nonce` is not an audit
hook — see below.)

**The `route_nonce` is NOT an audit hook, and no auditor can use it (corrected in v1.4.9).**
v1.4.8 said that the `route_nonce` was "the one uncovered header field with a **reader**",
because "an auditor who knows the route's public inputs uses the header's `route_nonce` to
confirm that the header's `route_id` is the one this source built". **That was false on the
document's own terms, and it contradicted §2.1.** Three of the route id's preimage fields —
the `mission_id`, the `route_epoch` and the `construction_timestamp` — are **neither on the
wire nor published** (§2.1), so an auditor who holds the header's `route_nonce` **cannot**
recompute the route id and therefore **cannot** confirm it. The nonce's only reader is the
**source**, which needs it to derive the route id it already knows.

**A relay does not need it and does not use it** — the relay keys all of its state by the
`route_id` — so rewriting the `route_nonce` costs an attacker **nothing at all**: no auditor
was relying on it and no relay reads it, and the envelope is **neither accepted nor dropped** —
a rewrite of it is a **no-op** (§above). The honest
statement of the field's role is §2.1's, and it is the one that stands.
(Corrected in v1.8.0: v1.7.0 said "and the envelope is dropped by the AEAD", which is false —
the field feeds the route id, the route id is what the receivers take as given, and the MAC
covers the route id. Round 17 corrected this same claim in §Security Considerations and this
paragraph kept it.)

**The other uncovered fields are not innocuous either.** `dest_ephemeral_public` is uncovered by
the hop MAC, and a relay that rewrites it causes the **destination layer** to fail to open
(§2.7.4) — so it is a denial of service against the destination, and at the **exit** hop the
exit also holds the destination's static public key and can rewrite it to mint a layer of its
own (§3.3). The field is "innocuous" only in the sense that it cannot produce an accepted
envelope; it is not innocuous as a denial-of-service vector.

### RFC-0008 Execution Class Mapping

| Operation              | Class   | Rationale                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Route construction     | Class A | Consensus-critical route selection                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Session key derivation | Class A | Must be reproducible for verification                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Nonce construction     | Class A | Prevents reuse across implementations                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Route commitment       | Class A | **Source-local consistency check — travels nowhere and is verified by no one** (§2.6)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Encryption/decryption  | Class B | **Corrected in v1.15.0** — this row said **Class A**, contradicting §4.1's "The AEAD operations (ChaCha20-Poly1305) and the X25519 agreements are **Class B**". The two are the same operation, and RFC-0008's classes are consensus-criticality classes, so the disagreement decided whether a node's divergence over the AEAD was a consensus fault. §4.1's prose is the governing statement: the protocol is **Class A for its decisions and Class B for its cryptography**. The rationale is **not** "deterministic given same keys/nonces" — that criterion does not discriminate, since the session-key and nonce derivations are equally deterministic and are Class A |
| Cover traffic **rate** | Class C | The cover **rate** is a configured value (Class C, non-consensus). **There is no cover-traffic _timing_ model in this RFC** — no jitter, no scheduling discipline, no burst model (§6.3) — so there is nothing to classify (corrected in v1.9.0; v1.8.0 classified a "cover traffic timing" that does not exist)                                                                                                                                                                                                                                                                                                                                                              |
| Transport selection    | Class B | Deterministic given the transport's configuration, and the transport's own view of its availability is what the source relies on. **Not** "configurable timeouts" (corrected in v1.9.0): §8 forbids transport timing as a dependency of route construction, and RFC-0008's Class B test is determinism plus proof, not a timeout                                                                                                                                                                                                                                                                                                                                              |

## Roles and Authorities

The onion has no authority to grant: every participant holds keys it already had, and the
protocol only decides **what each participant may learn**. The authority that matters here is
knowledge isolation, and it is stated once, here, rather than being re-derived per section.

### Role/Authority Coverage Table

| Role                   | Identifier                                                                    | What it MAY do                                                                                                    | What it MUST learn                                                                                                                                                          | What it MUST NOT learn                                                     | Lifecycle                                                        | Source/Ref          |
| ---------------------- | ----------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------------- | ------------------- |
| **Source**             | the holder of the source onion secret and the source's long-term identity key | construct a route, derive the per-hop keys, emit one envelope per message, maintain the durable per-route counter | the whole payload it sends                                                                                                                                                  | — (it knows everything by construction)                                    | per route: created, used, rotated, invalidated on epoch rotation | §2.1, §3.1, §10.1   |
| **Entry relay**        | the first hop, identified by its own gateway id and X25519 key                | peel one layer, verify the hop MAC, check the replay witness, forward the inner envelope                          | its own hop, the next hop, and the cleartext header's values (§2.7.1)                                                                                                       | the payload, the destination's key material, the route beyond its next hop | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §3.2      |
| **Intermediate relay** | a middle hop                                                                  | peel one layer, verify the hop MAC, check the replay witness, forward the inner envelope                          | its own hop, the next hop's gateway id, the transport peer address it received the envelope from, and the cleartext header's values (§2.7.1)                                | the payload, the source's identity, the destination's key material         | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §3.2      |
| **Exit relay**         | the last hop before the destination                                           | peel one layer, verify the hop MAC, check the replay witness, forward the destination layer                       | its own hop, the transport peer address it received the envelope from, the cleartext header's values (§2.7.1), and the **destination's gateway id** (it must forward to it) | the payload, the destination's key material                                | per envelope: stateless, except the per-route high-water mark    | §1, §2.3, §2.7.1    |
| **Destination**        | the holder of the destination's static X25519 key                             | open the destination layer with the descriptor it receives                                                        | the payload, the route id, the message id and the **route length** (the cleartext `hop_count`)                                                                              | the hop descriptors and the inclusion paths, which it is never sent        | per envelope: stateless                                          | §2.7.1, §3.1 step 1 |
| **Route**              | the route id                                                                  | — (it is an identifier, not a participant)                                                                        | —                                                                                                                                                                           | —                                                                          | created, used, rotated, invalidated on epoch rotation            | §2.1, §9, §10.1     |

**What no role may do.** No role may open a layer that is not addressed to it. No relay may
forward an envelope whose hop MAC does not verify, whose replay witness is stale, or whose
recipient is not itself. No participant may reuse a `message_id` within a route (§10.1) or
reuse a (key, nonce) pair across two encryptions (§4.2).

**Out of scope.** The peer table and the transport adapters are out of scope: they carry the
envelope, they do not open it, and this document says nothing about who they trust.

## Implicit Assumptions Audit

An empty audit is acceptable only for trivial RFCs. These are the assumptions this protocol
rests on, the blast radius if each is false, and where each is tracked to closure.

| #   | Assumption                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Blast radius                                                                                                                                                                                                                        | Tracked to closure                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | The source can obtain the destination's advertised static X25519 public key (gateway discovery, RFC-0851)                                                                                                                                                                                                                                                                                                                                                                                                   | high — without it there is no destination layer, and the exit sees the payload                                                                                                                                                      | §3.1 step 1; the destination-key advertisement is an implementation obligation in §Implementation Phases                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A2  | The `transport_vector_root` in a hop's **own record** is the root of the vector that hop actually uses, so the relay's leaf (§2.6) and the transport it forwards over agree                                                                                                                                                                                                                                                                                                                                 | **critical** — if it is not, the hop leaf, the route root, the route id and therefore **every derived key** differ between peers, and no envelope survives the first hop                                                            | §2.7.2 **pins the encoding byte for byte** — `BLAKE3-256(transport_type(u16 BE) ‖ domain_id ‖ priority(u16 BE) ‖ bandwidth_class(u8) ‖ censorship_score(u8))` — and the shipped `compute_transport_vector_root` computes exactly that. §5.2.1 states **where this RFC's vector comes from**, which is neither RFC-0851's `OverlayEndpoint` nor RFC-0856's `TransportVector`. The relay discharges A2 with the §2.7.3 check: it hashes the instruction block's transport fields and compares them with its own record's root. RFC-0856 §5.3's route-level root is a **different object with the same name**: it is what §2.6's `transport_hash` commits to, and it is neither on the wire nor checked by any hop |
| A3  | The carrier (RFC-0850) is honest about the envelope size and does not fragment silently                                                                                                                                                                                                                                                                                                                                                                                                                     | medium — an envelope above the carrier ceiling is dropped by the source (§2.7.7)                                                                                                                                                    | §2.7.7; onion-level fragmentation is explicitly out of scope                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A4  | The source's durable per-route counter survives restarts and is persisted **before** the envelope is emitted                                                                                                                                                                                                                                                                                                                                                                                                | high — a reset repeats every (key, nonce) pair for that route                                                                                                                                                                       | §10.1; the persistence is an implementation obligation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A5  | Epoch rotation invalidates a route and its derived keys                                                                                                                                                                                                                                                                                                                                                                                                                                                     | high — a route used across two epochs would derive keys under two route ids                                                                                                                                                         | §9, §10.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| A6  | The relay's per-route high-water mark tolerates **no reordering** on a route                                                                                                                                                                                                                                                                                                                                                                                                                                | medium — out-of-order delivery causes a drop, not a mis-delivery                                                                                                                                                                    | §10.2; stated as a cost of the mechanism                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A7  | A relay's replay cache is bounded and evicted deterministically, and the high-water mark — not the cache — is what rejects a replay                                                                                                                                                                                                                                                                                                                                                                         | medium — if the cache is the only defence, eviction reopens the replay hole                                                                                                                                                         | §10.2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A8  | The BLAKE3 keyed-mode extract/expand construction is acceptable as the session KDF, and RFC-0853 §1.1's "RFC 5869 with HMAC-BLAKE3" wording **has been corrected** (RFC-0853 v1.2.0, kept in v1.3.0) rather than implemented                                                                                                                                                                                                                                                                                | medium — two implementations claiming conformance would derive different keys                                                                                                                                                       | §4.1; **closed** — RFC-0853 v1.3.0 §1.1 and §10 now carry the extract-and-expand construction and the `v2` domains, and §4.1's conformance obligation states the closed form                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A9  | The destination contributes no per-message ephemeral, so the destination layer gives **no forward secrecy against the destination's own static key**                                                                                                                                                                                                                                                                                                                                                        | medium — compromise of that key exposes every past destination layer                                                                                                                                                                | §3.3 states the limitation explicitly; the ephemeral-ephemeral alternative is §Future Work                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| A10 | The cleartext header's `message_id`, `hop_count`, `dest_ephemeral_public` and **`freshness_witness`** leak volume, route length, the existence of a destination layer and the source's per-route message **ordering**, and the **hop record's** cleartext `hop_index` leaks each hop's position in the route. The `freshness_witness` is the source's per-route counter (§10.1) and is in the cleartext, so it leaks the **order and spacing** of a route's messages, which the keyed `message_id` does not | low — the leak is inherent to a route-length-limited protocol, and the witness's leak is inherent to a counter-based replay defence (§10.2 depends on it); the `hop_index` is a field of the hop record (§2.7.2), not of the header | §2.7.1; §2.7.2; §10.1; §Security Considerations → Traffic Analysis                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| A11 | The source's per-route-instance `route_nonce` is drawn from a CSPRNG, is never reused by that source, and its record of used nonces survives restarts — the whole `message_id` namespace rests on it (§2.1). The `message_id` itself is a **keyed** digest under `source_onion_secret` (§10.1), so the namespace is unforgeable by a third party; if it were unkeyed, the relay's high-water mark could be poisoned and the destination's duplicate set pre-empted                                          | **critical** — a reused nonce reproduces a route id, and with it a `message_id`, an ephemeral key and a `(key, nonce)` pair. The blast radius is every message on the reused route                                                  | §2.1; §10.1's counter rules; mission `0858b`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A12 | The source's durable counter **high-water mark** survives restarts, so a counter rewind after a restore from backup is detected (§10.1)                                                                                                                                                                                                                                                                                                                                                                     | **critical** — an undetected rewind repeats a `message_id` and a `(key, nonce)` pair. The blast radius is every message emitted after the rewind                                                                                    | §10.1; mission `0858b`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A13 | The DRS route-selection inputs of §8 are **not** derivable by an outsider who knows the source's and the destination's identities — otherwise the relay set is computable by anyone, and the route leaks even though its contents do not (§2.3)                                                                                                                                                                                                                                                             | **high** — a passive observer who knows both identities derives the route and unlinks the source from the destination. The blast radius is every message on every affected route                                                    | §2.3; §8. This revision does not specify the DRS input set, so the assumption cannot be discharged here                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

## Lifecycle Requirements

The onion's stateful actors are the source's per-route counter and the relay's per-route
high-water mark and replay cache. Everything else is derived and stateless.

| Actor       | State                            | Transition                               | Trigger                                    | Deterministic | Side effect                        |
| ----------- | -------------------------------- | ---------------------------------------- | ------------------------------------------ | ------------- | ---------------------------------- |
| Source      | per-route counter                | increment and persist                    | before emitting an envelope                | yes           | one durable write per message      |
| Source      | route                            | created → used → rotated → invalidated   | route construction, rotation, epoch change | yes           | new route id and new derived keys  |
| Relay       | per-(route, hop) high-water mark | advance                                  | after the **layer opens** (§3.2 step 15)   | yes           | one 8-byte store per route and hop |
| Relay       | replay cache entry               | insert                                   | after the **layer opens** (§3.2 step 15)   | yes           | bounded by the §10.2 entry bound   |
| Relay       | replay cache entry               | evict                                    | when the cache is full                     | yes           | deterministic eviction order       |
| Relay       | envelope                         | received → verified → peeled → forwarded | per inbound envelope                       | yes           | one forwarding action              |
| Destination | destination layer                | received → opened                        | per inbound destination layer              | yes           | the payload is released            |

**Route lifecycle.** A route is created with a route id that binds its ordered hop list
(§2.1). It is used for as many messages as the source's counter allows. It is **rotated**
(§9) when the operator asks for it, and it is **invalidated** when the epoch rotates (§10.1),
at which point its derived keys are void and its counter restarts under a new route id.

**Message lifecycle.** Constructed (one AEAD per hop per purpose, §3.1), relayed (peeled and
forwarded, §3.2), delivered (the destination opens the destination layer, §2.7.4, built by
§3.1 step 1). A message
that is dropped at any hop is dropped, never retried by the protocol.

**Replay-state lifecycle.** The high-water mark for a route is created at the first envelope
seen for that route and advanced only **after the layer has opened** (§3.2 step 15, §10.2) —
that is, after the hop MAC has verified (step 10) _and_ the layer has decrypted (step 14). A
relay that advanced the mark on the MAC alone would let a forged blob poison the mark and
lock out the real envelope. It is evicted when the route ages out of the relay's route set.
The replay cache is bounded and evicted deterministically (§10.2). **The cache's age criterion
(stated in v1.4.8).** The eviction window `ORR_REPLAY_WINDOW` is a **network value**, and the
relay MUST use the network's, not a local one (§Operational Requirements). The relay ages an
entry by the **envelope's `freshness_witness`**, which is the source's per-route counter,
against the relay's **own high-water mark for that route** — and NOT by a wall clock, which
the relay does not share with the source and which the protocol's determinism rules forbid
relying on. An entry whose witness is not above the route's mark is one the relay has already
seen and is therefore **not** eligible for eviction on age grounds; the age criterion applies
to entries the relay has accepted and that the route's mark has moved past.

## Determinism Requirements

| Property                                  | Reproducible from the stated inputs?                        | Rule                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------------------- | ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The route id                              | yes                                                         | a pure function of the route's preimage (§2.1) **and of the source's `route_nonce`**, so it is deterministic per (source, route instance) and is **not** a function of the route alone (§2.1)                                                                                                                                                                                                                                                                  |
| The layered route root                    | yes                                                         | a pure function of the ordered hop leaves (§2.6)                                                                                                                                                                                                                                                                                                                                                                                                               |
| The inclusion paths                       | yes                                                         | a pure function of the hop count and the leaf index (§2.6)                                                                                                                                                                                                                                                                                                                                                                                                     |
| The session keys, the nonces, the MAC key | yes, given the shared secrets                               | a pure function of the shared secret and the labelled info (§4.1, §4.2)                                                                                                                                                                                                                                                                                                                                                                                        |
| The wire format                           | yes                                                         | fixed offsets and lengths (§2.7)                                                                                                                                                                                                                                                                                                                                                                                                                               |
| The ephemeral private keys                | **yes, given the source's secret**                          | they are **deterministic** functions of the source's secret, the route id and the `message_id` (§3.1 step 2a), so they are reproducible by the source and by anyone who holds the source's secret; what makes them fresh per message is the `message_id` (§10.1)                                                                                                                                                                                               |
| The `message_id`                          | **yes, given the source's secret and the source's counter** | it is a pure function of the source's secret, the route id and the source's durable per-route counter (§10.1) — it is a **keyed** digest, so it is computable only by a party that holds the source's secret, and **not** by a party that merely holds the header                                                                                                                                                                                              |
| The cover traffic                         | **no**                                                      | it is **not reproducible** by design (§6). **Note the wording:** v1.4.5 called the cover traffic "jitter", which §6.3 contradicts — §6.2 specifies a **rate**, not a timing model, and §6.3 says in terms that there is **no jitter** in this RFC. "Deterministic?" here means _reproducible from the stated inputs_: the cover traffic is deliberately not reproducible, and the two rows above are reproducible only by a party that holds the stated secret |

Two nodes holding the same envelope and the same inputs reach the same verdict: every check is
a comparison, a set membership or a derivation, and none of them reads a clock. **No
verification step consults the relay's clock** — expiry is a property of the route's epoch
(§10.1), not of a timestamp, and the freshness mark is compared against the witness, not
against a clock. **The relay's replay cache's eviction is a separate matter, and it no longer
reads a clock either** (corrected in v1.5.0): §10.2 evicts the entries that the route's
high-water mark has moved past by **at least** `ORR_REPLAY_WINDOW` **messages**, and then the
oldest remaining ones. The eviction is therefore deterministic **given the relay's own
envelope stream**: two relays holding the same envelopes in the same order reach the same
cache state, and two relays with different histories do not, because the cache holds entries
for every route the relay has seen. The _verdicts_ on an envelope agree regardless, and the
replay defence does not depend on the cache at all — the **high-water mark** is what rejects a
replay (§10.2).

**RFC-0008 execution class.** The derivations (route id, tree, keys, nonces, MAC) are
**Class A**: pure, deterministic, no IO, no clock. The AEAD operations (ChaCha20-Poly1305) and
the X25519 agreements are **Class B**: deterministic in their output but cost-bearing. The
protocol as a whole is therefore Class A for its decisions and Class B for its cryptography.
**The shipped code's class annotations are not reconciled to that** (corrected in v1.15.0: this
sentence said they "are reconciled to that in the Implementation Phases section", but
**§Implementation Phases mentions no execution class at all** — it is a task table and none of
its tasks concerns the classification). The code's table,
`ORR_EXECUTION_CLASS_TABLE` in `crates/octo-network/src/orr/cover_traffic.rs`, classifies six
operations, and **two of them are wrong** against this RFC: it maps "Onion construction" to
**Class C**, where §RFC-0008 Execution Class Mapping makes route construction **Class A**,
and it maps "Cover traffic generation" to **Class C**, where this RFC classifies the cover
**rate** as Class C and states that "there is no cover-traffic _timing_ model in this RFC …
so there is nothing to classify" (§6.3). The reconciliation is listed in §Key Files to
Modify. Note that the **freshness sources** (the per-message `message_id`,
the ephemeral keys that are derived from it, and the cover traffic) are confined to the
**source** and to the **transport**, never to a verification step: a relay's decision depends
only on values it was given. The `message_id` is not random — it is a counter-derived keyed
digest — but it is the single point at which a source introduces freshness, and no other party
can influence it.

## Error Handling

Every failure on the onion path is a **drop**, with two exceptions: the source refuses to emit
an envelope it cannot construct safely, and a relay refuses to forward one it cannot verify.

| Condition                                                                                                                                                                                                                                                                      | Error                                                                                 | Who acts              | What the peer learns                                                                                                                 | Source/Ref                                |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------- |
| The relay's own hop index is not below the header's `hop_count` (the hop index is a field of the hop record, not of the header — §3.2 step 5). This is the **first** of §2.4's two `InvalidHopIndex` cases; the other is the header's `hop_count` out of range (the row below) | `InvalidHopIndex { index, max }` — reason `invalid_hop_index`                         | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 5, §2.4, `orr/error.rs`         |
| The envelope is shorter than the floor for the read being attempted (§3.2 step 2)                                                                                                                                                                                              | `MalformedEnvelope { expected_min, actual }` — reason `malformed_envelope`            | relay                 | nothing beyond the drop                                                                                                              | `orr/error.rs`                            |
| The hop MAC does not verify                                                                                                                                                                                                                                                    | `MacVerificationFailed { hop_index }` — reason `mac_failure`                          | relay                 | nothing beyond the drop                                                                                                              | `orr/error.rs`                            |
| The **destination's** AEAD does not open (wrong key, wrong nonce, tampered ciphertext, wrong AAD) — the destination layer's own open, AAD purpose byte `0x02`                                                                                                                  | `DestinationDecryptionFailed { route_id }` — reason `destination_decryption_failure`  | destination           | nothing beyond the drop                                                                                                              | §3.2's destination procedure              |
| The relay's payload blob's AEAD does not open (wrong key, wrong nonce, tampered ciphertext)                                                                                                                                                                                    | `DecryptionFailed { hop_index }` — reason `decryption_failure`                        | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 14, `orr/error.rs`              |
| The envelope is a replay (the freshness witness is not above the high-water mark, or the replay cache holds the key) — **at a relay** (§3.2 step 6) or **at the destination** (§3.2's destination step 6, §10.1)                                                               | `ReplayDetected { route_id, sequence }` — reason `replay`                             | relay and destination | nothing beyond the drop                                                                                                              | `orr/error.rs`, §10.2, §3.2 step 6, §10.1 |
| The route's epoch has passed — **a source-side and mission-side check only** (§2.1, §10.1)                                                                                                                                                                                     | `RouteExpired { route_id, epoch }`                                                    | source                | — (the source refuses to construct)                                                                                                  | `orr/error.rs`, §10.1                     |
| The source's selected hop list's length is not the `hop_count` it puts in the header                                                                                                                                                                                           | `InvalidRouteCount { expected, actual }`                                              | source                | — (the source refuses to construct)                                                                                                  | `orr/error.rs`                            |
| The envelope's `hop_count` is outside 2 to 8 (§3.4's bounds, checked at §3.2 step 4)                                                                                                                                                                                           | `InvalidHopIndex { index: hop_count, max: 8 }` — reason `invalid_hop_index`           | relay                 | nothing beyond the drop                                                                                                              | §3.4, §2.7.1                              |
| Every transport for the next hop has failed (a **transport-layer** outcome, not an onion one)                                                                                                                                                                                  | `TransportFallbackExhausted { hop_index }`                                            | relay                 | transport                                                                                                                            | `orr/error.rs`                            |
| The cover traffic could not be produced                                                                                                                                                                                                                                        | `CoverTrafficGenerationFailed { reason }`                                             | relay                 | nothing beyond the drop                                                                                                              | `orr/error.rs`                            |
| The envelope's domain is outside the mission's anonymity set (**not reachable in this revision** — the envelope carries no domain identifier)                                                                                                                                  | `DomainIsolationViolation { .. }`                                                     | source                | nothing beyond the drop                                                                                                              | `orr/error.rs`, §7                        |
| A key-lifetime invariant was violated (a session, MAC or destination key survived its scope)                                                                                                                                                                                   | `ForwardSecrecyViolation { detail }`                                                  | node                  | — (a local invariant)                                                                                                                | `orr/error.rs`                            |
| The source's envelope would exceed the carrier ceiling (a **source-side** condition: the source refuses to construct it, nothing is emitted)                                                                                                                                   | `Oversize { measured, ceiling }` — reason `oversize`                                  | source                | nothing — it is never emitted                                                                                                        | §2.7.7                                    |
| A **received** envelope exceeds the ceiling of the carrier it was received on (a **relay-side** condition: an oversize envelope can arrive from a misbehaving source or a hostile injector)                                                                                    | `Oversize { measured, ceiling }` — reason `oversize`                                  | relay                 | nothing beyond the drop                                                                                                              | §2.7.7, §3.2 step 4                       |
| The protocol version is not one this node speaks                                                                                                                                                                                                                               | `UnsupportedProtocolVersion { version }` — reason `unsupported_version`               | relay and destination | nothing beyond the drop                                                                                                              | §2.7.6, §Compatibility                    |
| The `message_id` would collide within the route                                                                                                                                                                                                                                | `MessageIdCollision { route_id, message_id }` — reason `message_id_collision`         | source                | — (nothing is emitted)                                                                                                               | §10.1                                     |
| The source's counter store was rewound below its high-water mark                                                                                                                                                                                                               | `MessageIdCollision { route_id, message_id }` — reason `counter_rewind`               | source                | — (nothing is emitted)                                                                                                               | §10.1                                     |
| The route-commitment inclusion does not verify (the recomputed root differs from the header's)                                                                                                                                                                                 | `CommitmentFailure { hop_index }` — reason `commitment_failure`                       | relay                 | nothing beyond the drop                                                                                                              | §2.6, §3.2 step 13                        |
| The shared secret is all zero                                                                                                                                                                                                                                                  | `InvalidSharedSecret { hop_index }` — reason `invalid_shared_secret`                  | node                  | — (nothing is forwarded)                                                                                                             | §3.1, §3.2                                |
| The hop record names a `relay_gateway` that is none of this relay's configured gateway ids (§3.2 step 5)                                                                                                                                                                       | `GatewayIdMismatch { hop_index }` — reason `gateway_id_mismatch`                      | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 5                               |
| The instruction block's AEAD did not open (§3.2 step 11) — a **distinct** AEAD from the payload blob's                                                                                                                                                                         | `InstructionDecryptionFailed { hop_index }` — reason `instruction_decryption_failure` | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 11                              |
| The instruction block's 16 padding bytes or its 26 reserved bytes were not zero (§3.2 step 11)                                                                                                                                                                                 | `InvalidInstructionBlock { hop_index }` — reason `invalid_instruction_block`          | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 11                              |
| The transport vector read from the instruction block does not hash to the `transport_vector_root` in the relay's own hop record (§3.2 step 12)                                                                                                                                 | `TransportVectorMismatch { hop_index }` — reason `transport_vector_mismatch`          | relay                 | nothing beyond the drop                                                                                                              | §3.2 step 12                              |
| The destination's descriptor failed one of its checks (§3.2's destination steps 1 to 5)                                                                                                                                                                                        | `DescriptorFailure { check }` — reason `descriptor_failure`                           | destination           | nothing beyond the drop                                                                                                              | §3.2 destination steps 1 to 5             |
| The relay's high-water mark store was lost, so it can no longer prove the lower bound for any route it knows (§10.2)                                                                                                                                                           | `HighWaterStateLost { routes }` — reason `high_water_state_lost`                      | relay                 | **a security event, not a performance one** — the relay MUST stop accepting envelopes on any route whose mark it can no longer prove | §10.2                                     |

**Three of the rows above carry notes the table did not have (stated in v1.4.6).**

- **`InvalidHopIndex { index, max }`.** v1.4.5 said the row triggers when "the envelope's hop
  index does not match the receiving hop", which no relay can check: a relay learns its own
  hop index **from its own hop record** (§3.2 step 5) and has no independent notion of "the
  receiving hop" to compare it against. The variant is raised when the **hop index in the
  relay's own record is outside the range the envelope permits** — that is, when it is not
  less than `hop_count` — and `max` is **`hop_count - 1`**, the largest permitted index.
  **The same variant now covers the header's own `hop_count` being outside 2 to 8**
  (§3.4's bounds, checked at §3.2 step 4): `index` is the header's `hop_count` and `max` is
  **8**. (Corrected in v1.6.0. That row previously raised `InvalidRouteCount`, which §2.4
  defines as a **source-side** check — the source's hop list length against the `hop_count` it
  is about to write — so a relay-side bound violation had a source-side variant, and the row
  carried the reason name `malformed_envelope`, which §Monitoring binds to a different
  variant. The relay's bound violation now has its own variant and its own reason name.)
- **`InvalidRouteCount { expected, actual }`.** The row's condition was "the hop count the
  source would use is not the route's", which named two hop counts without saying where either
  came from. It is a **source-side** check, and the two values are now named: `expected` is the
  length of the hop list the source selected, and `actual` is the `hop_count` the source is
  about to place in the outer header. The two MUST be equal, and the source MUST refuse to
  construct when they are not (§2.1, §2.6).
- **`TransportFallbackExhausted` and `DomainIsolationViolation`.** The first is raised by the
  **transport layer**, not by the relay's onion path (§5.3), and the second has no wire data to
  be raised from and is not reachable in this revision (§7.2).

**What is missing from the code (corrected in v1.4.6).** v1.4.5 said "`OrrError` has no
variant for the protocol-version refusal, the oversize drop, the message-id collision, the
all-zero shared secret, or the destination descriptor failure", which was wrong about the first
and third: §2.4 **does** define `UnsupportedProtocolVersion { version: u16 }` and
`MessageIdCollision { route_id, message_id }`. The accurate statement is:

**The list is restated in full, because §2.4's enum has grown since it was last written
(corrected in v1.15.0).** §2.4's enum has **twenty-three** variants and
`crates/octo-network/src/orr/error.rs` has **ten**, so **thirteen** are in the specification
and absent from the code:

- **In §2.4's enum since v1.3.0, and still missing from the code:**
  `UnsupportedProtocolVersion` (the version gate, §2.7.6) and `MessageIdCollision` (the
  source's refusal to emit, §10.1).
- **In §2.4's enum since v1.4.7, and still missing from the code:**
  `Oversize` (the oversize drop, §2.7.7), `MalformedEnvelope` (the length floors, §3.2
  steps 2 and 14), `CommitmentFailure` (the route-commitment check, §3.2 step 13),
  `InvalidSharedSecret` (the all-zero shared secret, §3.3), `DescriptorFailure` (the
  destination descriptor's checks, §3.2's destination steps 1 to 5) and `HighWaterStateLost`
  (the relay's high-water store, §10.2).
- **In §2.4's enum since v1.12.0, and still missing from the code:**
  `GatewayIdMismatch` (the hop record's gateway id, §3.2 step 5),
  `InstructionDecryptionFailed` (the instruction block's AEAD, §3.2 step 11),
  `InvalidInstructionBlock` (the instruction block's reserved and padding bytes, §3.2 step 11)
  and `TransportVectorMismatch` (the transport vector root, §3.2 step 12).
- **In §2.4's enum since v1.13.0, and still missing from the code:**
  `DestinationDecryptionFailed` (the destination layer's AEAD, §3.2's destination procedure).

**What is outstanding is the implementation in `crates/octo-network/src/orr/`, not the
specification.** (Corrected in v1.8.0: v1.4.6's version of this bullet said the three v1.4.7
variants were "**Not in §2.4's enum at all**" and that the enum "MUST be extended with these
three" — v1.4.7 did exactly that, and the bullet was left standing. Corrected again in
v1.15.0: the bullet's list was last written for v1.4.7 and named **five** variants where
**thirteen** are missing, because v1.12.0 added four to §2.4 and v1.13.0 added a fifth.)

The §Error Handling table's rows for `TransportFallbackExhausted` and `DomainIsolationViolation`
are corrected in v1.4.6 as well: the first is raised by the **transport layer**, not by the
relay's onion path (§5.3), and the second has no wire data to be raised from and is not
reachable in this revision (§7.2).

**There is deliberately no peer-side message-id check (removed in v1.4.4).** v1.4.3 withdrew
the rule that "a verifier MUST recompute the message id from the header's `route_id` and
`freshness_witness`", because the message id is a **keyed** digest and no peer can recompute
it (§10.1). v1.3.0's and v1.4.2's error tables nevertheless still carried a row for it — "the
header's `message_id` is not the digest of its `route_id` and `freshness_witness` → the relay
DROPS it" — and cited §3.2 step 6a, which contains no such check. That row is removed here.
The consequence is stated rather than hidden: **no relay and no destination can verify the
header's `message_id`**, and the header's `message_id` and `freshness_witness` are related
only by the source's own invariant (§10.1).

**The oracle rule.** No failure may distinguish itself to a remote party beyond what the timing
already leaks: a MAC failure and an AEAD failure must be indistinguishable to the sender, and
neither may be reported back. The two are separate variants in the code for the operator's
benefit, not for the peer's.

## Operational Requirements

**Added in v1.4.7.** This section collects what an operator needs to **run** the protocol and
states the values, procedures and signals the body of the RFC left to be inferred. Every
requirement here is a **MUST** or **SHOULD** on the operator or on a node's implementation, and
the cross-references name the section that states the underlying protocol rule. The
§Lifecycle Requirements table remains the summary of _state_; this section is the summary of
_operation_.

### Operational values and their defaults

| Value                           | Where it is used       | Default             | Range / constraint                                                                                                                                                                                                                                                                                                                                                | Configured by   |
| ------------------------------- | ---------------------- | ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------- |
| `ORR_REPLAY_WINDOW`             | §10.2's cache eviction | **1000 messages**   | **1 to 1000000 messages** inclusive, counted in messages rather than in time (v1.4.9); a relay's window MUST be the network's window (below)                                                                                                                                                                                                                      | network-wide    |
| High-water mark bound           | §10.2                  | **65536 routes**    | at most 65536 **routes**, each holding at most 8 (route, hop) pairs — so at most 524288 pairs, 42 bytes each                                                                                                                                                                                                                                                      | per relay       |
| Replay cache bound              | §10.2                  | **65536 entries**   | at most 65536 entries of 32 bytes (2 MiB)                                                                                                                                                                                                                                                                                                                         | per relay       |
| Destination duplicate-set bound | §10.1                  | **65536 pairs**     | at most 65536 `(route_id, message_id)` pairs                                                                                                                                                                                                                                                                                                                      | per destination |
| `MIN_COVER_RATE`                | §6.2                   | **0**               | 0 to 1000000 messages per second                                                                                                                                                                                                                                                                                                                                  | per domain      |
| `COVER_RATIO`                   | §6.2                   | **0**               | 0 to 65535 basis points (10000 = 1.0x) — the range of the `u16` field that carries it (corrected in v1.4.9)                                                                                                                                                                                                                                                       | per domain      |
| Cover rate window               | §6.2                   | **60 seconds**      | fixed by this RFC                                                                                                                                                                                                                                                                                                                                                 | fixed           |
| Epoch duration                  | §2.1, §9               | **network-defined** | **at least 1 hour**, and **SHOULD** be long enough that the source's per-epoch `source_onion_secret` rotation (§3.3) does not fall due mid-route. (The "SHOULD" replaced a "MUST" in v1.5.0: the requirement had no numeric form and so was not testable.)                                                                                                        | network-wide    |
| `min_trust_score`               | §7.2                   | **0**               | **0 to RFC-0860's maximum composite**, in RFC-0860's composite **points** — `composite = raw_score * stake_multiplier / 1000`, where `raw_score` is at most 950000. **This is NOT a 0-to-1000 scale** (RFC-0860's own worked example composites to 1188), and a threshold below the composite of every relay in the network filters nothing (corrected in v1.6.0) | per domain      |
| `min_transport_diversity`       | §7.2, §8               | **0**               | 0 to 8, counted as **distinct transport types** in the route                                                                                                                                                                                                                                                                                                      | per domain      |
| Maximum payload                 | §3.4                   | —                   | 0 to 65536 bytes                                                                                                                                                                                                                                                                                                                                                  | fixed           |
| Hop count                       | §2.7.1                 | —                   | 2 to 8 inclusive                                                                                                                                                                                                                                                                                                                                                  | fixed           |
| In-flight envelopes per relay   | §Capacity planning     | **64**              | a relay SHOULD NOT hold more than 64 envelopes in flight at once                                                                                                                                                                                                                                                                                                  | per relay       |

**`ORR_REPLAY_WINDOW` is a network value, and every relay MUST use the same one.** The window
is an eviction input (§10.2), and §Determinism Requirements already states that a relay's
cache state depends on its own envelope history and not only on the envelopes it has seen
now. A relay whose window differs
from the network's evicts on a different schedule, and the asymmetry is invisible from outside.
A network operator MUST therefore distribute one window to the fleet, and a relay MUST NOT
accept a local override. The window is counted in **messages** — the number by which a route's
mark must advance past a cache entry for it to become evictable, **at least** that many
messages — and **not** in time
(v1.4.9: v1.4.8 counted it in hours on a logical clock the relay does not share with the
source, and the two formulations of the eviction rule disagreed). The **minimum of 1 message**
means an entry becomes evictable as soon as the mark has moved past it, and the **maximum of
1000000 messages** bounds how long a quiet route's entries are retained.

**The cover overhead target is a ratio of cover to _total_, and `COVER_RATIO` is a ratio of
cover to _real_.** the cover-overhead target in §Performance Targets is **30 percent of the total**
— cover envelopes over **all** the envelopes the domain emits — and §6.2's `COVER_RATIO` is
unambiguously cover over real. Stated exactly: **`COVER_RATIO` MUST NOT exceed 4285 basis
points** if the domain is to meet the overhead target, because cover over real of `r` is a
fraction `r / (1 + r)` of the total, and `r / (1 + r) ≤ 0.30` is `r ≤ 3 / 7 ≈ 0.42857`, that
is **4285 basis points** (`COVER_RATIO` is an integer count of basis points, so the largest
value that still meets the target is 4285). For comparison, `r = 0.3` — 3000 basis points —
is 0.3 / 1.3 = **23 percent** of the total, which meets the target with room to spare.

(Corrected in v1.6.0: v1.5.0's version said "§Performance Targets states a cover overhead
below 30 percent" — a sentence that quoted a figure the section did not state — and derived
the cap as **3000** basis points, which corresponds to 23 percent of the total and is
therefore **not** the maximum that meets a 30-percent target. One target, one denominator, one
number: **≤ 30% of the total, i.e. `COVER_RATIO ≤ 4285` basis points**.) A domain that needs
more cover traffic than that is choosing to exceed the target, and MUST record that it has.

### The cover route's construction

**The source MUST build a cover route, and this is how (stated in v1.4.7).** §6.3 said the
cover route "must therefore differ from the live route's", while §7.2 makes the `domain_key`
the source's **sole** entropy input to route selection — a **SHOULD**, not a MUST, since
v1.4.9 — and §8 forbids randomness in selection.
The three together left the source unable to run cover traffic at all. The construction is:

1. The source computes a **cover route id** by deriving a second `domain_key`:
   `cover_domain_key = BLAKE3-256("ocrypt:onion:v2:cover_domain" || domain_key)`. The label is
   **28 bytes** and is **not** truncated (§4.1 truncates only the salt, and this is not a salt).
   The label is a member of the §4.1 family and is listed in that section's table.
2. The source performs route selection (§8, RFC-0856) with the **cover** `domain_key` in place of
   the live one, and with every other DRS input identical to the live route's.
3. **The cover route MUST have the SAME `hop_count` as the live route's** (both in the range
   2 to 8, §2.7.7), and the source MUST assert that the resulting cover route's **route id
   differs from the live route's**. (Corrected in v1.6.0. v1.4.9 required the opposite — a
   **different** `hop_count` — to guarantee the difference by construction, and that was
   **wrong in a way that handed the observer an oracle**: the envelope's length is
   `320 + 370 × hop_count + payload` (§2.7.5), so a cover route of a different length makes
   **every cover envelope a multiple of 370 bytes away from every real envelope**, and an
   observer separates cover from real traffic **by length alone**. §6.1's own comment names
   that oracle. v1.4.9 also had the non-termination defect v1.4.8 had: the `cover_domain_key`
   alone cannot be relied on to produce a different hop list, because this RFC does not
   specify the DRS input set (A13) and RFC-0856's selection is not required to consume a
   domain key at all. v1.6.0 satisfies both requirements at once: the cover route is a
   **separate route instance** — step 5 gives it a **fresh `route_nonce`**, so its route id,
   its keys, its counter and its replay namespace are all different from the live route's —
   and its `hop_count` is the same, so its envelopes are **the same length** as the live
   route's. **The cover route's hop list MAY coincide with the live route's**, and this RFC
   does not require it to differ: the difference that matters, and the one this RFC
   guarantees, is the route instance.)
4. The source MUST NOT emit cover traffic on the live route's id.
5. The cover route's `route_nonce` MUST be fresh (§2.1) and MUST NOT be the live route's.

The cover route is therefore a **second route**, with its own route id, its own keys, its own
counter and its own replay namespace (§6.1). A source MUST keep the two counters durable and
separate.

### Key lifecycle

**The two long-term secrets of the protocol.** The protocol has three kinds of key material:
the **source's `source_onion_secret`** (§3.1 step 1a), the **relay and destination static
X25519 private keys** (§3.3), and the **ephemeral** keys, which are derived per message and
have no lifetime of their own.

**`source_onion_secret`.**

- **Provenance.** A 32-byte value drawn from a **cryptographically secure random number
  generator**. §2.1 already requires a CSPRNG for the `route_nonce`; the secret MUST come from
  the same source, and a non-CSPRNG MUST NOT be used. The secret MUST be held in a store that
  keeps it out of swap and out of crash dumps, and MUST NOT be written to a log.
- **Rotation.** §3.3 requires rotation **per route epoch**. The rotation procedure is: draw a
  **fresh, independent** 32-byte secret from the CSPRNG — **not** a value derived from the old
  one, because a derivation would let a holder of the old secret recompute the new ones. The
  new secret MUST NOT be derived from the old, from a master key, or from anything the old
  secret can compute. The old secret MUST be **destroyed** once every route built under it has
  been rotated (§9).
- **In-flight traffic.** An envelope constructed under the old secret and delivered after the
  rotation still opens, because the old secret derived the keys it needs — but it can no longer
  be _re-derived_ by the destination for a fresh envelope. A source MUST NOT refuse to emit
  envelopes built under a secret it has rotated away from; it MUST simply stop emitting new
  ones.
- **Backup.** A source MUST NOT back up the secret in a form that can be restored without the
  same protections. A restored secret MUST be treated as a **new** secret for the purpose of
  §10.1's counter rules: the counter store and the secret MUST be restored **together**, and a
  secret restored without its counter store MUST NOT be used to emit.

**The relay and destination static X25519 private keys.**

- **Scope.** One static key pair per gateway, published as the gateway's public key in the
  gateway directory (RFC-0851). It is **not** per route and **not** per epoch in this revision.
- **Storage.** The private key MUST be held in a store that keeps it out of swap and out of
  crash dumps. It MAY be backed up, but a backup MUST be held with the same protections as the
  original.
- **Rotation.** A relay MAY rotate its static key at any time, but it MUST publish the new
  public key in the gateway directory **before** using it for a new hop agreement, and MUST
  continue to accept envelopes sealed to the **old** public key for as long as routes built
  under it remain live. A rotation is therefore a **graceful, overlapping** change.
- **Compromise.** A relay whose static key is suspected compromised MUST publish a new one
  immediately and MUST destroy the old private key. The consequence is stated plainly and is
  **not** mitigated by any mechanism in this RFC: the hop agreement is ephemeral-**static**
  (§3.3), so the compromised key exposes that relay's **past and future** hop layers. There is
  **no revocation** mechanism in this revision and **no** way to un-expose the past traffic;
  the remedy is item F9 in §Future Work, an ephemeral–ephemeral agreement.
- **Destruction.** A gateway that is decommissioned MUST destroy its static private key and
  MUST revoke its directory entry.

### The `route_nonce` used-set is bounded after all

§2.1 requires the source to keep a durable record of every `route_nonce` it has used, and
allows it to prune that record at an epoch boundary. That is an **unbounded** store — one
32-byte nonce per route instance, forever — which is not something a source can actually keep.
v1.4.7 bounds it: **the used-set need only cover the current epoch.** The prohibition on
reuse is absolute _within_ an epoch, and the epoch is the unit in which a route id's uniqueness
is needed (§10.1's counter restart is safe because the `route_nonce` is fresh for the new
route instance). A source MUST therefore:

- keep the used-set durably for the **current epoch** and MUST NOT prune it while the epoch
  lasts;
- **prune it at the epoch boundary**, and MUST NOT reuse a pruned nonce **within the epoch in
  which it was drawn**;
- MUST NOT reuse a nonce **across epochs** either — the record's purpose is to make reuse
  detectable, and a source that reuses across epochs has defeated it. A source that cannot
  keep the whole history MUST therefore draw its nonces from a source of uniqueness that does
  not depend on the record: **the `route_nonce` MUST be a CSPRNG draw of at least 256 bits, and
  the absolute prohibition on reuse is a property the source MUST be able to assert, not one the
  record alone can prove.** An implementation that prunes and then reuses is non-conformant,
  and the record's bound is a bound on the _bookkeeping_, not on the _prohibition_.

### The source's counter store

§10.1 requires the source's durable counter store to be **bounded** and prunable, and does not
say by what. v1.4.7 states it: **the counter store holds one u64 per live `route_id`, and a
source MUST prune a route's counter when the route is retired** (§9). A source that keeps a
route's counter forever accumulates one u64 per route it has ever built, which is unbounded.
A source MUST NOT prune a counter while the route is live, and MUST NOT prune the
**high-water mark** of a live route's counter (§10.1) — the two are different things, and the
high-water mark is what detects a rewind.

**The counter store's durability is the whole defence, so its loss is a security event.** A
source that loses its counter store MUST **stop emitting on every affected route** until it has
restored it, and a source that restores a counter store from a backup **older** than the
route's high-water mark MUST **refuse to emit** on that route (§10.1's rewind rule, and
`OrrError::MessageIdCollision`). A source MUST NOT treat a lost counter store as a reason to
**rebuild** the store from zero, because a counter that restarts at 0 repeats the `message_id`,
the ephemeral private key, the session key and the `(key, nonce)` pair of the route's first
message. **The safe recovery is to rotate the route**, which draws a fresh `route_nonce` and
therefore a fresh route id, and to start the new route's counter at 0.

### The relay's high-water state, and its loss

§10.2 says that evicting a route's mark "lowers the relay back to the cache-only defence for
that route". A relay that loses its whole mark store — a disk failure, a wiped volume — is in
that state for **every** route at once, and the RFC says nothing about it. v1.4.7 states it:
**losing the high-water store is a security event for the relay, not a performance event.** A
relay that loses it MUST:

- **stop accepting envelopes on any route whose mark it can no longer prove** — that is, until
  it has re-established marks for them — and MUST NOT silently continue as though the cache
  alone were sufficient;
- **rebuild** the marks for its live routes from the **first envelope it subsequently sees on
  each**: a mark that starts at the witness of the first envelope seen on a route is the safe
  reconstruction, because it re-establishes the lower bound without ever moving it backwards;
- **count and expose** the loss as a distinct event (below), because a relay that has lost its
  marks is replay-vulnerable until it has seen one envelope per route.

### The gateway directory changes under a live route

A route is built over a hop list chosen from the directory, and the directory changes. v1.4.7
states the three cases:

- A gateway **leaves** the directory. The route is **not** invalidated by the departure — the
  relay's own hop record is what a relay uses, and the directory is not consulted on the onion
  path. A relay that is still reachable keeps forwarding; a relay that is gone is a transport
  failure (§5.3), and the envelope is dropped.
- A gateway's **advertised data changes** — its trust score, its transport endpoints, its
  `domain_id`. **A live route is unaffected**, because the route's `transport_vector_root` was
  fixed in the hop record when the route was built, and the hop leaf and the route root are
  fixed with it. A **new** route MUST use the **new** advertised data; a source MUST NOT mix
  data from two directory revisions within one route.
- A gateway's **static key** changes. See the key lifecycle above: the relay MUST continue to
  accept envelopes sealed to the old public key while routes built under it remain live.

### Monitoring: the drop reasons, their names, and their signals

**The registry of reason names, and what it governs (corrected in v1.5.0).** v1.4.7 said "the
protocol names **six** distinct drop outcomes" and then listed **seven** rows, while a
**ten**-name list sat in the **changelog** text in §Compatibility and §2.4's enum carried **eighteen**
variants. Three lists, three questions, and — until v1.5.0 — **nowhere that a reason name was
defined**. The table below is that place: it is the **registry of reason names**, it is
**exhaustive**, and **a reason name an implementation uses as a metric label MUST appear in
it**.

| List                   | Question it answers                                           | Normative for    |
| ---------------------- | ------------------------------------------------------------- | ---------------- |
| The registry below     | **Which reason names exist?** (eighteen)                      | metrics and logs |
| §2.4's `OrrError` enum | **What errors the implementation can return?** (twenty-three) | the code         |

**How a reason name is formed.** **The registry table below is the normative list of reason
names, and it governs.** A reason name is _usually_ the §2.4 variant's name in `snake_case`:
`MalformedEnvelope` gives `malformed_envelope`, `Oversize` gives `oversize`, and
`InvalidHopIndex` gives `invalid_hop_index`. **Seven of the eighteen are not the snake_case of
their variant, and the registry's name is the one that governs in every case:**

| Reason name                      | Variant it is raised by       | Why the name differs                                                                                                                                                                                                                                                                                              |
| -------------------------------- | ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `unsupported_version`            | `UnsupportedProtocolVersion`  | shortened — the registry's name is the shorter, older one                                                                                                                                                                                                                                                         |
| `replay`                         | `ReplayDetected`              | shortened                                                                                                                                                                                                                                                                                                         |
| `mac_failure`                    | `MacVerificationFailed`       | shortened                                                                                                                                                                                                                                                                                                         |
| `decryption_failure`             | `DecryptionFailed`            | shortened                                                                                                                                                                                                                                                                                                         |
| `counter_rewind`                 | `MessageIdCollision`          | the **source-side counter** condition; `message_id_collision` is the other condition the same variant raises                                                                                                                                                                                                      |
| `instruction_decryption_failure` | `InstructionDecryptionFailed` | **the AEAD failure is named for what failed** — the instruction block — not for the class of failure, because the payload blob's AEAD failure is `decryption_failure` and the two MUST be distinguishable (their AADs' purpose bytes differ, `0x01` against `0x00`)                                               |
| `destination_decryption_failure` | `DestinationDecryptionFailed` | **the AEAD failure is named for what failed** — the destination layer, and by extension the party that performs it — because the relay's payload blob's AEAD failure is `decryption_failure` and the two MUST be distinguishable (their AADs' purpose bytes differ, `0x02` against `0x00`, and the actors differ) |

Two names map onto one variant (`message_id_collision` and `counter_rewind` are both
`MessageIdCollision`) because two distinct conditions raise it. **A name that is not in the
registry table is not a reason name**, and an implementation MUST NOT invent one. (Corrected in
v1.11.0: this paragraph said a reason name **is** the variant's name in `snake_case` and that
"a name that is not the snake_case of a variant is not a reason name" — which, read literally,
invalidated **six of the registry's own fourteen normative names**. The registry has always
been the normative list; the derivation rule was the part that was wrong.)

**§2.4's enum is broader than the drop taxonomy on purpose.** The enum carries errors that
are not drops at all — `RouteExpired`, `InvalidRouteCount`, `TransportFallbackExhausted`,
`CoverTrafficGenerationFailed`, `DomainIsolationViolation` and `ForwardSecrecyViolation` — and
the registry carries names that map onto more than one variant.
**An implementation MUST expose every drop it counts under the name this registry gives it.**

| Reason name (normative)          | Actor                 | Where                                                                                                 | Metric identifier                                         | Log severity                                     | §2.4 variant                               | Notes for the operator                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| -------------------------------- | --------------------- | ----------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------------------------ | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `unsupported_version`            | relay and destination | §2.7.6, §3.2 step 2; the **destination** runs the same gate (§2.7.6's version gate) and counts it too | `orr_drop_total{reason="unsupported_version"}`            | **info** during a rollout, **warning** otherwise | `UnsupportedProtocolVersion`               | Expected while a mixed fleet exists; a sustained rate means a misconfigured or stale peer                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `oversize`                       | relay and source      | §2.7.7, §3.2 step 4                                                                                   | `orr_drop_total{reason="oversize"}`                       | **warning**                                      | `Oversize`                                 | The envelope exceeded its carrier's ceiling. **Two actors raise this name**: a **relay**, which drops a received envelope whose measured size exceeds the ceiling of the carrier it arrived on (§2.7.7, §3.2 step 4), and a **source**, which refuses to construct the envelope at all (§2.7.7) — so on the source side nothing is emitted and nothing is counted on `orr_drop_total`, but the condition is the same one. A burst of these means the carrier's real ceiling is below RFC-0850 §8.5's table |
| `malformed_envelope`             | relay                 | §3.2 step 2                                                                                           | `orr_drop_total{reason="malformed_envelope"}`             | **warning**                                      | `MalformedEnvelope`                        | The envelope was shorter than the floor for the read being attempted (§3.2 step 2)                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `invalid_hop_index`              | relay                 | §3.2 step 4 (the header's `hop_count` out of range) and §3.2 step 5 (the relay's own hop index)       | `orr_drop_total{reason="invalid_hop_index"}`              | **warning**                                      | `InvalidHopIndex`                          | The relay's own hop index is not below the header's `hop_count` — a misrouted or forged envelope                                                                                                                                                                                                                                                                                                                                                                                                           |
| `replay`                         | relay and destination | §10.2, §3.2 step 6, §10.1 (the destination's duplicate checks)                                        | `orr_drop_total{reason="replay"}`                         | **info**                                         | `ReplayDetected`                           | An envelope the relay has already seen on this route at this hop                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `invalid_shared_secret`          | all three             | §3.2 step 7, §3.3                                                                                     | `orr_drop_total{reason="invalid_shared_secret"}`          | **warning**                                      | `InvalidSharedSecret`                      | The agreement produced an all-zero shared secret — a small-order point, never a valid session                                                                                                                                                                                                                                                                                                                                                                                                              |
| `mac_failure`                    | relay                 | §3.2 step 10                                                                                          | `orr_drop_total{reason="mac_failure"}`                    | **warning**                                      | `MacVerificationFailed`                    | The hop MAC did not verify. On a stable fleet, any rate at all is anomalous                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `commitment_failure`             | relay                 | §3.2 step 13                                                                                          | `orr_drop_total{reason="commitment_failure"}`             | **warning**                                      | `CommitmentFailure`                        | The relay's own leaf did not match the header's root                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `decryption_failure`             | relay                 | §3.2 step 14                                                                                          | `orr_drop_total{reason="decryption_failure"}`             | **warning**                                      | `DecryptionFailed`                         | The relay's payload blob did not open. **Distinguished from `mac_failure`** — the MAC covers the header and the hop record, the AEAD covers the layer, and the rule below says the operator MUST be able to tell them apart. It is also distinguished from the instruction block's `instruction_decryption_failure` and the destination layer's `destination_decryption_failure`: the protocol has **three** AEAD opens, distinguished by their AADs' purpose bytes `0x00`, `0x01` and `0x02`              |
| `descriptor_failure`             | destination           | §3.2 destination steps 1 to 5                                                                         | `orr_drop_total{reason="descriptor_failure"}`             | **warning**                                      | `DescriptorFailure`                        | The destination's descriptor failed one of its checks                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `message_id_collision`           | source                | §10.1                                                                                                 | `orr_drop_total{reason="message_id_collision"}`           | **warning**                                      | `MessageIdCollision`                       | The source's derived `message_id` collided within the route — the source MUST NOT emit this envelope                                                                                                                                                                                                                                                                                                                                                                                                       |
| `counter_rewind`                 | source                | §10.1                                                                                                 | `orr_drop_total{reason="counter_rewind"}`                 | **warning**                                      | `MessageIdCollision`                       | The source's counter store was rewound below its high-water mark — a **source-side** condition                                                                                                                                                                                                                                                                                                                                                                                                             |
| `high_water_state_lost`          | relay                 | §10.2 (the relay's high-water state) and §Operational Requirements (the loss procedure)               | `orr_high_water_state_lost_total`                         | **warning**                                      | `HighWaterStateLost`                       | **A security event for the relay, not a performance one** — the relay can no longer prove the lower bound for any route it knows (§10.2), and it is replay-vulnerable on every route until it has seen one envelope per route. **This is not a drop**: no envelope was discarded, so it is counted on its own counter and **not** on `orr_drop_total`                                                                                                                                                      |
| `gateway_id_mismatch`            | relay                 | §3.2 step 5                                                                                           | `orr_drop_total{reason="gateway_id_mismatch"}`            | **warning**                                      | `GatewayIdMismatch`                        | The hop record named a `relay_gateway` that is none of this relay's configured gateway ids, so the envelope was not addressed to it                                                                                                                                                                                                                                                                                                                                                                        |
| `instruction_decryption_failure` | relay                 | §3.2 step 11                                                                                          | `orr_drop_total{reason="instruction_decryption_failure"}` | **warning**                                      | `InstructionDecryptionFailed`              | The instruction block's AEAD did not open — a **distinct** AEAD from the payload blob's, distinguished by its AAD's purpose byte (`0x01` here, `0x00` for the blob)                                                                                                                                                                                                                                                                                                                                        |
| `invalid_instruction_block`      | relay                 | §3.2 step 11                                                                                          | `orr_drop_total{reason="invalid_instruction_block"}`      | **warning**                                      | `InvalidInstructionBlock`                  | The instruction block's 16 padding bytes or its 26 reserved bytes were not zero — a protocol violation by the sender, not a cryptographic failure                                                                                                                                                                                                                                                                                                                                                          |
| `transport_vector_mismatch`      | relay                 | §3.2 step 12                                                                                          | `orr_drop_total{reason="transport_vector_mismatch"}`      | **warning**                                      | `TransportVectorMismatch`                  | The transport vector read from the instruction block does not hash to the `transport_vector_root` in the relay's **own** hop record — distinct from `commitment_failure`, which compares the hop leaf against the **header's** root                                                                                                                                                                                                                                                                        |
| `destination_decryption_failure` | destination           | §3.2's destination procedure (the destination layer's own AEAD open, AAD purpose byte `0x02`)         | `orr_drop_total{reason="destination_decryption_failure"}` | **warning**                                      | `DestinationDecryptionFailed { route_id }` | The **destination's** AEAD did not open — the wrong key, the wrong nonce, a tampered ciphertext or a wrong AAD. This is a **third** AEAD, distinct from the relay's payload blob (`0x00`) and the instruction block (`0x01`), and it is the only one a **destination** performs. The envelope is dropped **at the destination**, after the whole route has been traversed (§Security Considerations → Traffic Analysis)                                                                                    |

**Of the eighteen: ten are relay-only, two are counted by a relay _and_ by the destination
(`unsupported_version`, whose gate the destination also runs (§2.7.6), and `replay`, whose
reason name §10.1 gives to the destination's two duplicate checks), one is counted by a relay
_and_ by the source (`oversize`, whose source-side form is a refusal to construct rather than
a drop), one is counted by all three (`invalid_shared_secret`), two are source-only, and two
are the destination's (`descriptor_failure` and `destination_decryption_failure`).** The `Actor`
column says which, so that a source-only or a relay-only implementation is not counted against
the other's service level.

**The metric's label set is normative; the metric's transport is not.** An implementation MAY
export these as Prometheus counters, as log fields, or as anything else; it MUST make the
**reason** distinguishable, and it MUST use the **reason names above**, so that an operator
comparing two implementations compares like with like.

**A MAC failure and an AEAD failure are distinguishable to the operator and MUST NOT be
distinguishable to a remote party.** The RFC already requires the indistinguishability
(the oracle rule in §Error Handling) and this section adds the other half: the operator SHOULD be
able to tell them apart, because a rising AEAD-failure rate with a flat MAC-failure rate is the
signature of a **malformed but authenticating** envelope, which is a different problem from a
forged one. The two are counted under `mac_failure` and `decryption_failure` respectively.

**The relay's own state needs metrics too.** A relay SHOULD export: the number of (route, hop)
marks held, the replay cache's occupancy, the number of routes known, the eviction rate, and
the high-water-store loss count. A relay's mark count approaching its bound, or its cache
occupancy approaching its bound, is the signal that it is about to evict.

### Upgrades, drains and rollback

**The wire version identifies the protocol, not the draft revision.** `0x0105` covers every
revision from v1.4.2 onward, and those revisions differ in **rules**, not in bytes (§Compatibility
for v1.4.4, v1.4.5 and v1.4.6). A mixed fleet of v1.4.2, v1.4.3, v1.4.4, v1.4.5 and v1.4.6
peers therefore **interoperates at the byte level** and must not be distinguished by the
version field. What differs is **behaviour**, and the differences are listed in §Compatibility.
An operator MUST NOT expect the version gate to catch a behavioural difference.

**The drain procedure.** Because the versions interoperate, there is **no** version drain in the
usual sense. The procedure is:

1. **Deploy** the new revision to the relay fleet. The version field does not change, so no
   peer rejects anything.
2. **Watch** `orr_drop_total{reason="mac_failure"}` and the other counters for one full replay
   window plus one epoch. A fleet that mixed revisions with different validation rules is
   expected to produce **malformed_envelope** drops on the peers with the stricter floors, and
   **nothing else**.
3. **Roll back** by redeploying the previous revision. **Rollback is safe** in the byte
   direction — an old peer accepts a new peer's envelopes, because the bytes are identical —
   but it is **not** safe in the _behaviour_ direction: a rolled-back peer applies the older
   validation rules, including the looser floors of v1.4.5 and the MAC-only replay-state
   insertion of v1.4.5's §10.2. **A rollback therefore reintroduces the pre-v1.4.2 replay-state
   ordering on the rolled-back relays**, and an operator who rolls back MUST accept that or
   MUST drain the rolled-back relays' replay state instead.

**Route selection does not pin the version, and must not.** §Compatibility says "route
selection MUST pin the protocol version of the hops it selects", and the RFC's versions
interoperate, so there is nothing to pin: the version is a **peer** property, not a **route**
property, and a route's hops are all expected to speak `0x0105`.

### Capacity planning

**The relay's state.** The high-water store is bounded at **65536 routes**, each holding at
most **8 (route, hop) pairs** — so at most **524288 pairs × 42 bytes = 21 MiB** in the worst
case, and **65536 pairs × 42 bytes = 2752512 bytes (2.625 MiB, 2.75 MB)** for a relay that
keeps one mark per route (see §10.2 and §3.4's bounds table). The replay cache is bounded at
**65536 entries × 32 bytes = 2 MiB**. **These are two independent limits and they are not added together**: the
65536-route bound and the 65536-entry bound are separate caps on separate structures, and a
relay that remembers 65536 routes with one mark each is at its mark bound and, separately, at
its cache bound. A relay's total protocol state is therefore **at most 2.625 MiB of marks plus
2 MiB of cache** for a relay that keeps one mark per route, and **at most 21 MiB of marks plus
2 MiB of cache** in the worst case of eight marks per route — plus the destination's own state
where it is the destination. An operator SHOULD size for the worst case.

**The destination's state.** The duplicate set is bounded at **65536 pairs × 64 bytes = 4 MiB**
(the pair is two 32-byte values). A source that sends more than 65536 messages on a route
before the destination evicts will have its later messages **accepted**, because the pair is no
longer in the set; the destination MUST evict in a deterministic order (oldest first) and
MUST NOT evict a pair it has not yet seen.

**In-flight envelopes.** A relay's in-flight memory is a function of how many envelopes it
holds at once, and the RFC bounds neither. v1.4.7 bounds it: **a relay SHOULD NOT hold more
than 64 envelopes in flight at once**, and a source SHOULD pace its emissions to that. The
bound is a SHOULD, because the right number depends on the relay's capacity, but an
implementation MUST NOT let the in-flight set grow without bound.

**The CPU target is per envelope of a stated size.** §Performance Targets states a per-hop CPU
target, and a maximum-size envelope is 68816 bytes — the arithmetic maximum, constructible on
an all-unbounded route, and 65254 bytes on any route with a finite carrier (§2.7.5, Vector 13)
— against a minimum of 320 plus 370
times the hop count plus a zero-length payload. A per-hop CPU figure is therefore meaningless
without the envelope size it was measured at, and the two ends of the range differ by a factor
of more than **sixty** — 68816 bytes against the **1060-byte** smallest conforming envelope
(§3.2). (Corrected in v1.8.0: v1.7.0 said "more than two hundred", which was computed against
a 320-byte floor that **no conforming envelope can have**: the minimum permitted route is two
hops, so the smallest conforming envelope is 1060 bytes.) v1.4.7 states that **the per-hop CPU target is measured on an
envelope of 1024 payload bytes at the maximum permitted hop count**, so that two operators'
numbers are comparable.

## Adversary Analysis

The 5-Question Adversary Test, answered for **the specification as corrected by revision
1.23.0** (corrected in v1.23.0: the pointer was still at revision 1.22.0 — it had itself
been corrected in v1.22.0: the pointer was still at revision 1.21.0 — it had itself
been corrected in v1.21.0: the pointer was still at revision 1.20.0 — it had itself
been corrected in v1.20.0: the pointer was still at revision 1.19.0 — it had itself
been corrected in v1.19.0: the pointer was still at revision 1.18.0 — it had itself
been corrected in v1.18.0 from revision 1.17.0 — it had itself
been corrected in v1.17.0 from revision 1.16.0 — it had itself
been corrected in v1.16.0 from revision 1.15.0, which had been corrected in v1.15.0 from
revision 1.14.0, which had been corrected in v1.14.0 from
revision 1.13.0, which had been corrected in v1.13.0 from revision 1.12.0, which had been
corrected in v1.12.0 from revision 1.6.0, which was already
stale at v1.6.1, and v1.4.9 had pointed at revision 1.4.4; **seventeen** rounds of
specification
changes have landed since v1.6.0, including the drop-reason registry and its eighteen names,
the split of the `MAX_PLAINTEXT` rules, the `OrrError` count, the §4.1 family-table
restructure, the cover-route construction, the §2.3 relay-knowledge correction, the v1.12.0
registry closures, the v1.13.0 AEAD-failure closures, the v1.14.0 Error Handling table
closures, the v1.15.0 code-claim closures, the v1.16.0 test-vector re-derivation closures, the
v1.17.0 historical-record closures, the v1.18.0 dependent-record closures, the v1.19.0
record-arithmetic closures, the v1.20.0 mechanical-check closures, the v1.21.0
mission-rules closures, the v1.22.0 archived-record closures and the v1.23.0 cost-model
closures. The five answers below were re-checked against
the v1.23.0 text).
The shipped code does not implement the corrected protocol (§Key Files to Modify
says so, and the review record says so), so the defense answer distinguishes what the
SPECIFICATION provides from what the CODE currently provides.

| Question                             | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | The peers that hold a name and not a key: a source that knows a destination's gateway id but not its key material; a destination that receives a payload no relay can read; and a network operator whose relays learn nothing about the payload's contents. The beneficiaries are exactly the parties the protocol's isolation rules name.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **What does it cost them?**          | One AEAD per hop per message purpose, one X25519 agreement per hop, one keyed MAC per hop, and a durable counter write per message at the source.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| **What do they gain if successful?** | Against a relay: the payload — unless the relay is the exit, which can substitute a well-formed destination layer of its own and thus replace the payload without reading it (§3.3). Against an observer: the payload's contents, the route beyond the next hop, and the destination's key material. Against the source: nothing — the source chose the route. The defenses that make those gains unavailable are the per-purpose nonces (§4.2), the per-hop MAC over the whole inner payload (§3.1 step 2k), the destination layer as the innermost layer (§2.7.4), and the fresh per-message ephemerals (§3.1).                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| **What's our defense?**              | The corrected construction: one AEAD per purpose with domain-separated nonces and no shared (key, nonce); fresh per-message ephemeral keys that are not derivable from public data; a route id that binds the ordered hop list; a Merkle-bound route root with specified verification; a destination layer that gives the payload confidentiality against the relays but **no source authentication** — any holder of the destination's static public key can mint one (§2.7.4, §3.1 step 1, §3.3); a durable per-route message-id uniqueness rule with a relay-side freshness witness; a separated MAC key compared in constant time; and explicit bounds on hops, payload and state. **What the construction does _not_ give:** the destination layer carries **no source authentication**, so the exit relay can substitute the payload (§3.3); the hop agreement is ephemeral-**static**, so a relay's static key exposes its past and future hop layers (§3.3); and the relay's replay state is bounded and flushable by an authenticated flood (§10.2). |
| **What's the residual risk?**        | The destination layer gives no forward secrecy against the destination's own static key (§3.3). The cleartext header leaks per-route volume, the route length and the existence of a destination layer (§Security Considerations → Traffic Analysis). The route commitment is a self-consistency check, not an authentication of the route (§2.6). The destination layer is a static-key agreement: the destination contributes no per-message entropy. The only contributory element is the mandatory all-zero shared-secret rejection (§3.3), which rejects the degenerate small-order points and nothing more — it is not contributory behaviour in the sense of the destination influencing the session key. **And the hop agreement has no forward secrecy at all against a relay's key compromise** (§3.3), which the v1.3.x text claimed otherwise. And until mission `0858b` lands, the code implements none of the corrected protocol, so the onion **MUST NOT** be advertised as providing relay-resistant confidentiality.                         |

### In the CODE today: none of these is implemented

**The live defects are thirteen.** They are not the five the round-2 review counted (corrected
in v1.4.0, after the round-5 crypto lens checked the shipped derivations field by field), and
not the eight the round-7 count gave: the count has grown twice, and it has grown because each
round read the shipped code more carefully than the last. **The enumeration is a floor, not a
count, and the mission must not treat it as one.**

1. **One nonce for two purposes** in one layer — the instruction block and the payload blob
   share a `(key, nonce)`.
2. **No `message_id` in the session-key derivation** (`derive_hop_session_key`,
   `crates/octo-network/src/orr/session.rs`).
3. **No `message_id` in the nonce derivation** (`derive_hop_nonce`, the same file) — so the
   `(key, nonce)` pair is **identical for every message on a route**, not merely shared between
   two purposes inside one message. The round-2 C1 row described only the within-message
   variant; this is the cross-message variant and it is at least as severe.
4. **Unkeyed BLAKE3 hop MAC** over the session key, compared with a non-constant-time `!=` —
   the _unkeyed_ form is in `compute_hop_mac` (`crates/octo-network/src/orr/session.rs`) and
   the _non-constant-time comparison_ is at `onion.rs:193`, in the **relay-side
   `peel_layer`**; the two defects are in different places. (Corrected in v1.15.0: this defect
   said the comparison is "at its call site in `construct_onion`", but `construct_onion`
   performs **no comparison at all** — it is the _construction_ side, and it computes the MAC
   rather than checking one. The comparison a relay performs is in `peel_layer`.)
5. **The ephemeral private key derived from the public `route_id`** (`derive_ephemeral_private`,
   `crates/octo-network/src/orr/onion.rs`).
6. **No AAD at all.** Every AEAD call in the shipped code passes an **empty** AAD
   (`crates/octo-network/src/orr/onion.rs`, the calls at `construct_onion` and `peel_layer`).
   The RFC's AAD binds the hop index, the route id, the message id and the purpose into every
   ciphertext; the shipped code binds **none** of them, so the ciphertexts are malleable across
   hops and across messages in a way the specification forbids. **This is the most severe of
   the thirteen.**
7. **No destination layer.** The shipped code encrypts the **bare payload** — there is no
   `DestinationLayer` descriptor, no `dest_key`, no `dest_ephemeral_public` on the wire — so
   the exit relay recovers the plaintext directly. The specification's destination layer is
   entirely absent, and with it the exit relay's isolation.
8. **The hop MAC preimage lacks the fields the specification requires.** The shipped MAC covers
   neither the outer header's `layered_route_root` and `hop_count` nor the **payload blob's
   4-byte length prefix**, which is the omission the specification calls exploitable.
   (Corrected in v1.15.0: this defect said the shipped MAC covers "neither … nor the payload
   blob", which was **wrong** — `compute_hop_mac` takes the payload blob as its second
   argument and the blob **is** covered, at `onion.rs:126` and `onion.rs:192`. What is missing
   is the blob's **length**, which §3.1 step 2k requires and the specification binds; without
   it a blob can be re-framed.)
9. **`derive_route_id` omits the layered route root, the `route_nonce` and the domain label**
   (`crates/octo-network/src/orr/types.rs`). The shipped route id is therefore not the §2.1
   route id at all: it does not bind the middle hops (C3, unclosed) and it is not
   domain-separated.
10. **`compute_layered_route_root` is a flat hash, not the §2.6 Merkle tree**
    (`crates/octo-network/src/orr/types.rs`). The shipped route root binds the hop leaves in a
    concatenation, not in the tree the specification defines, so the inclusion path of §2.6 has
    nothing to verify against it.
11. **No all-zero shared-secret check** anywhere in the onion path, though §3.3 makes it a MUST
    on both sides of every agreement.
12. **No replay state in the onion path at all** — neither the freshness mark nor the replay
    cache of §10.2 exists in the shipped code, so the replay defence is entirely absent.
13. **`OnionHop` has no `inclusion_path` field** (`crates/octo-network/src/orr/types.rs`), so
    the 354-byte hop record of §2.7.2 — and therefore the hop MAC's coverage of the path — does
    not exist in the code either.

All thirteen are live in `crates/octo-network/src/orr/`. Defects 1 to 5 were found by the
round-2 review and re-confirmed by the round-5 crypto lens; defect 6 was found by the round-7
review and is the most severe of the thirteen; defects 7 to 13 were added by the round-7 and
round-8 reviews as each read the shipped code more carefully than the last.

## Performance Targets

| Metric                 | Target                                                                                                                                                                                                                                                                                                                                | Measurement                                                                                                                                                     |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Onion construction     | <10ms                                                                                                                                                                                                                                                                                                                                 | 5-hop route with ChaCha20-Poly1305                                                                                                                              |
| Per-hop decryption     | <2ms                                                                                                                                                                                                                                                                                                                                  | Single layer peel + forward, **measured on an envelope of 1024 payload bytes at the maximum permitted hop count** (§Operational Requirements states this basis) |
| End-to-end latency     | <1s                                                                                                                                                                                                                                                                                                                                   | 5-hop route across 3 transport types                                                                                                                            |
| Cover traffic overhead | **≤ 30% of the total** (cover envelopes ÷ all envelopes the domain emits; the denominator is the **total**), i.e. `COVER_RATIO ≤ 4285` basis points (`r/(1+r) ≤ 0.30`). A cover-over-real ratio of 0.3 — 3000 basis points — is 23% of the total. The **target** is this row's, and §Operational Requirements derives the cap from it | Cover envelopes and real envelopes counted over the domain's configured rate window (§6.2), per domain                                                          |
| Key derivation         | <1ms                                                                                                                                                                                                                                                                                                                                  | HKDF-BLAKE3 per hop                                                                                                                                             |
| Route construction     | <5ms                                                                                                                                                                                                                                                                                                                                  | DRS-based 5-hop selection                                                                                                                                       |
| Throughput per gateway | >500 onion/s                                                                                                                                                                                                                                                                                                                          | Sustained onion processing                                                                                                                                      |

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

| Attack                                     | Impact | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------------------------------------ | ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Timing correlation                         | High   | **Stated, not mitigated.** Cover traffic is a **rate** (§6.2) and this protocol has **no jitter and no timing model** (§6.3), so a timing correlation is not mitigated                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Size analysis                              | Medium | **Stated, not mitigated.** The envelope's length is `320 + 370 × hop_count + payload` (§2.7.5), so the **hop count and the payload length are public** to every relay and to a passive observer. **Cover traffic does not hide the presence of real traffic** in this RFC — it is a rate with no timing model and no volume equality (§6.3) — and nothing in this RFC pads the envelope to a fixed size; the fixed-size padding the v1.1.x text claimed does not exist. §2.3 states the route length as public                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Volume analysis                            | Medium | **Stated, not mitigated.** The source's volume per route is public (§What This Protocol Does Not Do, item 3). The cover traffic's proportional term scales the **rate** a source emits, it is **off by default** (§6.2), and it neither equalizes the volume nor hides it (§6.3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Intersection attack                        | Medium | Mission-scoped anonymity sets                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Per-route message volume                   | Medium | **Stated, not mitigated.** The `message_id` is in the cleartext header, so any observer can count a source's messages per route. The relay's hop index is in the cleartext hop record, so the route length is public too (§2.3). The route commitment does not hide either. **The `freshness_witness` leaks more precisely than the `message_id`**: it is the source's **per-route counter** (§10.1) and it is in the cleartext, so an observer sees not only how many messages a route carries but **their order and their spacing** — and can therefore separate two sources' interleaved traffic on the same carrier and detect a route's traffic gaps. The `message_id` is a **keyed** digest and so leaks only the count, not the order; the witness leaks the order. **This is not mitigated** — the witness is on the wire because §10.2's replay defence depends on it (§Implicit Assumptions Audit A10)                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Destination identification from the header | Medium | **Stated, not mitigated.** `dest_ephemeral_public` is in the cleartext header (§2.7.1) and is visible to every relay and to a passive observer. A relay cannot derive `dest_key` from it — that needs the destination's static private key — so it cannot identify the destination by computation, but it learns that a destination layer exists. The **exit** relay learns the destination's gateway id outright (§2.7.3 states this), because it must forward to it; §2.7.1 states this and this revision does not mitigate it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Outer-header tampering                     | Medium | **Denial of service, not forgery — for a keyless network attacker.** The hop MAC covers the header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`; the three remaining header fields — the `route_nonce`, the `dest_ephemeral_public` and the `protocol_version` — are not covered. Rewriting a **covered** field makes the hop MAC fail. Rewriting an **uncovered** one does **not** fail any AEAD at a relay: rewriting `dest_ephemeral_public` makes the **destination's** AEAD fail, so the envelope is dropped at the destination rather than at a relay, and rewriting `protocol_version` is caught by the **version gate** (§2.7.6) — and rewriting `route_nonce` is a **no-op**, because it changes nothing any receiver computes (§10.1). (Corrected in v1.7.0: v1.6.0's version of this row said that rewriting an uncovered field "makes the AEAD fail, so the envelope is dropped", which is true for **none** of the three fields, and contradicted §10.1, which had already been corrected.) **The exception is the exit hop**, which holds `mac_key[exit]` and the destination's static public key: it can re-MAC a substituted blob and rewrite `dest_ephemeral_public` freely, so it **can** produce an accepted envelope — see the destination layer's limits in §3.3 and the payload-substitution row below |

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

**Which rounds this section records (stated in v1.17.0).** The table below records the
**2026-11-20-onward** series: **rounds 2 through 27**, twenty-six rounds, one row per lens,
so a round that ran two lenses has two rows. The **2026-05-27 review** is recorded in
`§Version History` instead, in the `1.1.0` row, which names it a "Round 1 adversarial
review" of **35 findings** "across rounds 1–4" — the four rounds of that earlier series are
**counted as one round** here, which is how round 14's own narrative counts them ("the
previous **thirteen** rounds" behind it). It has **no surviving artifact** and no row in the
table below, because the artifacts of that period were not kept in the form the later rounds
use.

**A count of this document's rounds is therefore only meaningful with its subject stated.**
The table records rounds 2 through 27 of the later series; the version history's `1.1.0` row
records the earlier one; and the two series share the word "round". Every statement in this
document that counts rounds says which set it means — and the mission's counts are corrected
to match.

### Review rounds

| Round                                                                                                                                                                 | Date       | Artifacts                                                                                                                                                                         | Findings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rounds 1–4                                                                                                                                                            | 2026-05-27 | `docs/reviews/rfc-0858-adversarial-review-final.md`, `docs/reviews/code-review-r1-ocrypt-dps-pce.md`, `docs/reviews/code-review-r1-mon-drs-dom-orr-porelay.md`                    | 35 findings, reported as "fixed"                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Round 2 (layered onion)                                                                                                                                               | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r2-crypto.md`, `docs/reviews/orr-layered-onion-review-r2-routing.md`, `docs/reviews/rfc-0858-conformance-and-acceptance-review-r2.md`      | 67 raw findings across three lenses, **57 distinct** after de-duplication                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 3 (spec completeness, gap and acceptance, crypto)                                                                                                               | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r3-consistency.md`, `docs/reviews/orr-layered-onion-review-r3-gap-and-acceptance.md`, `docs/reviews/orr-layered-onion-review-r3-crypto.md` | **64 findings** across three lenses: consistency 19 (1C/5H/9M/4L), gap and acceptance 34 (4C/10H/16M/4L), crypto 11 (2C/5H/3M/1L) — **7 CRITICAL, 20 HIGH, 28 MEDIUM, 9 LOW**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Round 4 (bounded verification of v1.3.1)                                                                                                                              | 2026-11-20 | `docs/reviews/orr-layered-onion-review-r4-verification.md`                                                                                                                        | **5 findings**: 1 HIGH, 3 MEDIUM, 1 LOW — five bounded checks over the wire-format arithmetic, the instruction layout, the destination layer and the published vectors                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Round 5 (full re-derivation of v1.3.2)                                                                                                                                | 2026-11-21 | this section                                                                                                                                                                      | The re-derivation that produced v1.3.2: it rebuilt every vector from the text with an independent implementation and found **four structural defects** that round 4's bounded checks could not reach                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Round 5 (two independent lenses over v1.3.2)                                                                                                                          | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r5-wire-and-layering.md`, `docs/reviews/orr-layered-onion-review-r5-crypto.md`                                                             | **36 findings** — wire 16 (1C/7H/5M/3L), crypto 20 (2C/4H/7M/7L): **3 CRITICAL, 11 HIGH, 12 MEDIUM, 10 LOW**. The three CRITICALs were claims the document made about itself                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Round 6 (two independent lenses over v1.4.0)                                                                                                                          | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r6-wire-and-layering.md`, `docs/reviews/orr-layered-onion-review-r6-crypto.md`                                                             | **45 findings** — wire 22 (2C/4H/7M/9L), crypto 23 (0C/5H/9M/9L): **2 CRITICAL, 9 HIGH, 16 MEDIUM, 18 LOW**. The two CRITICALs were stale restatements of the v1.3.x text                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 7 (two independent lenses over v1.4.1)                                                                                                                          | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r7-wire-and-layering.md`                                                                                                                   | **30 findings** — wire 10 (0C/2H/4M/4L), crypto 20 (1C/8H/8M/3L): **1 CRITICAL, 10 HIGH, 12 MEDIUM, 7 LOW**. (Corrected in v1.20.0: this row stated the **wire lens's** ten findings as the round's total and omitted the crypto lens's twenty — the round had **30** findings, as this row's narrative, the `1.4.2` row of the Version History and the mission's round table all said.) The count halves from round 6, and the two HIGHs are both places where a procedure restated a specification incompletely                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Round 8 (two independent lenses over v1.4.2)                                                                                                                          | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r8-wire-and-layering.md`, `docs/reviews/orr-layered-onion-review-r8-crypto.md`                                                             | **19 findings** — wire 10 (0C/3H/3M/4L), crypto 9 (2C/4H/2M/1L): **2 CRITICAL, 7 HIGH, 5 MEDIUM, 5 LOW**. Both CRITICALs were a construction the document pinned and its own vectors contradicted                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Round 9 (re-derivation plus a direct pass over v1.4.3)                                                                                                                | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r9-vectors.md`                                                                                                                             | **10 findings** — **2 CRITICAL, 1 HIGH, 5 MEDIUM, 2 LOW**. Both CRITICALs were the v1.4.3 amendment's own changes, printed in one place and not in another                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Round 10 (the vector suite as a conformance suite; internal numeric and cross-reference consistency)                                                                  | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r10-vectors.md`, `docs/reviews/orr-layered-onion-review-r10-numeric.md`                                                                    | **40 findings** — **1 CRITICAL, 1 HIGH, 26 MEDIUM, 12 LOW**. Every published byte reproduced; the findings were a broken section, a broken table, three cross-RFC mis-citations, an undefined field and the suite's coverage gaps                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Round 11 (the implementer's simulation: read the RFC as a specification to be implemented)                                                                            | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r11-implementer.md`                                                                                                                        | **35 findings** — **0 CRITICAL, 6 HIGH, 19 MEDIUM, 10 LOW**. Every finding is a place where the text left an implementer to guess, and six of them were places where two halves of the document disagreed with each other                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 12 (the operator's view; the cross-RFC interface pass)                                                                                                          | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r12-operator.md`                                                                                                                           | **34 findings** — **1 CRITICAL, 12 HIGH, 19 MEDIUM, 2 LOW**. The CRITICAL was introduced by round 11's own closure, which named a CoverPolicy variant that does not exist                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 13 (the relay and the destination, plus the audit of round 12's own closures)                                                                                   | 2026-11-21 | `docs/reviews/orr-layered-onion-review-r13-relay-destination.md`                                                                                                                  | **23 findings** — **2 CRITICAL, 4 HIGH, 15 MEDIUM, 2 LOW**. Both CRITICALs were a rule the document stated in one section and did not perform in the other, and the audit of round 12's closures found four more                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Round 14 (the fresh-eyes lens: does the document deliver what it claims?)                                                                                             | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r14-fresh-eyes.md`                                                                                                                         | **19 findings** — **1 CRITICAL, 11 HIGH, 5 MEDIUM, 2 LOW**. The CRITICAL was a claim (§10.2's audit hook) that the document's own §2.1 denied and that no third party could perform; six HIGHs were summaries and threat tables asserting properties the body had already disowned                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Round 15 (the conformance-test lens, and the audit of round 14's own closures)                                                                                        | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r15-conformance-lens.md`                                                                                                                   | **18 findings** — **2 CRITICAL, 4 HIGH, 11 MEDIUM, 1 LOW** — plus **3 more** from the audit of round 14's closures. Both CRITICALs gave an implementer two incompatible rules: a cover-rate formula that omitted its own unit's scale, and a duplicate-pair insertion point stated twice with the duplicate check in between                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Round 16 (the single-source-of-truth lens, the attacker lens, and the audit of round 15)                                                                              | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r16-sot-and-attacker-lens.md`                                                                                                              | **16 findings** — **1 CRITICAL, 3 HIGH, 10 MEDIUM, 2 LOW** — plus **4 more** from the audit of round 15's closures. The CRITICAL was round 15's own envelope-maximum closure, false on the document's terms: the 68816-byte maximum **is** constructible on an all-unbounded route. Two HIGHs were a preimage restated wrongly in §4.1 and a cover-route construction that handed the observer a length oracle                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Round 17 (the wire-byte and crypto-binding audit)                                                                                                                     | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r17-wire-byte-lens.md`                                                                                                                     | **7 findings** — **1 HIGH, 3 MEDIUM, 3 LOW** — plus **5 more** from the audit of round 16's closures. **The bytes are clean**: every offset and size recomputes, and about sixty published vector values reproduce exactly. The HIGH was the §Security Considerations section's header-tampering row, which contradicted §10.1 on what a rewrite of an uncovered field actually does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Round 18 (the quotation sweep: every characterization of another section, checked against the current text)                                                           | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r18-quotation-sweep.md`                                                                                                                    | **17 findings** — **0 CRITICAL, 6 HIGH, 7 MEDIUM, 4 LOW** — plus **4 more** from the audit of round 17's closures. The HIGHs were §2.3 claiming a relay learns the previous hop's gateway id (which §2.7.2 denies), §10.1 saying a rewritten route_nonce is dropped (which §10.1 itself denies), and §Error Handling saying three variants are absent from the enum that has carried them since v1.4.7                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Round 19 (the dependent-RFC sweep: the other RFCs' characterizations of ORR)                                                                                          | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r19-dependent-rfc-sweep.md`                                                                                                                | **24 findings** — **2 CRITICAL, 9 HIGH, 9 MEDIUM, 4 LOW** — plus **11 more** from the audit of round 19's own closures. Both CRITICALs were prescriptions in other RFCs: RFC-0853's v1-era key derivation, which RFC-0858 forbids, and RFC-0850's onion-hop frame, which RFC-0858 cannot accept. Five documents outside RFC-0858 are amended                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Round 20 (the closure-verification lens: is each round-19 closure actually closed?)                                                                                   | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r20-closure-verification.md`                                                                                                               | **15 findings** — **0 CRITICAL, 5 HIGH, 5 MEDIUM, 5 LOW**. Every one is a round-19 closure written in one section and left standing elsewhere, and two are newly wrong rather than merely incomplete. The most consequential finding was **older than round 19**: round 18's §2.3 closure was recorded but **never applied**, so §2.3 was byte-identical in v1.7.0, v1.8.0 and v1.9.0, and round 19's three neighbour amendments then stated its opposite                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 21 (the propagation lens and a fresh-eyes correctness pass)                                                                                                     | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r21-fresh-eyes.md`                                                                                                                         | **11 findings** — **2 HIGH, 5 MEDIUM, 4 LOW**. Round 20's fifteen closures all held, and the fresh-eyes pass found two HIGHs in the **reason-name registry** — a rule that formed a reason name invalidated **six of the registry's own thirteen normative names**, and `HighWaterStateLost`'s MUST to be exposed as a distinct signal had **no name in the exhaustive registry** to expose it under. The registry now has **fourteen**. A positive result: the pass re-implemented the crypto from the text alone and re-derived **all thirteen vectors byte-exactly**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Round 22 (the registry and operational-text lens: every reason name, every drop, every count)                                                                         | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r22-registry-and-ops-lens.md`                                                                                                              | **12 findings** — **1 HIGH, 9 MEDIUM, 2 LOW**. Round 21's eleven closures all held. The **HIGH** was that **four of §3.2's drops had no reason name and no `OrrError` variant at all** — the gateway-id mismatch, the instruction block's AEAD failure, the instruction block's non-zero padding or reserved bytes, and the transport-vector-root mismatch — so an implementer had to invent a name for each, and the registry forbids inventing one; four variants and four names are added and §3.2 now names them. The **MEDIUMs** were a fifth un-named drop, a registry name (`version_unsupported_source`) that **no rule raises** and that is therefore deleted, the `replay` row's actor and citations, §4.1's family table's exhaustiveness claim (five **unlabelled** BLAKE3 constructions sit outside it), the stale revision pointer in §Adversary Analysis, the replay-window eviction predicate (differing by one between §10.2 and the Operational Requirements), `high_water_state_lost`'s metric identifier (it was counted as a **drop**, and it is not one), and the `freshness_witness`'s **unaccounted leakage**. The **LOWs** were two truncated sentences and the registry's own actor tally                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Round 23 (the dry check: every round-22 closure verified, and every registry **citation** checked against the section it names)                                       | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r23-dry-check.md`                                                                                                                          | **2 findings** — **1 HIGH, 1 MEDIUM**. Round 22's twelve closures **all held** — the second consecutive round whose closures all verified — and every derived claim recomputes correctly (eighteen names, twenty-three variants, seven exception rows, the actor tally, and every dropping step naming its variant at the step). The **HIGH** was that **§3.2 step 14 — the payload blob's AEAD open — named no variant and no reason name**, so the procedure carried no instruction for the protocol's most likely rejection, while the registry **cited step 14** as the home of `decryption_failure`. The **MEDIUM** was that the **destination's own AEAD open had no name at all**: the document describes **three** AEAD opens (the payload blob's `0x00`, the instruction block's `0x01` and the destination layer's `0x02`) and named the failure of **one**. A new variant, a new reason name and a new registry row are added, and the registry now has **eighteen** names                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Round 24 (the citations, one level deeper: every registry in the document, and the Error Handling table audited against the registry and against §2.4)                | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r24-error-handling-table.md`                                                                                                               | **2 findings** — **1 MEDIUM, 1 LOW**. Round 23's two closures **both held**, and every derived claim recomputes correctly. The **wider sweep found no other defect**: every `§3.2 step N` citation resolves, every registry citation resolves, every cross-RFC reference is correctly attributed, all fourteen KDF labels are in §4.1's family table, and the carrier and wire-format arithmetic is exact. The **MEDIUM** was that the Error Handling table's **first row** — the relay's own hop index not below the header's `hop_count` — named `InvalidHopIndex` but **not** the reason name `invalid_hop_index`, which §2.4 assigns to it explicitly, while the table's **other** `InvalidHopIndex` row (the header's `hop_count` out of range) does carry it. The **LOW** was that the registry's `oversize` row's actor was "relay" while the Error Handling table has a **source-side** `oversize` row, and the registry's own citation (§2.7.7) is where that source-side rule lives. The registry now has **eighteen** names, `OrrError` has **twenty-three** variants, and the actor tally is recomputed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Round 25 (the code lens: every claim the RFC makes about the shipped code, checked against the tree)                                                                  | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r25-code-lens.md`                                                                                                                          | **8 findings** — **1 HIGH, 5 MEDIUM, 2 LOW**. **All thirteen live code defects the RFC enumerates are live**, and the majority of the RFC's forty code claims were checked and **hold** — the RFC's characterisation of the substrate is sound. The **HIGH** was in the **test vectors**, not the code: Vector 2c's published instruction block is **95 bytes, not 96**, because one `d2` byte pair is missing from its `domain_id`, so every field after it is shifted — the block parses as `priority = 0x0503`, `censorship_score = 0` and 25 reserved bytes, against the RFC's own prose "D2 x 32 / priority 5 / bandwidth 3 / censorship 3" and the normative layout of §2.7.3. The **MEDIUMs** were that the RFC's list of **what the code's error enum lacks** named **five** variants where **thirteen** are missing, seven rounds out of date; that the RFC's account of the shipped hop MAC wrongly said it does not cover the payload blob (it does — what is missing is the blob's length); that the RFC put the non-constant-time MAC comparison in `construct_onion`, which performs no comparison at all, rather than in `peel_layer`; and that the RFC pointed at the **dead, forbidden** `ocrypt/onion.rs` as the home of the RFC-canonical `ocrypt:onion:v2:*` derivation, which exists nowhere in the tree. The **LOWs** were the AEAD's contradictory execution class (§4.1 says Class B, the §RFC-0008 table says Class A) and §4.1's claim that §Implementation Phases reconciles the code's class annotations, which it does not                                                                                                                                                                                                                                                                                                               |
| Round 26 (the vectors re-derived: every published value recomputed from the text alone, with no reference to the published value)                                     | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r26-vector-rederivation.md`                                                                                                                | **1 finding** — **1 MEDIUM**. **Every published value reproduces.** The whole chain was re-derived from the document's own text — BLAKE3, the section 4.1 extract-and-expand construction, ChaCha20-Poly1305 and X25519 — and every value matches: the three transport vector roots, the three hop leaves, the Merkle root, all three inclusion paths and the root recomputed from each, both halves of Vector 1, the keyed message id, the ephemeral publics and all three shared secrets, all three session keys with their six nonces and three MAC keys, the destination key and nonce, the keyed hop MAC, both replay keys, the diversity digest in both widths, the relay and transport hashes, the route commitment, **the three instruction blocks decrypted from the published ciphertexts**, **the destination descriptor decrypted**, both XOR assertions in the corrected construction and both in the legacy one, and all nine cells of Vector 13's carrier table. The **MEDIUM** was about the RFC's **honesty**, not its protocol: section Test Vectors claimed that "every value below reproduces from the text", and rounds 21 and 22 both recorded that claim as a **positive result** — but it was **false for one vector for at least three revisions**, and the claim was asserted as verified. Round 26 also **proved** round 25's correction is the right one rather than a guess: hop 1's published `encrypted_next_hop` **decrypts** to exactly the corrected 96-byte value, and the old 95-byte value does not decrypt to anything                                                                                                                                                                                                                                                                                                          |
| Round 27 (the historical-record lens: the version numbering, the round numbering, the per-round counts, and every statement the document makes about its own history) | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r27-historical-record-lens.md`                                                                                                             | **7 findings** — **1 HIGH, 4 MEDIUM, 2 LOW**. Rounds 19 to 26 audited the protocol's rules, its registries, its citations, its claims about the shipped code and its published vectors. **None of them audited the record** — and a statement about the document's own history has no internal referent to keep it honest, so it rots silently. The **HIGH** was that the Version History table carried **two** `1.15.0` rows that **contradict each other**: an earlier draft of round 25's entry saying "3 findings (1 MEDIUM / 2 LOW)" — written before the HIGH was merged in and never removed — beside the completed entry saying "8 findings (1 HIGH / 4 MEDIUM / 2 LOW)", which is the count the Adversary Review table and the mission both carry. A reader of the version history got two accounts of the same round, one of which omits the HIGH entirely. The **MEDIUMs**: the table was **not ascending** — rounds 19 and 20 appended their rows at the bottom instead of inserting them, so `1.9.0` and `1.10.0` sat after `1.16.0`, while the mission asserted as a closed gap that "the version history is ascending and complete"; the record said there were **fifteen** KDF labels in §4.1's family table when the table has **fourteen** (the fifteenth string a scan finds is the family wildcard itself); the mission's four round counts were stale by one round; and the document's own rounds were **counted two ways** — the 2026-05-27 series in the `1.1.0` row and the 2026-11-20-onward series in the table share the word "round", and the section now says which is which. The **LOWs**: round 14's narrative gave two different counts for the same set of prior rounds in one sentence, and the "the wire format is confirmed sound for the twenty-seventh time" ordinal was literally false for the rounds that found wire defects |
| Round 28 (the dependent-record lens: the neighbours' own statements about ORR, re-checked after eight revisions of the subject)                                       | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r28-dependent-record-lens.md`                                                                                                              | **3 findings** — **3 MEDIUM**. Round 19 amended the neighbour RFCs against RFC-0858 v1.9.0; **eight revisions later**, three of their statements about ORR had gone stale. The **first** was RFC-0853 §10's claim that "RFC-0858 §4.1's family table **is exhaustive**" — RFC-0858 v1.12.0 scoped that obligation to the **labelled** derivations, because five **unlabelled** `BLAKE3-256` constructions sit outside the table, so the Accepted substrate asserted an exhaustiveness the subject had withdrawn. The **second** was RFC-0853 §10 and RFC-0856 §11.1, which both said they stated RFC-0858 §2.3's partition **exactly** — and RFC-0858 v1.12.0 added a **third public fact**, the source's per-route message ordering, which neither listed; RFC-0853's threat table's de-anonymization row did not account for it either. The **third** was the architecture document's module table, which pinned **four stale versions** of the RFCs it describes — RFC-0858 at v1.10.0, seven revisions behind, and RFC-0850, RFC-0853 and RFC-0856 each one behind — none of them updated when the ORR loop's own amendments moved them                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Round 29 (the record's arithmetic: every per-round total checked against its own severity breakdown and against the round's own artifact)                             | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r29-record-arithmetic-lens.md`                                                                                                             | **5 findings** — **3 HIGH, 2 MEDIUM**. The review record's own numbers did not add up. The **HIGHs**: round 6's total was **43** where the two lenses had **22** and **23** findings — the crypto artifact's own counts are 0 CRITICAL / 5 HIGH / 9 MEDIUM / 9 LOW, which is **23**, and the RFC's own combined breakdown, 2 CRITICAL / 9 HIGH / 16 MEDIUM / 18 LOW, is **45** — so the record contradicted itself and the artifact, and had done since v1.4.1, **twenty-three revisions**; and round 12's total was **36** where its artifact's own summary reads "**34 findings: 1C/12H/19M/2L**", so the breakdown was right and the total wrong. The **third HIGH** was structural: the narrative carried a **duplicated, empty heading** — `### Round 25 — the code lens` appeared **twice, consecutively** — and the narrative rounds were **not in order** at all: 3 to 18 ascending, then 26, 27, 28, 25, 25, 24, 23, 22, 21, 20, 19. The **MEDIUMs**: round 25's breakdown summed to **7** while its total said **8** — the artifact's eight findings are F1 HIGH, F2 to F6 MEDIUM, F7 and F8 LOW, so the breakdown is 1 HIGH / 5 MEDIUM / 2 LOW                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 30 (the mechanical check: the record's arithmetic, ordering and uniqueness turned into a linter, and the linter's first finding)                                | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r30-mechanical-check-lens.md`                                                                                                              | **1 finding** — **1 HIGH**, plus the linter itself. Round 29's lesson was that the defect class it had just closed was **reintroduced by the round before it**, and the only answer to that is to stop relying on a careful read. **`scripts/lint-orr-review-record.py` now checks the record**: the Version History's ascendingness, uniqueness and frontmatter agreement; the rounds table's ascendingness; the narrative's ordering, its duplicate headings and its empty headings; every per-round total against its own severity breakdown; and the three places the record states each round — the rounds table, the Version History and the mission — against each other. **The linter's first finding was a HIGH it could not have been missed by reading**: the rounds table's row for **round 7** stated the **wire lens's ten findings** as the round's total and omitted the crypto lens's twenty entirely, so the row read "10 findings — wire 10 (0C/2H/4M/4L)" where the round had **30** (1 CRITICAL / 10 HIGH / 12 MEDIUM / 7 LOW) — the round's own narrative, the `1.4.2` Version History row and the mission's table all said 30, and only the rounds table disagreed                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Round 31 (the mission's own rules: every requirement the RFC gained in rounds 20 to 30, and every count the mission states)                                           | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r31-mission-rules-lens.md`                                                                                                                 | **4 findings** — **2 HIGH, 2 MEDIUM**. Round 30 made the review record mechanical. Round 31 turns the lens on the **mission**, which is the other half of the specification's surface: the document an implementer actually works from. The **first HIGH** was that the mission stated the reason-name registry's exhaustive set as **seventeen names** and **listed them** — omitting `destination_decryption_failure`, which round 13 of the registry's history (round 23) added — while the same mission says **eighteen** elsewhere: an implementer working from the mission would have implemented seventeen names and exposed none for the destination layer's AEAD failure. The **second HIGH** was that the mission still listed **`version_unsupported_source`** among the registry's names — the name RFC-0858 v1.12.0 **deleted** because no rule raises it, so the mission was telling an implementer to expose a reason name that must never appear on a dashboard. The **MEDIUMs**: the mission said "the KDF family table is exhaustive", the claim v1.12.0 scoped to the labelled derivations — the twin of round 28's finding in RFC-0853, missed in the mission — and the mission stated the registry's count in **five places with four different values** and the enum's count in **two places with two values**, with nothing saying which was current. The mission now states the registry, the enum, the family table, the Error Handling table and the vector suite **once**                                                                                                                                                                                                                                                                                                                                                                  |
| Round 32 (the archived record: the two archived ORR missions, and the statements they still make about this protocol)                                                 | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r32-archived-record-lens.md`                                                                                                               | **8 findings** — **2 HIGH, 4 MEDIUM, 2 LOW**. The loop had audited the RFC's own record, the neighbours' records, the mission's rules and the code. What remained was the **archived** record of the work that built the code — and it is where the most damaging falsehoods had been left. **Mission 0858's acceptance criteria still claim "Forward secrecy via ephemeral X25519 keys per session"** — a property this protocol does not have, withdrawn from RFC-0853 in v1.2.0 and denied by §3.3 and by §What This Protocol Does Not Do item 1 — and still name the **`v1` KDF domains** that §4.1 forbids by name, with an info string that has no `message_id`. **Its Implementation Notes still say "Each relay knows ONLY: previous hop, next hop, local relay instructions"**, which is false in both directions: a relay does **not** learn the previous hop's gateway id, and it **does** observe the source's per-route message ordering. They also claim the cover traffic is "indistinguishable from real traffic", describe a replay protection the protocol does not use, and tick "`OrrError` enum with **all** error variants" when the shipped enum has ten of twenty-three. **Mission 0858a's note "Route rotation prevents long-term traffic analysis"** is a security claim this protocol does not make. Both missions are **amended** with a correction block that leaves the original text as the record and states what is no longer true                                                                                                                                                                                                                                                                                                                                                                                                   |
| Round 33 (the developer-facing record: the networking implementation guide, and the cost model this RFC states about itself)                                          | 2026-11-22 | `docs/reviews/orr-layered-onion-review-r33-developer-guide-lens.md`                                                                                                               | **3 findings** — **1 HIGH, 2 MEDIUM**. The **HIGH** was inside this RFC: **the Cost Model in §Economic Analysis contradicted the protocol's own normative defaults**. It printed `onion_relay_cost = base_relay_cost * hop_count * (1 + cover_traffic_ratio)` and said "`cover_traffic_ratio` is the percentage of decoy traffic (**default 20%**)" — while §6.2, §Operational Requirements and §Summary all state that both cover knobs **default to 0** and that a default deployment emits **no** cover traffic at all. The cost model named a constant the protocol does not define (`cover_traffic_ratio`), in the wrong unit (percent, where the protocol's `COVER_RATIO` is basis points), with a default that **switches cover traffic on**. The **MEDIUMs** were in `docs/07-developers/networking-implementation-guide.md`: its ORR module tree named **`construction.rs` and `peeling.rs`** — files that exist in neither the tree nor this RFC's §Key Files to Modify — omitted `onion.rs`, `session.rs` and `types.rs`, and put `OnionHop` in `route.rs` where it lives in `types.rs`; and its config example set `cover_traffic_ratio: 0.20`, propagating the cost model's wrong default into an operational configuration                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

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

| Earlier finding                                                    | Closed in the specification? | Closed in the code?                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------ | ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The `OrrError` taxonomy of §2.4 (added in the 2026-05-27 revision) | Yes                          | **Yes.** `crates/octo-network/src/orr/error.rs` carries all ten v1.2.0 variants with matching fields (the two v1.3.0 variants are added by this revision)                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Binding `route_id` into the nonce derivation                       | Yes                          | **Yes.** `crates/octo-network/src/orr/session.rs` binds `route_id` into the derivation info (the round-2 adjudication records it as closed)                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| The **KDF alignment** to one family (`ocrypt:onion:v2:*`)          | Yes                          | **No.** The shipped path uses the salts `"orr:hop_session:v1"` and `"orr:hop_nonce:v1"` with the info bytes in the opposite order; the `ocrypt:onion:v2:*` family **does not exist anywhere in the tree** — the module this row named as the canonical derivation, `crates/octo-network/src/ocrypt/onion.rs`, is the **dead, forbidden** parallel implementation that uses the `"ocrypt:onion:v1"` and `"ocrypt:onion:nonce:v1"` domains §Key Files to Modify orders **deleted**, so the RFC-canonical derivation has to be **written**, not found (corrected in v1.15.0)/ocrypt/onion.rs` with **zero call sites** |
| The **hop MAC key separation** from the AEAD key                   | Yes                          | **No.** The shipped `compute_hop_mac` is an unkeyed BLAKE3 over the session key (§4.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The **constant-time MAC comparison**                               | Yes                          | **No.** The shipped comparison is `!=`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| The **route id binding the ordered hop list**                      | Yes                          | **No.** The shipped `OnionRoute::derive_route_id` does not bind the hop list                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The **destination layer**                                          | Yes                          | **No.** No destination layer exists in the shipped code                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| The **one nonce per purpose**                                      | Yes                          | **No.** The shipped path derives one nonce per hop and uses it for both plaintexts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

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
| ONION-R3-CONS-8 — §3.2 has no replay step                                                                 | MEDIUM   | **Closed.** The replay check is step 6 and the replay-key insert is step 15 of the §3.2 procedure; §10.2 now refers to those steps                                                                                                                                                                                                                                |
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
| ONION-R4-5 — §4.1 says the salt is the label, but two labels exceed 32 bytes and the primitive truncates it                           | LOW      | **Closed.** §4.1 states the truncation rule, names the two affected labels and marks their salt column "label truncated to 32 B"                                           |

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

| Finding                                                                                                                               | Closed by                                                                                                                                                                                                                                                                                                                                          |
| ------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ONION-R5-CRYPTO-3` — two sources on the same route annihilate each other's traffic                                                   | The route id now binds the source's `route_nonce` (§2.1), so two sources have different route ids, different `message_id` namespaces and different relay marks (and the relay's mark key is therefore per source)                                                                                                                                  |
| `ONION-R5-CRYPTO-4` — the relay's replay state can be flushed by an **authenticated** flood                                           | §10.2 now states the attack, its cost (one envelope per distinct route id, one per distinct message), and the honest consequence: the destination's duplicate rejection is **probabilistic, not absolute**, under memory pressure                                                                                                                  |
| `ONION-R5-CRYPTO-5` — the CSPRNG "permitted alternative" was unimplementable and forbidden by the RFC's own verifier rule             | The alternative is **removed** (§10.1): there is one construction, it supplies the freshness witness directly, and the recomputation rule is a **normative MUST in §10.1** rather than a sentence in the vectors                                                                                                                                   |
| `ONION-R5-CRYPTO-6` / `ONION-R5-WIRE-7` — the knowledge tables said the route length was secret while the wire format publishes it    | §2.3 now states the route length as **public for every relay class** — the entry relay's "does not know" list no longer contains it, and the `hop_count` field is named in all three relay rows                                                                                                                                                    |
| `ONION-R5-WIRE-2` — the exit prose pointed at the wrong step                                                                          | "Steps 1–11" became "steps 1–15", and "what it recovers in step 10" became "in step 14"                                                                                                                                                                                                                                                            |
| `ONION-R5-WIRE-3` — the exit's outgoing wire form was undefined                                                                       | Step 16 now states it: `outer_header ‖ destination layer`                                                                                                                                                                                                                                                                                          |
| `ONION-R5-WIRE-4` — §10.2 required a second replay mechanism over `(envelope_id, payload_hash)`, fields the onion does not contain    | The paragraph is removed and replaced with the statement that there is **no** inner envelope and no inner-layer replay check, and that the onion's replay defence is exactly the two mechanisms §10.2 defines                                                                                                                                      |
| `ONION-R5-WIRE-5` — §10 defined the `message_id` as the DOT envelope identifier, contradicting §10.1                                  | §10 now defines the `message_id` as the one construction of §10.1 and says explicitly that it is **not** the RFC-0850 envelope identifier                                                                                                                                                                                                          |
| `ONION-R5-WIRE-6` — the vectors' "a verifier MUST recompute the message id" rule sat in the vectors and forbade the alternative       | The rule moved into §10.1 as a normative MUST in v1.4.1, and the alternative it forbade is gone (§10.1). **The rule itself is withdrawn in v1.4.3**, because the `message_id` became a **keyed** digest and no peer can recompute it; the binding it enforced is now a source-side invariant, and the anti-replay namespace is unforgeable instead |
| `ONION-R5-WIRE-8` — the wire version was not bumped although the wire changed                                                         | `protocol_version` moves to `0x0104`, and §Compatibility gains a **v1.4.0 Wire Incompatibility and Migration** entry that lists the three wire changes (the header's offset 132, the route id preimage, the layering and the MAC preimage)                                                                                                         |
| `ONION-R5-CRYPTO-7` — the header's unprotected `hop_count` and `layered_route_root` let an attacker void the relay's commitment check | Both fields are now in the hop MAC's preimage (§3.1 step 2k), which makes the **route-commitment check** meaningful again. It does not make header tampering harmless in general: the `dest_ephemeral_public` is still uncovered, and the exit hop can re-MAC — see §3.3 and §Security Considerations                                              |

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
**cryptographic soundness** lens (23 findings — 0C/5H/9M/9L). **45 findings between them:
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

### Round 8 — two independent lenses over v1.4.2

Round 8 ran **two independent lenses** over v1.4.2: a **wire-format and layering** lens
(10 findings — 1C/3H/3M/3L) and a **cryptographic soundness** lens (9 findings —
2C/4H/2M/1L). **19 findings between them: 2 CRITICAL, 7 HIGH, 5 MEDIUM, 5 LOW.** v1.4.3
closes all of them.

**The CRITICAL the amendment introduced, and the round caught.** v1.4.2 pinned the
`transport_vector_root` encoding in §2.7.2 — correctly, because leaving it undefined meant
two conforming implementations derived different keys. But the **test vectors still took the
roots as given inputs** (`A1`/`A2`/`A3 x 32`), so the pinned encoding and the vectors
contradicted each other: a source using the vectors' own transport vectors computes
`140287a8…`/`0d80efa7…`/`0f325564…`, not `A1`/`A2`/`A3`, so the hop leaves, the route root,
the route id and **every derived key** diverged and **no published value reproduced**. The
wire lens computed the correct route id — `97cc2f5f…` against the published `73482da9…` —
and named the cause. v1.4.3 derives the three roots from the vectors' transport vectors and
republishes everything that depends on them.

This is the second time in two rounds that a **defect introduced by an amendment** was
caught by the next round, and the second time the catch was a reviewer's own re-derivation
rather than a reading. The lesson is now three rounds old and it is the loop's central
point: _a document that states a property in prose and publishes values that do not satisfy
it is not self-verifying_ — and neither is a document that pins a definition and publishes
values computed under the other one.

**The CRITICAL the review found: the anti-replay namespace was forgeable.** The
`message_id` was an **unkeyed** digest of two public values, the route id and the counter.
So anyone who had seen one envelope knew the route id, could compute the message id of any
counter they liked, could derive that hop's session key from the relay's **public** key —
the session key's derivation binds the message id, the route id and the hop index, and all
three are public — and could therefore build an envelope whose hop **MAC verifies** while
its payload blob is garbage. Under the v1.3.x ordering, which advanced the relay's
high-water mark as soon as the MAC verified, that envelope advanced the victim's mark to an
enormous witness and **every later envelope on that route was dropped as a replay**: one
forged envelope, a permanent denial of service against one source's traffic. The same
forgery minted destination layers with attacker-chosen `(route_id, message_id)` pairs and
pre-empted the destination's duplicate set.

v1.4.3 fixes both halves:

- The `message_id` becomes a **keyed** digest under `source_onion_secret`, so no outsider can
  mint a name in the source's namespace, derive a hop session key for it, or forge an
  envelope that verifies.
- The replay-key insert and the mark advance move to **after the layer check**, so a forged
  blob never writes the relay's state. The replay defence is unaffected: the mark is
  consulted at step 6a, before any decryption, so a genuine replay is still rejected without
  decrypting anything.

**The price, stated rather than hidden.** A keyed digest cannot be recomputed by a peer, so
the v1.4.1 rule that a verifier must recompute the message id from the header is
**withdrawn**, and with it §3.2's message-id check. The correspondence between the message
id and the freshness witness is now a **source-side** invariant. The peers' defence rests on
the other half — the message id is unforgeable, so the replay key and the destination's
duplicate set cannot be pre-empted.

**The other round-8 findings.**

- **`hop_count >= 2` does not by itself restore §2.3's invariant** as the document words it,
  so the invariant is now stated precisely: no relay is handed both the source's transport
  peer address and the destination's gateway id, and a gateway-directory lookup reveals a
  gateway's **own** addresses, not its peers'.
- **The minimum hop count was contradicted in four places** — §2.6, §2.7.7, §8 and the error
  table — all of which still said 1 to 8.
- **The live code defects are thirteen, not eight.** `derive_route_id` omits the layered
  route root, the `route_nonce` and the domain label; `compute_layered_route_root` is a flat
  hash rather than the Merkle tree; there is no all-zero shared-secret check; there is **no
  replay state in the onion path at all**; and `OnionHop` has no `inclusion_path` at all.
- **The exit relay's payload substitution was missing from §Summary and §Adversary Analysis**
  — the round-7 CRITICAL, absent from two of the places a reader looks first.
- The `transport_vector_root` table row, the hop record's doc comment, assumption A2, the
  destination rows' parentheticals, the unkeyed-MAC citation and the threat coverage's stale
  version labels are corrected.

### Round 9 — the review of v1.4.3, and the third amendment-caught defect in a row

Round 9 ran as **two planned lenses** over v1.4.3 plus an **independent vector re-derivation**
and a **direct reading pass** over the sections the previous rounds had covered least. Both
planned lenses died on the account's token-plan ceiling before writing anything, so the round
was completed by the re-derivation worker (which ran to completion) and by a direct pass over
§2.1, §2.4, §2.7.1–§2.7.5, §3.1, §3.2, §4, §6.1, §8, §10, §10.1, §10.2, §Error Handling and
§Test Vectors. **10 findings: 2 CRITICAL, 1 HIGH, 5 MEDIUM, 2 LOW.** v1.4.4 closes all of them.

**Both CRITICALs are the same failure the loop has now seen three times: the document states a
value in prose that its own published bytes contradict.**

- **The test vector's `protocol_version` was a v1.4.0 byte.** §2.7.1 and §2.7.6 have said
  `0x0105` since v1.4.2, and the §Compatibility entry "v1.4.2 and v1.4.3 Wire Incompatibility and
  Migration" says the version moved to `0x0105`. But **Vector 7's published outer header
  still carried `0104`**, and its own decode listing labelled the field
  `protocol_version = 0x0104 (v1.4.0)`. Every other published value in the document was
  regenerated when the version moved — the route id, the message id, every key, every MAC, every
  blob — because they all derive from the header's fields — but **the header itself was not**,
  because the version is the one field that does not feed any derivation. It is therefore the
  one field a mechanical regeneration leaves stale, and it is the one field a conforming peer
  reads first. A peer that reproduced Vector 7 and emitted it would have produced an envelope
  that every `0x0105` implementation rejects at the version gate. The independent re-derivation
  worker hit this on its own: it took the version from the published bytes (`0x0104`) rather
  than from §2.7.1 (`0x0105`), because the two disagreed and it had to pick one.

- **The `message_id` formula was restated as an unkeyed digest in three places.** §10.1's
  normative construction is a **keyed** digest under `source_onion_secret` — that is the fix
  round 8 installed, and the fix that closed the forgeable anti-replay namespace. But §3.1's
  step 1c, §10's "Identifiers" bullet and Vector 11's own caption all still printed the
  **unkeyed** `BLAKE3-256("ocrypt:onion:v2:message_id" || route_id || counter)`. The published
  message ids follow the **keyed** form — the unkeyed form yields
  `fce95df84f55cdfbce7e0985a6838402286a92b571cf9895e83380649fe162a4` for counter 0, which
  matches no published value — so the document and its own vectors disagreed about the one
  construction whose whole purpose is that it **cannot** be computed by an outsider. An
  implementer who followed §3.1's step 1c would have built exactly the forgeable namespace
  that v1.4.3 was written to close.

**The HIGH: the error table still mandated a rule that had been withdrawn.** v1.4.3 withdrew
the peer-side recomputation rule ("a verifier MUST recompute the message id from the header's
`route_id` and `freshness_witness`") because the message id became a keyed digest and no peer
can recompute it. The §Error Handling table nevertheless still carried the row "The header's
`message_id` is not the digest of its `route_id` and `freshness_witness` → the relay DROPS it",
citing "§3.2 step 6a" — a step that contains a freshness-witness check and no message-id check
at all. v1.4.4 removes the row and states the consequence rather than leaving a reader to
infer it: **no relay and no destination can verify the header's `message_id`.**

**The MEDIUMs and LOWs.**

- §6.1's cover-traffic text still said "any peer that recomputes the message id (§3.2 step 6a)
  MUST accept it" — the same withdrawn rule, in a place where it also implied a peer-side
  acceptance test that does not exist.
- **Thirteen §3.2 step cross-references** across the document still carried v1.4.3's
  pre-renumbering numbers: the route-commitment check is step **13**, not 14; the next-gateway
  read is step **12**, not 13; the layer check is step **14**, not 15; the replay-state write is
  step **15**, not 11; and the freshness and replay-cache checks are steps **6a** and **6b**, not
  6b and 6c.
- The move to `0x0105` was attributed to v1.4.2 in §2.7.1 and to v1.4.3 in the version
  history's 1.4.3 row; the two cannot both be right, and the compatibility entry settles it —
  `0x0105` spans v1.4.2 and v1.4.3.
- **§10.1 dated its own two headline changes to the wrong revision.** The keyed digest was
  labelled "changed in v1.4.2" and the withdrawal of the peer-side recomputation rule
  "withdrawn in v1.4.2", while §Compatibility's third wire change and the version history's
  1.4.3 row both date the keyed digest to **v1.4.3**. A reader tracing the amendment's
  history — which is exactly what an implementer does when a derivation does not match — was
  being pointed at a revision that did not contain the change.
- **Two paragraphs in §10.1 had lost their opening.** The paragraphs that require the source to
  put the counter on the wire and to maintain the per-route counter both began mid-sentence
  ("and it MUST place the counter itself …", "and the source MUST maintain …"), the lead-in
  having been consumed by an earlier amendment. The requirement was still unambiguous to
  anyone reading the whole paragraph; it was unreadable to anyone reading the first line.
- §Adversary Analysis still answered "for the specification as corrected by revision 1.4.0",
  the threat-coverage column still said "as of v1.4.2", and the threat-coverage preamble still
  said "this RFC (v1.3.0)".
- §2.4's `ForwardSecrecyViolation` variant re-asserted, by name, the forward-secrecy property
  §3.3 withdrew. The name is retained for code compatibility; the RFC now says what the variant
  actually guards — key **scoping**, not key **erasure**.

**Two more, found while closing the round: the audit table's own rows were malformed.** A
mechanical sweep — every markdown table in the document, checked so that each row carries the
same cell count as its header — found two rows of the **§Implicit Assumptions Audit** that
have been malformed since the table was written. **A10 had no "Tracked to closure" cell at
all**, so the assumption that the cleartext header leaks volume and route length was the one
row of the table whose closure nothing tracked. **A11 had a spurious empty cell**, which
pushed its blast radius and its closure one column out and left the rendered row misaligned
with every other row. Both are corrected, and the cell count of every table in the document
now matches its header.

**What the round adds to the loop's central point.** This is the **third** round in a row in
which the defect was introduced by the previous round's own amendment, and the **third** time
the catch came from a re-derivation rather than a reading:

- Round 7 → round 8: v1.4.2 pinned the `transport_vector_root` encoding, and the vectors still
  took the roots as given inputs, so nothing reproduced.
- Round 8 → round 9: v1.4.3 moved the wire version to `0x0105`, and Vector 7 still carried the
  `0x0104` byte.
- Round 8 → round 9: v1.4.3 made the `message_id` keyed, and three restatements of the
  construction still printed the unkeyed form.

The generalisation the three rounds support is narrow and testable: **an amendment that changes
a construction must change every place the construction is _printed_, not only the place it is
_defined_.** Two of the three defects sat in text that no test exercises and that no reviewer
reads on a normal pass — a caption and a table cell — and the third sat in the one field that
a mechanical regeneration cannot reach, because it feeds no derivation. The remedy adopted in
v1.4.4 is the one the loop has used since round 5: **every closure is accompanied by a value
that reproduces from the text**, and the vector set is regenerated by an implementation written
against the text alone. The round-9 re-derivation worker did exactly that, and caught both
CRITICALs without being told to look for them.

### Round 10 — the vector suite as a conformance suite, and the internal consistency sweep

Round 10 ran as **two lenses**: one that treated the twelve published vectors as an
**executable conformance suite** (are the inputs complete, do the vectors agree with each
other, what does the suite _not_ cover), and one that swept **every number, size, offset,
bound and internal cross-reference** in the document, plus every claim it makes about the
repository and about other RFCs. A direct pass over the BLUEPRINT-mandated sections ran
alongside them. **40 findings: 1 CRITICAL, 1 HIGH, 26 MEDIUM, 12 LOW.** v1.4.5 closes all of
them.

**The headline result is negative, and it is the most useful thing the round produced.**
Both lenses re-derived the published bytes **from the text alone** — independently of the
implementation that generated them — and **every published value reproduced**, in all twelve
vectors, including both negative halves. The suite is not wrong. It is **incomplete**, and
in one place its own prose contradicts its own bytes.

**The CRITICAL: §Adversary Analysis was structurally broken.** The section's
five-question table had an **unterminated row** — the "What's our defense?" cell ran off the
end of its line mid-sentence, with an unclosed bold — and the material that followed spilled
out of the table as loose prose. Inside that spill, the enumeration of the **thirteen live
code defects** — the most consequential content the section carries — had items 6 through 13
run together in a single paragraph, mid-sentence, and the section repeated one statement
verbatim. The table did not render. A reader met a broken table where the document makes its
central argument about the adversary, and the code-defect list — the thing a mission is
built from — was unreadable as a list. v1.4.5 terminates the table properly, moves the code
enumeration out of it into its own subsection, and gives the thirteen defects thirteen
lines.

**The HIGH: §10.2's high-water-state bound contradicted its own per-entry size.** The
document said "at most 65536 routes, i.e. at most 2 MiB of high-water state", while stating
in the same sentence that the mark is **per (route, hop)** at 8 + 32 + 2 = **42 bytes** per
entry. 65536 routes is 2752512 bytes — **2.625 MiB** (2.75 MB) — for a single-hop-per-route
relay and up to **21 MiB** for one
that remembers every hop. The "2 MiB" figure was the **replay cache**'s, quoted from two
paragraphs later — a different structure with a different per-entry size. The bound is
normative ("MUST bound"), and an implementer sizing relay state from it would have
under-allocated by 1.3× or by 10×.

**Three cross-RFC mis-citations, all verified against the other RFCs.** RFC-0850's
per-carrier `max_payload_bytes` table is **§8.5**, not §3.3 (§3.3 is the Deterministic
Envelope) — and the table's own values were wrong, with **BLE at 244 bytes**, not 512. RFC-0850
lists **Webhook, NativeP2P, QUIC and TCP as "Unlimited"** — Webhook and QUIC in §8.5, NativeP2P and TCP in the platform table — so "the largest carrier ceiling RFC-0850 defines"
was false and the `min` in `MAX_PLAINTEXT` was undefined for a route over those carriers.
RFC-0860's **§6** is the Trust Registry, not the forwarding proof (§3.1) or the recursive
aggregation (§5). And RFC-0856's §5.2 `TransportVector` has **no `domain_id`, no
`priority`, no `bandwidth_class`**, and a `u32` `censorship_score` where §5.2 of this RFC has
a `u8` — a divergence §2.7.2 names only at the level of the _root_, not of the _type_.

**The carrier-exclusion rule was computed for the wrong hop count.** §2.7.7 excluded a
carrier whose ceiling was below the **two-hop** overhead (1342 bytes) regardless of the
route's length. An eight-hop route needs 3562 bytes, so Discord's 2000-byte ceiling passed
the rule and then produced a **negative** `MAX_PLAINTEXT** — with no rule for what a source
does with a negative budget. v1.4.5 states the threshold as a function of the route's own
`H`, states that a **negative** `MAX_PLAINTEXT` means the route is inadmissible and the hop
is excluded first, and publishes the whole table as **Vector 13**.

**The suite's coverage gaps, all now either closed or stated.** **Hop 1's key material was
never published** — the suite published hop 0's and hop 2's and skipped the middle one, even
though `blob_1` and `hop_record_1` are functions of it — so a defect that manifested only at
odd hop indices would have passed the whole suite. **The `mission_id` was 32 zero bytes**,
the one unexercised field of the route id preimage: an implementation that omitted it from
the preimage entirely would have computed the published route id and passed every value. v1.4.5
publishes hop 1's material (Vector 2c) and the route id of the same route with
`mission_id = AA x 32`, which MUST differ. **Vector 4's rejection assertions never asserted
what the vector is titled for** — they tested the corrected construction against its own
swapped nonce and AAD, and never the legacy rejection, even though the legacy nonce and
ciphertexts were published precisely to make it executable. The two legacy assertions are
added. **Vector 6 published one replay key and never showed the per-hop scoping**, so a
relay that dropped the hop index from the preimage would have passed; the `hop_index = 1`
value is now published and is different.

**One vector's prose contradicted its own bytes.** Vector 4 described the hop MAC's preimage
as covering "the header's `route_id`, `message_id` and `freshness_witness`, the hop record's
cleartext fields, this hop's payload blob and the whole 128-byte `encrypted_next_hop`" —
omitting three fields that §3.1 step 2k has included since v1.4.0: the header's
`layered_route_root` and `hop_count`, and the payload blob's 4-byte length delimiter. The
published MAC reproduces **only** under the full preimage. The enumeration is now the full
one, field for field and in the same order.

**One field did not exist.** §6.1's `CoverEnvelope` carried the comment "cover flag is
encrypted in the innermost layer, visible only to the destination", and "cover flag" occurred
**exactly once in the whole document**: it was not a field of the descriptor, the header or
the hop record. Two conforming implementations could have encoded it differently and no
published value could have caught it. The comment is **withdrawn**, the field is **not** part
of the format, and the question it raised — how the destination tells a cover envelope from a
real one — is carried to §Future Work as **F12** rather than answered on the spot, because
either answer changes the protocol's observable behaviour and needs its own review.

**The document's own housekeeping, which the numeric lens found.** §2.6's Merkle level 0
selected `hop_leaf[0..hop_count-1]` — in Rust's notation that is **exclusive**, one leaf
fewer than the specification's own prose and than the inclusive enumeration three lines
below. §3.2's minimum relay-hop plaintext was 370 bytes, a size no conforming envelope can
have (the true minimum is 518). §2.7.1 called the protocol version the header's "fifth
field" when it is the **fourth**. §2.6 called the route id "recomputable" while §2.1 says
nobody but the source can recompute it. §10.1 still said the message id "is checkable by any
verifier that holds the header" — the withdrawn v1.4.1 rule, in the section that withdraws
it. §4.1's family table, presented as the exhaustive registry of the KDF's labels, was
**missing the `message_id` label** — the one derivation that is a keyed digest rather than an
extract-and-expand, and therefore the one an implementer was most likely to mistake for a
family derivation.

**And the sections the numeric lenses do not read.** The §Lifecycle Requirements table still
said the relay's high-water mark advances "after the hop MAC verifies", which v1.4.3 had
already changed to "**after the layer opens**" — a stale rule that would have let a forged
blob poison the mark. The §Roles and Authorities table described the entry relay as learning
"the source's envelope identity", which claims an attribution the relay cannot verify.
§Determinism Requirements described the `message_id` as reproducible "given the source's
counter", omitting the secret that the keyed construction requires. §2.3 said "two things in
the onion are public by construction" and then listed three. And §Implementation Phases had
**no task at all** for the source's durable counter, the relay's high-water mark and replay
cache, the keyed `message_id`, the `route_nonce`, or the two-hop minimum — five normative
requirements with nowhere to live in the plan the mission is built from.

**Two more, found while closing the round: the audit table's own rows were malformed.** A
mechanical sweep — every markdown table in the document, checked so that each row carries the
same cell count as its header — found two rows of the **§Implicit Assumptions Audit** that
have been malformed since the table was written. **A10 had no "Tracked to closure" cell at
all**, so the assumption that the cleartext header leaks volume and route length was the one
row of the table whose closure nothing tracked. **A11 had a spurious empty cell**, which
pushed its blast radius and its closure one column out and left the rendered row misaligned
with every other row. Both are corrected, and the cell count of every table in the document
now matches its header.

**What the round adds to the loop's central point.** Rounds 7, 8 and 9 each found the
previous round's own amendment printed in one place and not in another. Round 10 found
**the same class of defect in the parts of the document the earlier lenses had never read**:
the knowledge tables, the lifecycle table, the determinism table, the roles table, the
implementation plan, the future-work list. The four lenses of rounds 5 to 9 read the
**protocol** — the wire format, the layering, the cryptography, the vectors. This round read
the **document**. The generalised lesson is the same one, one level up: **an amendment must
change every place the thing is printed, and a review must cover every place the document
is printed.** A spec that is correct in its protocol sections and wrong in its summary
tables is not a spec an implementer can work from.

### Round 11 — the implementer's simulation

Round 11 ran as **one lens with a single question**: _you are a competent engineer who has
never seen this RFC and must write a conforming implementation from the text alone. You may
not ask the author anything. Where does the text leave you to guess?_ A direct pass over the
sections the earlier rounds had covered least ran alongside it. **35 findings: 0 CRITICAL,
6 HIGH, 19 MEDIUM, 10 LOW.** v1.4.6 closes all of them.

This is the first round in the loop that read the RFC as a **specification to be implemented**
rather than as a **protocol to be analysed**. The earlier rounds asked "is this correct?"; this
one asked "could two people read this and build different things?". The two questions found
different defects, and this one found a class none of the others had.

**The HIGHs are all places where the text's two halves disagreed, or where a rule had no
mechanism behind it.**

- **§7's domain requirement had no mechanism at all.** §7.2 said "Routes within one mission
  domain MUST NOT be routable from another domain" — one sentence, and **nothing behind it**.
  The `OnionDomain` struct's four fields (`domain_key`, `min_trust_score`,
  `min_transport_diversity`, `cover_policy`) were consumed by **no derivation in the RFC**, and
  the envelope carries no domain identifier, so a relay could not have enforced the rule even
  if it wanted to. Worse, the sentence was **too strong**: the protocol does not stop a relay
  carrying another domain's traffic, and does not need to — it stops anyone **opening** it,
  because the route id binds the `mission_id` and every key derives from the route id. v1.4.6
  states the three properties the protocol actually provides (key scoping by the `mission_id`,
  selection entropy from the `domain_key`, and the source's own enforcement of the
  thresholds), narrows the claim to them, and carries the stronger requirement to §Future Work
  as **F13** — with the observation that a domain identifier on the wire is itself an
  unlinkability cost, so it deserves its own review.
- **§10.2 stated the replay-state write point two ways.** Its pseudocode said the relay inserts
  the replay key "if the hop MAC verifies", and its bullet said the insert "MUST happen only
  after the hop MAC has verified". **§3.2 step 15 says the opposite** — "now that the hop MAC
  has verified **and the layer has opened**" — and §Lifecycle Requirements agreed with §3.2.
  v1.4.3 had changed the ordering because a relay that inserts on MAC validity alone lets a
  forged-but-authenticating blob occupy a cache slot and advance the freshness mark, which is
  a permanent denial of service; **the pseudocode and the bullet were never changed with it.**
  One reading advances the mark on MAC validity, the other does not, and the two differ on
  every subsequent envelope on that route. This is the **fourth** time a round has found an
  amendment that changed one place and not another, and the first time the stale copy was the
  one with the **security consequence**.
- **The persisted counter's meaning was never stated.** §10.1's rule was "the source MUST
  record the counter value in durable storage before it emits the message that uses it". Two
  readings: the record holds the **last used** value, or the **next to use** value. They differ
  in what survives a crash — under the second, a crash between the durable write and the
  emission leaves the value unrecorded, and the source reuses it, repeating the `message_id`,
  the ephemeral private key, the session key and the `(key, nonce)` pair. v1.4.6 states the
  convention: **the record is the value in use, and a value that is in the record is spent.**
- **`MAX_PLAINTEXT` ran its `min` over the wrong set of carriers.** §2.7.3 says a hop's
  transport vector names **that hop's forwarding transport**, so the envelope travelling
  _into_ hop `i` travelled over hop `i-1`'s transport — and the full onion travels on the
  **source → entry** link, which **no hop's vector names**. Taking the minimum over every hop
  is therefore conservative rather than exact, and the one carrier that actually binds is not
  in the formula at all. v1.4.6 states the two facts and adds the rule the source was missing:
  **check the envelope against the ceiling of the transport it is about to use to reach the
  entry relay.**
- **The fallback-transport procedure had nowhere to live.** §5.3 printed a fallback algorithm
  and the RFC has **no field for a fallback list**: the hop record carries a root, and the
  96-byte instruction block is fully allocated with a reserved region that MUST be zero. The
  procedure is the **relay's transport policy** (RFC-0851 or local configuration), not
  something read from the envelope; and "route reconstruction via DRS" is something **a relay
  cannot do at all**, since it holds no hop list and no route id preimage. v1.4.6 says so, and
  reassigns `TransportFallbackExhausted` to the transport layer.
- **The counter's reservation was not required to be atomic.** §10.1's rules were stated per
  message and said nothing about concurrency, so a source that reads the counter, derives the
  `message_id`, and writes the incremented value afterwards satisfied all of them — and two
  concurrent emissions both took value `N`. That is the same catastrophic failure as a counter
  reset, reached by a different route. v1.4.6 adds rule 5: the reservation and the durable
  write MUST be **one atomic operation**.

A second lens was planned for this round — an audit of whether rounds 9 and 10 actually
closed what they claimed — and **it did not complete**: it ran out of the account's token
budget before writing a single finding. **The closure audit was therefore performed
directly**, and its results are recorded here rather than lost:

- **Every markdown table in the document now has a uniform cell count** — a mechanical sweep
  of every table, checked so that each row carries the same number of cells as its header.
  Two rows of the §Implicit Assumptions Audit were malformed and were corrected in round 10.
- **Every published byte reproduces.** All 67 checked values, plus the values v1.4.5 added,
  verify under two independent implementations written against the text alone.
- **The bookkeeping adds up.** The three most recent rounds' severities sum to their stated
  totals, the review-rounds table agrees with the per-round subsections, and the version
  history carries a row for every revision.
- **The four HIGHs of round 9 and the one HIGH of round 10 were re-checked in the text** and
  each is closed where it claimed to be closed: the vector's protocol version is `0x0105`, the
  `message_id` construction is keyed in all three places it is printed, the withdrawn
  recomputation rule appears nowhere as a requirement, the table cells are uniform, and the
  section that was structurally broken now renders.

**The MEDIUMs are the same species at smaller scale, and they are everywhere.** The
destination's duplicate set had **no stated insertion point** — and because the set is
writable by anyone holding the destination's public key, the difference between inserting after
the pre-open check and inserting after the payload is the difference between a flushable set
and a safe one. The relay had **no minimum-length guard** beyond the 100-byte version read,
and no table of floors. The onion carries no length of its own, and its dependence on the
carrier's framing was never stated. §2.6 opened with "The commitment MUST be verified by the
following parties" and the table then described something else for two of the three rows — the
destination cannot verify a commitment it never receives, and the source's "recomputes
`commitment`" is a check against nothing. The **cover-traffic constants** had no values, no
units and no period, and the `CoverPolicy` variants mapped to none of them. The **epoch** had
no defined duration, no source of truth and no stated point for the expiry check. The
**diversity scores** had no range, no normalisation and no provenance — and are now stated as
source-local inputs that cannot affect interoperability. `domain_id`'s preimage was undefined.
`hop_count` was never required to equal the number of hops actually built. And the relay was
never told whether "measured size" includes the DOT envelope's 282 bytes.

**The LOWs are the residue.** `OnionRoute.flags` is a bitmask with no bits; `ReplayDetected`'s
`sequence` is not a field of anything; the §2.2 struct's field order is not the wire order and
it was not marked non-serialisable; a zero-length payload was neither allowed nor forbidden;
`construction_timestamp`'s clock was named but not defined; an all-zero route id had no rule.

**What the round adds to the loop's central point.** Rounds 7, 8 and 9 each found the previous
round's amendment printed in one place and not in another. Round 10 found the same class in
the parts of the document the lenses had never read. **Round 11 found it in the parts of the
document the lenses had never read as a specification** — the error table, the lifecycle table,
the roles table, the implementation plan, the future-work list, §7, §9, §5.3, §6.2, §2.6.
Nine rounds in, the pattern is stable and the remedy is unchanged: **an amendment must change
every place the thing is printed, and a review must read the document the way its reader
will.** The eleven rounds have read the protocol, the vectors, the numbers, the tables and
now the implementation — and each new way of reading has found the same defect class in a new
place.

### Round 12 — the operator's view, and the cross-RFC interface

Round 12 ran as **one lens** — _you have been asked to RUN this network: what does this RFC
leave an operator to figure out?_ — and as a **direct cross-RFC interface pass** over the
interfaces RFC-0858 consumes: RFC-0851's gateway directory, RFC-0856's route selection,
RFC-0850's carrier envelope, RFC-0860's relay scores and RFC-0853's KDF family. **34
findings: 1 CRITICAL, 12 HIGH, 19 MEDIUM, 2 LOW.** v1.4.7 closes them.

**The CRITICAL was one I introduced.** Round 11 added a mapping table from `CoverPolicy`
variants to the cover-rate formula, and the table named a variant `Adaptive` while §2.5's
enum says **`Burst`** — so the table covered a variant that does not exist and did not cover
the one that does, and the cell for the missing variant said "the policy's own floor" for a
variant that has no floor field. **This is the first defect in the loop that a previous
round's _closure_ introduced rather than a previous round's _amendment_,** and it is worth
recording as such: round 11's closure was written to fill a gap, and filling a gap with
**invented structure** is a new failure mode. The rule the loop has used since round 5 —
_every closure is accompanied by a value that reproduces from the text_ — does not catch an
invented **name**. The rule that does is simpler: **a closure may not introduce a name, a
variant, a field or a constant that the text did not already contain.** v1.4.7 corrects the
variant and adds the defaults the operator lens found missing.

**The interface pass found the round's structural finding, and it is a good one.** RFC-0858's
`TransportVector` — the struct the **`transport_vector_root`** is computed over, byte for byte,
by §2.7.2 — **matches neither of the two structures in the tree that carry that name or that
role.** RFC-0851 §4's `OverlayEndpoint` is
`{ transport_type, endpoint_hash, priority, bandwidth_class: u16, flags }`; RFC-0856 §5.2's
`TransportVector` is `{ transport_type, transport_class, reliability_score,
censorship_score: u32, cost_class }`; RFC-0858's is
`{ transport_type, domain_id, priority, bandwidth_class: u8, censorship_score: u8 }`. Two of
its five fields — `domain_id` and `censorship_score` — have **no published source anywhere**,
a third has a **width conflict** with RFC-0851, and the root it produces feeds the hop leaf,
the route root, the route id and **every derived key**. §5.2.1 now states the provenance that
exists, fixes the width rule, and declares the two unsourced fields **source-local** — with
the reason that makes it safe: the root is on the wire, the route id is per source (§2.1), and
nothing off the wire depends on a value no peer can check. The operator lens independently
reached the same hazard from the other end and called it "interoperability-critical"; the
answer is that it is not, and §5.2.1 says why.

**The operator's HIGHs are the parts of running the protocol that the protocol never
mentions.** There was **no key-management procedure at all** — no provenance for the source's
secret, no rotation steps, no rule for a relay's or a destination's static key, no compromise
runbook, and no destruction rule — for a document whose own threat model calls relay-key
compromise "**High, and not mitigated**". There was **no way to build a cover route**: §6.3
said the cover route needs different DRS inputs, §7.2 made the `domain_key` the source's sole
selection entropy, and §8 forbids randomness in selection, so a source could not build one at
all. There was **no instrumentation**: six distinct drop outcomes were named across four
sections and **none** had a counter name, a label set, a severity or an alert condition — and
two of them did not exist in §2.4's enum at all. There was **no drain, upgrade or rollback
procedure**, and the wire version cannot supply one, because `0x0105` covers five revisions
that differ in _rules_ and not in bytes. There was **no recovery procedure** for losing the
relay's high-water store, the source's counter store, or for the directory changing under a
live route. And there was **no bound** on the `route_nonce` used-set, on the counter store,
on the destination's duplicate set, or on the in-flight envelope count.

v1.4.7 adds a **§Operational Requirements** section that collects all of it: the operational
values with their defaults and ranges, the cover route's construction, the key lifecycle for
all three kinds of key material, the bounds and their loss procedures, the drop reasons with
their **normative names and metric identifiers**, the upgrade and rollback procedure, and the
capacity numbers an operator can plan against.

**What the round adds to the loop's central point.** Rounds 7 to 11 each found the previous
round's work printed in one place and not in another — and round 12 found **two** new
sub-classes of that. The first is the one above: a closure that **invents** structure. The
second is the interface class: RFC-0858's own types diverge from the tree's, and every
divergence is invisible inside RFC-0858 because the RFC is self-consistent — the vectors, the
KDF family and the hop leaf all agree with §5.2, and none of them says that §5.2's struct
matches nothing else. **A specification that is internally consistent and externally orphaned
passes every internal check.** Eleven rounds in, the remedy is still the same, one level up
again: **read the document the way its reader will, and read it against the document it sits
in.**

### Round 13 — the relay and the destination, and the audit of round 12's own closures

Round 13 ran as **one lens** — _implement the RELAY and the DESTINATION_ — because the source
had been implemented by the round-11 lens and the two other roles had never been walked
step by step as code. Alongside it, the **closures of round 12 were audited directly**, because
round 12 had introduced more new material than any round before it. **23 findings: 2 CRITICAL,
4 HIGH, 15 MEDIUM, 2 LOW.** v1.4.8 closes all of them.

**Both CRITICALs are the same species: a rule the document states in one place and does not
perform in the other.**

- **The transport-vector check was in the format section and not in the procedure.** §2.7.3
  requires the relay to verify that the transport vector in the instruction block hashes to
  the `transport_vector_root` in its own hop record — the check that discharges assumption A2
  and that stops a relay forwarding over a transport the route commitment never bound. **§3.2's
  sixteen steps did not perform it.** An implementation that coded the procedure as written
  never made the check, and the two sections of the same document said opposite things about
  whether it happened. v1.4.8 puts the check in **step 12**, with the hashing pinned, and says
  that the two are the same rule.
- **The relay's length floors contradicted the exit's own minimum.** The floor table added in
  v1.4.6 said the payload blob's plaintext must be at least **518 bytes** — a hop record plus
  the smallest blob a conforming envelope can hold. But the **exit's** blob is the destination
  layer, whose minimum is **148** bytes (the 132-byte descriptor plus the 16-byte tag). A
  conforming two-hop envelope's exit blob is 148 bytes and the floor said 518, so **every
  conforming exit hop dropped every conforming envelope**. The floor table now has two rows:
  518 bytes at a relay hop and 148 at the exit.

**The HIGHs are the relay's and the destination's missing decisions.** The relay had **no
`hop_index` range check** — the error variant existed and no step raised it, and step 14's exit
test had no defined outcome for an out-of-range index, because neither of its branches could
be true. The relay's **two AEAD opens had no AAD stated**: the procedure said "decrypt with
nonce_instructions" and did not say with what additional authenticated data, so an
implementation could have opened with an empty AAD — which is exactly what the shipped code
does. The destination's **duplicate set had no eviction rule and no entry format**, and it
**never enforced the 65536-byte payload maximum** — and the destination is the _only_ party
that knows the payload's length, so nobody was enforcing it.

**The MEDIUMs, in the relay's own words: what does the relay forward?** The relay forwards
**bytes, not re-serialized fields** — the outer header as received and the next hop's record
as the plaintext it decrypted — and it MUST NOT check `next_gateway` against the next hop's
record, because that record is encrypted for the next hop and the check belongs to the next
hop's step 5. The relay's own gateway id is **one of the ids it is configured to serve as**,
not one. The relay's mark store is **durable**, its eviction removes **all** of a route's marks
rather than one, and "least recently used" is defined by the route's most recent activity. The
replay cache's age criterion is the envelope's `freshness_witness` against the route's mark,
**not** a wall clock — the relay has no clock and must not pretend to. And the destination
learns the route length but MUST NOT treat an out-of-range `hop_count` as a reason to reject,
because the destination layer's AAD does not bind it.

**The audit of round 12's closures found four defects in material I had written one round
earlier**, and they are the same class as round 12's CRITICAL:

- The cover-route derivation introduced in v1.4.7 used a KDF label that **§4.1's family table
  does not contain** — and §4.1 states that the table is **exhaustive** and that every
  derivation in the RFC uses a label from it and no other. The closure had violated the rule
  the closure was written under. The label is now in the table, and the note that explains the
  non-extract-and-expand derivations now covers both of them.
- The same closure stated the label's length as **31 bytes**. It is **28**. A number that
  reproduces from the text is the loop's standing test, and this one did not; it was caught
  only because round 13's audit read the new material adversarially rather than admiring it.
- The `Burst` cover-policy variant was given a **detection threshold** that §6.3 says in terms
  does not exist in this RFC. The variant now selects **no cover traffic in this revision**,
  its `sensitivity` field is stated to have no defined meaning, and the burst model is carried
  to §Future Work as **F15**.
- The capacity figures understated the relay's worst case: the high-water store's bound is on
  **routes**, not on (route, hop) pairs, and a relay that keeps eight marks per route holds
  **21 MiB**, not 2.625 MiB. (And the figure the round quoted as "2.75 MiB" was itself
  decimal megabytes: 65536 × 42 = 2752512 bytes is 2.625 MiB. Corrected in v1.7.0.)

**What the round adds to the loop's central point.** Round 12's lesson was that **a closure
may not introduce a name, a variant, a field or a constant the text did not already contain**.
Round 13's is the sharper form of it: **a closure may not introduce a name the text has not
already defined _in the registry that governs it_.** The cover-route label was not a new idea
— it was a new **string** — and §4.1 is a registry. Round 13 also completed the loop's sweep
of the roles: rounds 11 and 13 implemented the **source** and the **relay and destination**, and
between them they found, in §3.2's procedure, three rules that existed only in a neighbouring
section — the transport-vector check, the hop-index range check, and the AADs. **The procedure
was the last place in this document that had not been read as code.**

### Round 14 — the fresh-eyes lens: does the document deliver what it claims?

Round 14 ran as **one lens** — _read this RFC as a stranger, without the thirteen rounds of
context behind it, and ask whether it does what it says it does_ — because the previous
thirteen rounds had all been **inside** the document: they implemented it, cross-checked it
and audited each other's closures. What none of them had done was read it as a **claim** and
ask whether the claims were true. Alongside the lens, the **mission** was checked against the
RFC it carries, because the mission's frontmatter and acceptance criteria had been left
behind by the amendments.

**19 findings: 1 CRITICAL, 11 HIGH, 5 MEDIUM, 2 LOW.** v1.4.9 closes all of them.

**The CRITICAL was a claim that was false on the document's own terms.** §10.2 told an
implementer that the header's `route_nonce` was an **audit hook** — that an auditor who knew
the route's public inputs could use it to recompute the route id and so check the route. But
§2.1 states the opposite, and states it explicitly: three of the route id's preimage fields
are **never published**, so **only the source** can recompute the route id at all. The two
sections used the same word ("auditor") and reached incompatible conclusions, and the §10.2
version would have had an implementer build a **key-management and policy surface** for a
check that no third party can perform. §10.2 now says, in terms, that the `route_nonce` is
**NOT** an audit hook and that no auditor can use it.

**The HIGHs were the document asserting properties its own body had already disowned.** Six
places — the Summary, the Threat Model's coverage table, the Threat Model's exclusions, the
Design Goals table, the Alternatives decision and the Motivation — claimed something the body
refuted:

- The **Threat Model** said `Traffic analysis | Yes — cover traffic mitigates`, while §6.2
  specifies cover traffic as a **rate** with **no timing model and no volume equality** and
  §6.3 says in terms that cover traffic does **not** hide the presence of real traffic. The
  row now says **stated, not mitigated**.
- The claim that cover traffic "hides the presence of real traffic" was **false under this
  RFC's own definition** of cover traffic, and it was withdrawn.
- **"Jitter"** was claimed in three places and denied in one. There is no jitter in this
  protocol: §6.2 specifies a rate, not a timing model, and §8 forbids randomness in selection.
  Every occurrence of the claim is gone, including the Implementation Phase's task 3.4.
- The Summary said cover traffic works "against volume analysis" in the same breath as
  conceding that the source's volume per route is public. The Summary now states the **rate**,
  per domain, with no timing or volume equality guaranteed.
- The Alternatives' decision claimed "privacy properties no existing system offers" — a
  comparative claim about other systems that this document neither substantiates nor, on its
  own account (§3.3's no forward secrecy, no destination authenticity, §Threat coverage's
  global passive observer) meets. The claim is replaced by the accurate one: ORR combines
  layered encryption with multi-transport overlay routing over heterogeneous social carriers,
  and it does not claim forward secrecy or destination authenticity.
- The **global passive observer** was **not** on the Threat Model's exclusion list, although
  the Threat coverage table says it is not mitigated. It is now listed.

**The HIGHs also included three that were the same defect wearing different clothes.**

- **`COVER_RATIO`'s range did not fit its own type.** §6.2 said the ratio MUST be in the
  range 0 to 100000, and the ratio is carried in a `u16`, whose maximum is 65535. Half the
  specified range was **unrepresentable**, so an implementer would have clamped silently and
  no conformance test would have caught it. The range is now **0 to 65535**, in §6.2, in the
  §Operational Requirements table and in §2.5's field comment, and the unit is stated once.
- **§7.2 made the `domain_key` the source's _sole_ entropy input to route selection with a
  MUST** — a requirement the source **cannot discharge** and a verifier **cannot check**,
  because this RFC does not specify the DRS input set (A13) and RFC-0856's selection is not
  required to accept a domain key at all. The rule is now a **SHOULD**.
- **The cover-route construction had no terminating case.** It required the cover route to
  differ from the live route, on the strength of swapping a `domain_key` that the selection
  may not consume — so the assertion failed and the prescribed remedy, "re-select with a
  further derived key", produced the **same list again**, because the derived key was again
  not an input. The construction now requires the cover route to be a **separate route
  instance** — a fresh `route_nonce`, and therefore a different route id, keys, counter and
  replay namespace — with the **same `hop_count`** as the live route's, so the difference is
  guaranteed **by construction** rather than by assertion and the cover envelopes are the
  **same length** as the real ones.
  **(Round 16's audit found this closure WRONG as well as incomplete: v1.4.9's version
  required a **different** `hop_count`, which guaranteed the difference but handed the
  observer a length oracle — every cover envelope a multiple of 370 bytes away from every
  real one, which §6.1 names. v1.6.0 replaces it.)**

**The MEDIUMs and LOWs were the ordinary residue, and three of them were structural.**

- The **drop taxonomy** was reconciled: v1.4.7 said "six distinct drop outcomes" and then
  listed **seven** rows, while a **ten**-name list sat in the **changelog** in §Compatibility and §2.4's
  enum carried **eighteen** variants. **(Round 15's audit found that this closure was
  INCOMPLETE, and that the count was wrong: v1.4.9 built a three-list preamble that pointed
  at a "normative reason-name list below" that did not exist below, and called the enum's
  eighteen variants "nineteen". v1.5.0 replaces the three lists with **one registry** of
  eighteen reason names, each with its actor, its §2.4 variant and its metric identifier.)**
- The **oversize** drop was attributed to the source alone, although §2.7.7 has the relay
  dropping it; the row is split into its source-side and relay-side forms.
- §6.3's cover-route statement was **stale** — it still said this RFC does not specify how a
  source produces a cover route, which §Operational Requirements had specified in v1.4.7.
  **(Round 15's audit found that this closure was INCOMPLETE: v1.4.9 corrected the §Operational
  section's quotation of the stale sentence but left the sentence itself in §6.3. It is
  corrected in v1.5.0.)**
- The **replay cache** had two incompatible eviction rules, and the witness-based one could
  never fire: an accepted entry's witness is by construction at or below the route's mark, so
  no accepted entry ever became evictable and the cache grew without bound. `ORR_REPLAY_WINDOW`
  is now counted in **messages**, not in time, and there is **one** eviction rule.
- The **cover traffic is off by default** — both cover knobs default to 0 — and the document
  now says so where the cover traffic is described.
- The cover route must be a **separate route instance** — a fresh `route_nonce`, and the **same `hop_count`** so that its envelopes are the same length (§Operational Requirements). (Corrected in v1.6.0: v1.4.9 required a **different** `hop_count`, which made every cover envelope a multiple of 370 bytes away from every real envelope and handed the observer a length oracle.)
- §2.7.3's topic sentence said "the onward hop" where the payload says "this hop", and the
  subject is now "this hop".
- **G6** (hop latency) had **no conformance procedure**: no measurement, no environment, no
  percentile. It is now marked a **design target, not a conformance requirement**.
- The **overhead target** was stated twice with different numbers and different meanings —
  cover over real, and cover over total. One quantity is now named, and the conversion is
  given once.

**The structural closure is a new normative section: §What This Protocol Does Not Do.** Six
of this round's findings were the same shape — a summary or a table asserting a property the
body had already disowned — and the cause was structural: **there was nowhere to point to.**
The new section is that place. It is **normative**, it is **the single authoritative
statement** of what ORR does not provide, and **it governs over any summary, goal or threat
table elsewhere in the document**. A conformance suite derived from the threat tables would
otherwise have tested for jitter and for cover-traffic-based traffic-analysis resistance, both
of which the body forbids.

**What the round adds to the loop's central point.** Rounds 7 to 13 each found the previous
round's work printed in one place and not in another. Round 14's is one level up: **the
document had no place where its own limits were stated once.** A specification that states
each limitation separately, in each section, has no way to prevent a summary from
re-asserting the property the summary inherited from an earlier draft of the document. The
cure is not more care in the summary; it is **one authoritative list of what the protocol does
not do**, and the rule that every other place defers to it.

### Round 15 — the conformance-test lens, and the audit of round 14's own closures

Round 15 ran as **one lens** — _write the conformance suite this RFC implies, one test per
normative statement_ — because rounds 11, 13 and 14 had read the document as code, as an
operator and as a set of claims, and none of them had asked the question a test author asks:
**can a test decide this?** Alongside the lens, the **closures of round 14 were audited
directly**, because round 14 had withdrawn claims and added a section, and a withdrawn claim
is exactly the kind of thing that survives in a third place. **18 findings from the lens,
plus 3 more from the audit. v1.5.0 closes all of them.**

**The two CRITICALs were both places where the document gave an implementer two incompatible
rules, or one rule and one contradictory unit.**

- **The cover-rate formula was four orders of magnitude wrong.** §6.2's formula read
  `cover_rate = max(MIN_COVER_RATE, real_traffic_rate * COVER_RATIO)`, while the same
  section defined `COVER_RATIO` in **basis points** with **10000 = 1.0×**. The formula has no
  division by 10000, so a domain configuring a ratio of 15000 emits **15000 times** the real
  rate. Two reasonable implementations — one that divides, one that takes the formula
  literally — differ by four orders of magnitude, and a test written from the formula alone
  asserts the wrong expected value for every configured ratio. The formula now divides by
  **10000**, and the rounding is stated: **floor**.
- **The destination's duplicate-pair insertion was defined twice, incompatibly.** The prose
  said the pair is inserted "after the destination's numbered steps 1 to 5 have all passed,
  that is, only immediately before the payload is delivered" — but the **duplicate check is
  step 6**, and it sits between them. An implementation that inserted after step 5 found the
  pair already in the set at step 6 and rejected **every envelope it accepted**. The insertion
  is now **step 7 of its own**, and §10.1 states the same position.

**The HIGHs were the registry problem and two arithmetic facts the document asserted about
itself.**

- **There was no registry of reason names.** v1.4.7's prose promised a "normative reason-name
  list below"; the table below it had **seven** rows; the **ten**-name list it referred to
  lived in the **changelog** in §Compatibility; and `decryption_failure` was used in the RFC's own
  example while absent from the table, `descriptor_failure` was in neither list, and the
  `InvalidHopIndex` drop had **no name at all** — so the MUST that every counted drop be
  exposed "under the name that list gives it" had no name to give it. There is now **one
  registry**, of **eighteen** reason names, each with its **actor**, its **§2.4 variant** and
  its metric identifier, and a stated rule for how a name is formed (the variant's name in
  `snake_case`). The ten-name list has left the changelog.
- **`OrrError` has eighteen variants, not nineteen.** The document said nineteen in two
  places; the enum has eighteen.
- **`MAX_PLAINTEXT` was "never negative", and the document publishes a negative one.**
  §2.7.7's sentence contradicted Vector 13, where the Discord carrier at `H = 8` computes to
  **-1562** and a negative value is given a defined meaning — the route is inadmissible. The
  value **may be negative**; that is what the table is for.
- **§4.1 said "**Every** derivation uses a label as **both** the salt and the leading bytes
  of the info string", and six of the derivations it tabulates are prefixed hashes with
  neither.** An implementer that took the sentence as the rule would have run the route id,
  the route commitment, the hop leaf and the replay key through `HKDF-BLAKE3` — different
  route ids, different roots, different MAC preimages, an interop failure no conformant peer
  can diagnose. §4.1 now distinguishes the family's **two kinds of member** and names all six
  prefixed hashes.

**The MEDIUMs and LOWs were the ordinary residue, and three of them were the document
mis-describing its own tables.**

- **The largest envelope size was not constructible.** The bounds table and the CPU target
  used **68816 bytes** — the arithmetic maximum at `H = 8` with a 65536-byte payload. But
  §2.7.7 caps the payload at `MAX_PLAINTEXT(route)`, and the largest value any carrier
  permits at `H = 8` is Matrix's **61974** bytes, so the largest **constructible** envelope is
  **65254** bytes. Both numbers are now stated, and the CPU target uses the constructible one.
  **(Round 16's audit found this closure WRONG, in the same way a reviewer finds a wrong
  proof: the 68816-byte envelope is constructible on a route whose hops are all unbounded,
  because §2.7.7 then applies the protocol maximum of 65536 bytes. There are **two**
  maxima, and the document now states both and says which route each applies to.)**
- **The epoch's duration was "not specified by this RFC" in two sections and "at least 1
  hour" in the §Operational Requirements table**, which cited those two sections as its
  sources. The two sections now point at the table's minimum, and the table's untestable
  "MUST be long enough for the rotation to be safe" became a SHOULD with a stated rationale.
- **§3.4's single "Maximum replay state per relay | 65536 entries" row conflated two
  structures** with two different bounds — the high-water store (65536 routes, ≤ 524288
  pairs) and the replay cache (65536 entries). The row is split.
- **The destination "receives exactly three things", and the document cross-checks four
  header fields.** §2.7.4 now says **four header values plus the descriptor**, and §3.2's
  "what the destination is not given" names the same four.
- **`DescriptorFailure { check: u8 }` had no enumerated `check` values**, and its doc comment
  scoped the variant to "steps 1 to 4" while a **fifth** check — the 65536-byte payload
  maximum — had no variant at all. The `check` values are now enumerated as the step number,
  the comment covers steps 1 to 5, and §3.2 says which variant each rejection raises.
- **The length-floor drops named no error variant.** The variant that carries
  `{ expected_min, actual }` was unreachable by any documented step, and the §Error Handling
  table had no row for a truncated envelope. It has one now.
- **§10.1 cited "§3.2's destination step 0",** which does not exist; the pre-open check lives
  in the destination's preamble, and the citation now says so.
- **Vector 13 said "two rows in this table are negative";** exactly **one cell** is.
- The knowledge table's pointer to the destination's cross-checks skipped one of the three.

**The audit of round 14's own closures found three defects in material written one round
earlier**, and they are the same species as round 12's and round 13's:

- Round 14 claimed that **the global passive observer had been added to the Threat Model's
  exclusion list**. It had not: the list was untouched, and its first entry still read
  "Global passive adversary controlling all relays simultaneously", which conflates a passive
  observer with an adversary that controls the relays. The list now has a distinct entry for
  the global passive observer, and the new §What This Protocol Does Not Do section's item 5 matches
  the list's wording.
- Round 14 claimed that **§6.3's stale cover-route statement had been corrected**. It had
  not: v1.4.9 corrected the §Operational Requirements _quotation_ of the sentence and left the
  sentence itself in §6.3, still saying that the RFC does not specify how a source produces a
  cover route.
- Round 14's withdrawal of the cover-traffic claims **missed two places**: the Security
  Considerations' **Size analysis** row still said cover traffic "hides the _presence_ of real
  traffic", and the **Volume analysis** row still claimed "Proportional cover traffic" as a
  mitigation. Both now say **stated, not mitigated**.

And one more that only the audit could see: **the Determinism Requirements still said the
replay cache's eviction "does read a clock"**, because round 14 changed the eviction from a
clock rule to a message-count rule and updated §10.2 without updating the determinism
section. The eviction reads no clock, and the section now says so.

**What the round adds to the loop's central point.** Round 14's lesson was that a document
needs **one authoritative statement of what it does not do**. Round 15's is the same lesson
one level down: **a document needs one authoritative statement of everything it defines** —
and the drop-reason registry is the clearest case, because the names were defined in a
**changelog**. A changelog is a record of what changed; it is not a registry, and a reader
who finds a normative list there has found a list that the next revision will contradict.
Round 13's rule — _a closure may not introduce a name the text has not already defined_ —
turns out to have a second half that this round found: **a closure may not leave a name
defined in a place the next reader will not look.**

### Round 16 — the single-source-of-truth lens, the attacker lens, and the audit of round 15

Round 16 ran as **one lens** with two halves. The **first half** asked a question no earlier
round had asked in this form: _for every quantity the document states twice, do the two
statements agree?_ The **second half** asked, for every security property the document claims,
_name the attack, then check the mechanism_. Alongside them, the **closures of round 15 were
audited directly** — and, as in rounds 12, 13 and 14, the audit found more than the lens did.

**16 findings from the lens: 1 CRITICAL, 3 HIGH, 10 MEDIUM, 2 LOW. Plus 4 more from the audit.
v1.6.0 closes all of them.**

**The CRITICAL was a closure of round 15's own that was false on the document's terms.** v1.5.0
had published "the largest constructible envelope is 65254 bytes" and said the arithmetic
maximum of 68816 bytes "is not constructible". §2.7.7 says the opposite: when **every** hop
on a route is unbounded (RFC-0850's "Unlimited" carriers — Webhook and QUIC in §8.5, NativeP2P and TCP in the platform table), the `min` is over no finite
ceiling and the **protocol maximum of 65536 bytes** applies — so the 68816-byte envelope **is**
constructible. The document has **two** maxima, one per kind of route, and v1.5.0 had published
one of them as _the_ maximum. A test asserting 65254 as the maximum fails against a conforming
all-unbounded route.

**The HIGHs were a registry that restated a preimage wrongly, a construction that handed the
observer an oracle, and a threshold pinned to a scale that does not exist.**

- **§4.1's family table restated the route id's preimage — and got it wrong.** v1.5.0 added
  a bullet listing the six prefixed hashes, and the route-id bullet repeated the preimage from
  memory: it named **four of the preimage's eight fields, in the wrong order**. An
  implementer that built from the table would derive a different route id, and therefore
  different session keys, nonces and MAC keys, and **every envelope would be dropped at the
  peer's hop MAC** — an interop failure with no diagnostic. §4.1 now gives the **label** and
  **points at** the section that defines the bytes, and states the rule that follows: _the
  preimage of a derivation is normative in the section that defines it, and nowhere else_.
  That rule is the round's most transferable finding: **a repeated preimage is a second copy
  to drift.**
- **The cover route's construction guaranteed a difference by handing the observer a length
  oracle.** v1.4.9 required the cover route to have a **different `hop_count`** from the live
  route's, to guarantee the difference _by construction_ rather than by assertion. But the
  envelope's length is `320 + 370 × hop_count + payload`, so a cover route of a different
  length makes **every cover envelope a multiple of 370 bytes away from every real envelope**,
  and an observer separates cover from real traffic **by length alone** — the exact
  size-analysis oracle §6.1's own comment names. v1.6.0 requires the cover route to have the
  **same `hop_count`** and to be a **separate route instance** (a fresh `route_nonce`, hence a
  different route id, keys, counter and replay namespace), which terminates the construction
  **and** keeps the cover envelopes the same length.
- **`min_trust_score` was pinned to a scale that does not exist.** The row said "0 to 1000, on
  RFC-0860's `RelayScore.composite` scale". RFC-0860 §4 computes
  `composite = raw_score * stake_multiplier / 1000` from 0-to-1000 components — its own worked
  example composites to **1188**, and an average relay composites to ~475000. The entire
  permitted range was below the composite of every relay in existence, so the
  "participation threshold" **filtered nothing**, whatever a domain configured. The row is now
  in RFC-0860's composite **points**, and says that a threshold below every relay's composite
  filters nothing.

**The MEDIUMs and LOWs were the ordinary residue, and four of them were the document
mis-describing its own tables.**

- **The hop MAC covers five of the header's eight fields**, and the document said **two** were
  uncovered. The third — the `protocol_version` — was omitted from the count, and a reader
  taking the count would conclude the version was MAC-covered and could skip the version gate.
- **Rewriting the `route_nonce` is a no-op**, not a denial-of-service vector: it feeds the
  route id, and the route id is what the receivers take as given and what the MAC covers, so
  the rewrite changes nothing any receiver computes.
- **The relay's hop-count bound violation was bound to a source-side variant.** The Error
  Handling row raised `InvalidRouteCount` — which §2.4 defines as a **source-side** check —
  and labelled it `malformed_envelope`, so one reason name covered two conditions and the
  relay's counter could not tell a truncated envelope from an out-of-range hop count. It now
  raises `InvalidHopIndex { index, max }` with the reason name `invalid_hop_index`, and the
  registry's rule (one name, one variant) holds again.
- **The carrier-exclusion threshold had two rules with two inequalities**, disagreeing exactly
  at equality — and equality is where the published thresholds sit (1342 bytes at `H = 2`,
  3562 at `H = 8`). There is now **one rule with one inequality**: a ceiling **≤**
  `DOT_OVERHEAD + ONION_OVERHEAD(H)` cannot carry an `H`-hop onion **with any payload** and
  MUST be excluded.
- **§4.1's ephemeral row did not say that the destination's ephemeral uses `0xFFFF` where the
  row says `hop_index`.** An implementer deriving from the registry would derive a different
  destination ephemeral, and **every message would fail at the destination's AEAD** with no
  diagnostic.
- **The cover-overhead target had two numbers.** §Operational Requirements derived a cap of
  3000 basis points from a "30 percent" figure that §Performance Targets never stated, and
  3000 basis points is 23 percent of the total, not 30. There is now **one target, one
  denominator, one number**: ≤ 30% of the total, i.e. `COVER_RATIO ≤ 4285` basis points.
- **The Class A mapping called the route commitment a "consensus-verifiable proof"**, while
  §2.6 says it travels nowhere and is verified by no one.
- **The Adversary Analysis pointed at revision 1.4.4** — two rounds stale — and the five
  answers were re-checked against the current text.
- **§5.2 and §5.2.1 disagreed about `domain_id`** — published against source-local. §5.2.1 is
  right (RFC-0851 publishes no per-hop `domain_id`), so §5.2's comment was corrected.
- **The vectors' `entry_gateway` was hop 0's `relay_gateway` in all but name.** §2.1 now says
  what `entry_gateway` and `exit_gateway` are — the route's **endpoint** ids, which are not
  the hop records' fields — and the vector suite's distinct values are explained rather than
  left as a puzzle.

**The audit of round 15's own closures found four more defects in material written one round
earlier**, and the first two are the most instructive in the loop's history:

- **Round 15's §4.1 closure was wrong**, in the way a wrong proof is wrong: it added a bullet
  that **restated** the route id's preimage and got it wrong. The closure was in the right
  place and the direction was right — six derivations are prefixed hashes and must not be run
  through the extract-and-expand primitive — but the **way** it was written created a second,
  wrong copy of the preimage. **A closure that repeats a normative value can be wrong in a way
  the audit of the closure's _purpose_ will not catch.**
- **Round 15's envelope-maximum closure was false**, for the reason above.
- **Round 15's registry was right in its structure and incomplete in its coverage**: the
  `InvalidRouteCount` row of the Error Handling table was outside it, so the registry's claim
  to be exhaustive was false.
- **Round 15's determinism closure did not reach the Operational Requirements section**,
  which still quoted the pre-closure sentence about the replay cache reading a clock.

And one the audit of the _audit_ found: **round 14's withdrawal of the cover-traffic claims
still missed the FAQ**, which said cover traffic "makes real and dummy traffic
indistinguishable, frustrating traffic analysis" — the seventh place, and the one a reader is
most likely to read.

**What the round adds to the loop's central point.** Rounds 14 and 15 found that a document
needs **one authoritative statement** of what it does not do, and of what it defines. Round 16
finds the third half: **a document needs one authoritative statement of every value it
repeats.** The three defects this round found in round 15's material are all the same defect —
a **restatement** — in three forms: a preimage restated wrongly, a maximum restated without
its exception, and a threshold restated with a figure its owner never stated. The cure is not
more care when copying; it is the rule §4.1 now carries: **the preimage of a derivation is
normative in the section that defines it, and nowhere else.**

### Round 17 — the wire-byte and crypto-binding audit

Round 17 ran as **one mechanical lens**: _recompute every number, and bind every field_.
Four things were checked and four were recorded: the **byte arithmetic** of §2.7 (every
offset, every size, the assembly formula), the **crypto-binding** of every field on the
wire (hop MAC, AAD, ciphertext, or nothing), the **nonce and key discipline**, and the
**reproduction of the published test vectors**.

**7 findings from the lens: 1 HIGH, 3 MEDIUM, 3 LOW. Plus 5 more from the audit of round 16.
v1.7.0 closes all of them.**

**The lens's headline result is a clean bill, and it is worth recording.** Every offset in
§2.7.1's header table sums, the header is 172 bytes, the hop record is 354, the instruction
block is 96 and its encrypted form 128, the destination layer is 148, and the assembly
formula `320 + 370 × H + payload` reproduces for every permitted `H`. **About sixty published
vector values were recomputed independently** — all three hop MACs, the blobs, the
instruction ciphertexts, the destination layer, the outer header, the Merkle roots and paths,
the route ids, the message ids, the replay keys, the commitment and all nine
`MAX_PLAINTEXT` cells — and **every one reproduces exactly**. There is **no** `(key, nonce)`
reuse, and every preimage is unambiguous. **The wire format of RFC-0858 is sound.** That is
the first round in six whose lens found no defect in the bytes, and it is the first thing
this document may be said to have got right.

**The HIGH was a consequence the document stated wrongly, in the section a security reviewer
reads first.** the §Security Considerations section's "Outer-header tampering" row said that rewriting an
uncovered header field "makes the AEAD fail, so the envelope is dropped". That is true for
**none** of the three fields it names:

- rewriting the `route_nonce` is a **no-op** — nothing any receiver computes changes;
- rewriting the `dest_ephemeral_public` fails at the **destination's** AEAD, after the whole
  route has been traversed, not at a relay;
- rewriting the `protocol_version` is caught by the **version gate**, not by any AEAD.

The row contradicted §10.1, which round 16 had already corrected, and the §Compatibility
entry, which round 16 had also already corrected. **Three accounts of one property, and the
one a reader is most likely to consult was the wrong one** — the same failure shape as
round 16's preimage, one level up: a closure that lands in the places the auditor happened
to look.

**The MEDIUMs were three consequences of the same fact — `protocol_version` is bound by
nothing.**

- **The version gate is a cleartext gate.** The field is in **three** of the header's
  uncovered fields; no AAD contains it, the MAC's preimage does not, and the descriptor does
  not carry it. So an active attacker can rewrite it to make a peer **drop** the envelope —
  two bytes and no key material — and the **downgrade** the field exists to prevent is **not**
  protected either. §2.7.6 now says so in terms: a peer MUST NOT treat the version field as
  an authenticated statement. (Binding it would change the MAC's preimage and every AAD —
  a **wire change** — and is therefore a matter for a future revision, not for a draft whose
  published vectors must keep reproducing.)
- **§3.1 step 2k**, the section that _defines_ the preimage, still named **one** field as
  outside the MAC's coverage where §10.1 names three — the exact reader error round 16's
  fix warned about: a reader who took the count would conclude that the version is
  MAC-covered and skip the version gate.
- **The source's work bound was wrong by nearly a factor of two.** §3.4 said the source
  performs at most `MAX_HOPS + 1` AEAD encryptions; §3.1's steps 1g, 2i and 2j give
  `2 × hop_count + 1` — **17** at the maximum route of 8 hops, not 9 — because the
  instruction-block encryptions were omitted from the count. `MAX_HOPS` was also used and
  **defined nowhere**.

**The LOWs were a floor, a dangling reference and a separation that rests on a value.**

- §3.2's length-floor table gave **670 bytes** for the read of the record's
  `encrypted_next_hop` and the blob that follows it. That is a safe **read** floor, but the
  column is headed "Minimum length" and the smallest **conforming** envelope is **1060
  bytes** (§2.7.5 at the minimum route and a zero-length payload). The row now says which it
  is.
- §Compatibility's v1.6.0 entry cited "§3.4's header analysis", which does not exist; the
  analysis is in §10.1 and §Security Considerations.
- **The destination's ephemeral is separated from the hop ephemerals by a VALUE, not by a
  label** — the whole of the separation is the `0xFFFF` where the hop index sits. That holds
  because §3.4 bounds `hop_count` at 8, and it would break silently if the bound moved.
  §4.1 now carries the rule that goes with it: **`hop_count` MUST NOT exceed 65534** while
  the separation is by value, and a revision that raises the bound MUST give the
  destination its own label.

**The audit of round 16's own closures found five more defects in material written one round
earlier**, and the first is the sharpest instance of the loop's central lesson yet:

- **Three places still said the route commitment is "a function which any node can recompute
  and audit"** — §2.3, §2.1's note and the §Security Considerations section's route-poisoning row — after
  round 16 had established in §2.6 that the commitment binds source-local diversity scores
  and the whole ordered hop list, so **no node but the source can recompute it**. The false
  claim survived in **three** places because round 16's fix (the Class A mapping row) was
  applied to the **table** and not to the **prose that quotes the table's subject**.
- **§4.1's family table still restated the destination ephemeral's info string** — the very
  restatement round 16's rule forbids — so the table and the note beneath it disagreed, and
  the table was the one an implementer reads.
- **§6.1's cover-envelope comment still warned about a length oracle** after v1.6.0 had
  changed the cover route's rule so that the cover envelope's length is the **same** as a
  real one's.
- **§Operational Requirements still described §7.2's `domain_key` rule as a MUST** after
  round 14 had made it a SHOULD.
- **The cover domain key's preimage was restated** in §4.1's note, against round 16's rule
  that a preimage is normative where it is defined and nowhere else.

**What the round adds to the loop's central point.** Rounds 14, 15 and 16 each found that the
document needs **one** authoritative statement of something — of what it does not do, of what
it defines, of every value it repeats. Round 17 finds the same defect one level up again,
and it is the last place the defect can hide: **the prose that quotes a corrected table.**
A table can be corrected; the sentences around it that _describe_ the table's subject cannot
be corrected by fixing the table, and nobody re-reads them. The three surviving claims that
the route commitment is publicly auditable are the clearest example in the document's
history: the table said otherwise, the two sentences that said otherwise were in different
sections, and for one round they were all true at once.

And the round's other result is the counterpart, and it matters as much: **the wire format
is right.** Every offset, every size, every preimage, every nonce and about sixty published
values reproduce. Sixteen rounds of review have found defects in the document's _claims_,
its _rules_, its _cross-references_ and its _restatements_ — and none in its _bytes_.

### Round 18 — the quotation sweep

Round 18 ran as **one lens**: _find every sentence in the document that characterizes another
part of the document, and check whether it is still true._ The last three rounds each found
the same defect shape — a section that describes another section's content, where the
description went stale when the target was corrected — so round 18 attacked that shape
directly, with the document's own **§Adversarial Review** and **§Version History** included
in the sweep, because a closure claim is a characterization too.

**17 findings from the lens: 0 CRITICAL, 6 HIGH, 7 MEDIUM, 4 LOW. Plus 4 more from the audit
of round 17. v1.8.0 closes all of them.**

**The HIGHs were four statements that the document's own body contradicted, and one that
contradicted the document's own registry.**

- **§2.3 said a relay learns the _previous_ hop's gateway id from the cleartext hop record,
  and §2.7.2 says the opposite.** §2.7.2's rule is that the record of hop `i+1` travels
  inside hop `i`'s payload blob, so a relay sees **its own** record and, after peeling, the
  **next** hop's record — and no other; §2.7.2 cross-references §2.3 **by name**, and the two
  sections said opposite things about what a relay knows. The false claim was carried in
  **six table cells** of §2.3's knowledge table as well. This is the most consequential
  finding of the round: §2.3 is the document's **knowledge-isolation** section, and the
  isolation argument it builds — _no relay is handed both the source's transport peer address
  and the destination's gateway id_ — was resting on a premise the format does not support.
  The invariant itself holds, and it holds for a different reason: a relay learns the
  **transport peer address** of the hop before it, which is **not** the source's address except
  at the entry relay, and it never learns that hop's **gateway id** at all.
- **§10.1 said a rewritten `route_nonce` means "the envelope is dropped by the AEAD", while
  §10.1's own table twenty lines above said the rewrite is a **no-op.** Round 17 had already
  corrected the same claim in §Security Considerations — a section that cites §10.1 as its
  authority — and §10.1's paragraph kept it.
- **§Error Handling asserted that three variants were "Not in §2.4's enum at all" and that
  the enum "MUST be extended with these three"** — but v1.4.7 had already added all three
  (`Oversize`, `InvalidSharedSecret`, `DescriptorFailure`), and the bullet also mis-cited the
  descriptor-failure range as "steps 1 to 4" where the enum and the drop-reason registry both
  say steps 1 to 5. What is outstanding is the **implementation** in
  `crates/octo-network/src/orr/`, not the specification, and the bullet now says so.
- **§Dependencies said RFC-0860 "is listed above with the Requires block"**, and it was in
  **neither** the Requires block nor the Optional block — it appeared only in the YAML front
  matter's `related` list. The Requires block now carries RFC-0860.
- **§4.1's "two kinds of member" discriminator did not classify the table it describes.** The
  two rows whose salt column reads "label truncated to 32 B" are **family derivations**, not
  prefixed hashes, and the **AEAD AAD prefix** row — whose salt column reads "—" — is **not a
  derivation at all**, so under the stated rule it would have been classified as a prefixed
  hash "with no info string here at all" while the table gave it one. The family has **four**
  kinds, and the discriminator now classifies every row.
- **§Capacity planning attributed a measurement basis to §Performance Targets that
  §Performance Targets does not state.** The per-hop CPU target is measured on an envelope of
  1024 payload bytes at the maximum permitted hop count — but that sentence lived in §Capacity
  planning, and the §Performance Targets section's own row carried a bare `<2ms` with no envelope size at
  all. The basis is now in the row that states the target.

**The MEDIUMs and LOWs were the ordinary residue, and four of them were the document pointing
at the wrong section.**

- Two places cited **§2.7.1** — the **outer header** — for the **destination layer** (§2.7.4)
  and for the exit's knowledge of the destination's gateway id (§2.7.3).
- **the §What This Protocol Does Not Do section's item 6** enumerated **three** unpublished preimage
  fields, and **§2.1 relied on that enumeration** for two more (`entry_gateway` and
  `exit_gateway`). The item now enumerates all **five**.
- **§10.1's heading said "The other uncovered field"** — singular — in a document whose own
  table twenty lines above listed **three**.
- The **review record's** ONION-R4-5 closure quoted the salt-column marker as "truncated to
  32 B" where the table says "**label** truncated to 32 B" — a closure record quoting the
  exact cell it claims to have fixed, with the wrong string.
- The **§Threat coverage** table's verification column was labelled "as of **v1.4.4**" — three
  versions and four review rounds stale — in a document that claims to say what exists today.
- §Compatibility's two migration subsections still asserted the **version-pinning MUST**
  that §Operational Requirements says no longer holds; the requirement is now marked
  historical in both places.

**The audit of round 17's own closures found four more defects in material written one round
earlier**, and they are the same defect the round was aimed at, one level down: round 17's
corrections had landed in §Security Considerations and in the compatibility entry, and the
**same correction** was still missing in §10.1 — the section the other two cite.

- **§10.1 still said the version gate "is what protects it"** after §2.7.6 had said, in terms,
  that **nothing** protects the version field. §10.1's account of the three uncovered fields
  is now a table of its own, one row per field, with the effect of a rewrite stated exactly.
- **§Capacity planning bounded the high-water store at "65536 (route, hop) pairs"** where
  §3.4's table bounds it at **65536 routes** — a different bound for the same structure — and
  called 2752512 bytes "**2.75 MiB**", which is the decimal megabyte figure; it is
  **2.625 MiB**. The same wrong figure appeared in §10.2 and in the round-10 review record.
- **RFC-0850's two tables together list FOUR carriers with no finite ceiling** — Webhook and QUIC in §8.5, **NativeP2P** and TCP in the platform table — Webhook, **NativeP2P**,
  QUIC and TCP — and RFC-0858 said "**Two**". The set matters: a route over NativeP2P or TCP
  is as unbounded as one over Webhook or QUIC, so §2.7.7's all-unbounded rule applies to it,
  and §2.7.5's second envelope maximum is reachable over two more carriers than the document
  said.

**What the round adds to the loop's central point.** Rounds 14, 15, 16 and 17 each found a
missing single authoritative statement — of what the protocol does not do, of what it
defines, of every value it repeats, of every field it binds. Round 18 finds the last hiding
place, and it is the one that had been hiding findings for three rounds: **the prose that
describes another section.** A table can be corrected and the correction is obvious; the
sentences _around_ it that describe what the table says are corrected only by someone who
re-reads them, and nobody re-reads prose. Four of this round's findings are the **same
correction** appearing in two places — round 17 fixed the header-tampering account in
§Security Considerations and §10.1 kept the old sentence; round 16 fixed the route
commitment's auditability in §2.6 and three prose sections kept calling it publicly
auditable.

The cure is not more care in writing. It is the rule this round's record states: **a
characterization of another section is a claim about that section, and it must be re-checked
whenever that section changes.** And the sweep has a property worth noting — **every one of
this round's findings was a sentence that was true once.** Not one was an error in the
original drafting. Seventeen rounds in, the document's remaining defects are almost entirely
**drift**: text that was correct and was not revisited when the thing it described moved.

### Round 19 — the dependent-RFC sweep

Round 19 ran as **one lens**: _look outside this document_. Every one of the previous
eighteen rounds read RFC-0858 and nothing else — implementing it, auditing it, checking its
bytes, checking its claims, checking its cross-references. **Nothing had ever checked the
other direction**: whether the RFCs that depend on ORR still describe it correctly. Round 19
did, across the eight documents that characterize ORR.

**24 findings: 2 CRITICAL, 9 HIGH, 9 MEDIUM, 4 LOW**, plus **11 more** from the audit of
round 19's own closures. v1.9.0 closes all 35, and **five** of the documents are amended.

**The two CRITICALs were both prescriptions in other RFCs that an implementer would have
followed, and both would have produced a broken system.**

- **RFC-0853 §10 prescribed the key derivation RFC-0858 forbids.** The accepted substrate's
  Onion Relay Extension gave the recipe as
  `session_key = HKDF-BLAKE3(shared_secret, "ocrypt:onion:v1", hop_index || route_id)` and
  `nonce = HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", layer_index)`. RFC-0858 §4.1 pins the
  **`v2`** labels and puts the **`message_id`** in the info string of every derivation, and
  says in terms that the family MUST NOT be run any other way. An implementer of the accepted
  substrate would have derived **different session keys, nonces and MAC keys** from every
  other implementation, and **every hop would have failed to open**.
- **RFC-0850 §8.7.3's onion stream frame was structurally incompatible with the ORR wire
  format.** The frame carried only `encrypted_layer` plus a **cleartext `hop_index`** — no
  172-byte outer header, no 354-byte hop record — so a relay built to it could not read the
  `route_id`, the `hop_count` or the `protocol_version`, and could not verify the hop MAC.
  Its cleartext `hop_index` duplicates a value RFC-0858 says lives in the hop record **and
  nowhere else**. The per-route bidirectional stream is wrong for ORR as well: every hop of an
  ORR route is a **different peer**.

**The HIGHs included a false security claim in the accepted substrate, and two collisions of
name.**

- **RFC-0853 §10 claimed forward secrecy** — "each layer uses a fresh ephemeral X25519 key …
  compromise of one relay's key does NOT expose other layers or past sessions". ORR's hop
  agreement is **ephemeral-static**, and RFC-0858 says so in three places. A reader of the
  accepted substrate alone would conclude ORR gives forward secrecy against a relay
  compromise. **It does not**, and the claim is withdrawn.
- **RFC-0853 §1.1 defined `HKDF-BLAKE3` as RFC 5869's HKDF over HMAC-BLAKE3**, the
  construction RFC-0858 §4.1 says does **not** provide RFC 5869's security argument and
  MUST NOT be substituted. The accepted substrate and the draft that depends on it defined the
  primitive differently — and RFC-0858 had already named this as a divergence that must be
  resolved by amending RFC-0853. **It has now been resolved.**
- **Two `route_id`s** (RFC-0856 §4.2's and RFC-0858 §2.1's) and **two `RouteCommitment`s**
  (RFC-0850 §7.3's and RFC-0858 §2.6's) share a name and nothing else — different preimages,
  different purposes, and, for the commitment, different _auditability_: RFC-0850's is public
  and recomputable, RFC-0858's is **source-local and recomputable by no one but the source**.
- **RFC-0858's Proof-of-Relay Integration named a slot that does not exist.** It said the
  proof rides in "the carrier envelope's authenticated data (RFC-0850)" — and RFC-0850's
  `DeterministicEnvelope` is a fixed **282-byte** structure with **no** proof field and no
  authenticated-data region beyond its signature. RFC-0860 §10 puts proof **commitments** in
  the **GDP advertisement**. The section now names the slot that **exists** and says plainly
  that the `RelayForwardProof` itself has **no slot** until RFC-0850 defines one, because
  adding a field would change the 282-byte envelope every size calculation depends on.
- **RFC-0856 §11.1's "NOT" list claimed the route length is hidden.** It is a cleartext
  outer-header field, and an implementer sizing buffers and cover-traffic profiles on that
  assumption would size them wrongly.
- **RFC-0860's privacy table listed cover traffic as the mitigation for traffic analysis** —
  the exact control RFC-0858 disclaims in three places.

**The MEDIUMs and LOWs were the ordinary residue, and four of them were RFC-0858's own
characterizations of other RFCs.**

- **RFC-0858 said RFC-0850's envelope has a "length field".** It has none: the length that
  delimits it is RFC-0850 §8.7.2's transport-level `frame_len`, and in the text-mode DOT
  transport not even a numeric field.
- **RFC-0858's RFC-0008 execution-class table classified a "cover traffic timing"** that does
  not exist (there is no timing model), and justified a Class B "transport selection" by
  "configurable timeouts" — which is exactly the transport timing §8 forbids as a dependency.
- **RFC-0858 attributed all four "Unlimited" carriers to RFC-0850 §8.5**, where **NativeP2P
  and TCP** are not: they live in RFC-0850's **platform table**. The conclusion was right; the
  citation was not.
- **RFC-0858 cited `NodeEnvelope::verify_version` (RFC-0871) twice**, including in a MUST
  NOT, and **RFC-0871 defines no such symbol**.
- **RFC-0858 described RFC-0852 as "gossip propagation of onion envelopes"** — RFC-0852
  contains **no** onion mechanism — and RFC-0857 as "onion-wrapped intent submission", which
  it does not specify either. Both are now marked as future integration points.
- **`docs/architecture/octo-network-architecture.md` §11** was a pre-v1.3 snapshot that
  described a three-field hop struct and claimed **forward secrecy** and **cover traffic** as
  ORR's privacy properties, and reported ORR's size from an early revision.
- **`docs/research/networking-rfc-cross-reference-analysis.md`** is a dated snapshot whose
  cover-traffic and intersection-attack rows asserted the two properties RFC-0858 now
  disowns; it now carries a superseded banner and the corrected rows.

**And one defect the sweep found in RFC-0858 itself, which it flagged as out of lens:** §9
required a route rotation to "re-publish" the route commitment — but §2.6 says the commitment
**travels nowhere** and **no peer recomputes it**. There is nothing to re-publish, and the
rule now says what it means: the commitment is **recomputed**, and it lives only inside the
source's own route construction.

**The amendments.** Five documents outside RFC-0858 were amended, each with a version bump
and a version-history row recording what changed and why:

| Document           | Version | What changed                                                                                                                                                                                                                                                     |
| ------------------ | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0853 (OCrypt)  | 1.2.0   | §1.1's `HKDF-BLAKE3` is the extract-and-expand construction; §10's derivation, layer order and relay knowledge are corrected; the **forward-secrecy claim is withdrawn**; the threat table's two ORR rows no longer credit cover traffic or "prev/next hop only" |
| RFC-0850 (DOT)     | 1.4.0   | §8.7.3's onion-hop frame is **withdrawn**; the onion travels as the carrier payload; §7.3's `RouteCommitment` is marked a different object; the overlay layer's forward-secrecy column records per-message ephemerals with an ephemeral-static agreement         |
| RFC-0856 (DRS)     | 1.1.0   | §11.1's knowledge list states RFC-0858 §2.3's partition and says the route length is public; §11.3 no longer calls the onion encryption probabilistic; §4.2's `route_id` is marked a different object                                                            |
| RFC-0860 (PoRelay) | 1.2.0   | The privacy table's traffic-analysis row no longer credits ORR's cover traffic as a mitigation                                                                                                                                                                   |
| RFC-0855 (MON)     | 1.1.0   | §18.1's future-concealment list no longer offers cover traffic as a way to hide traffic volume                                                                                                                                                                   |

**No envelope field, byte count, size, platform identifier or protocol version changed in
any of them.** The amendments correct _descriptions_ of ORR and one primitive definition.

**The audit of round 19's own closures found eleven more defects in material written in this
same round**, and they are the round's own lesson applied to itself:

- **The round's count said "four documents amended" while it amended five.** The sweep
  amended RFC-0853, RFC-0850, RFC-0856, RFC-0860 **and** RFC-0855; three places in the round
  record said four. The count now says five everywhere, and the two tables that list the
  amendments list all five.
- **RFC-0853's amended §10 named `instructions_key` and `payload_key`** — two keys that
  **do not exist in RFC-0858**. RFC-0858 §3.1 step 3 uses **one** AEAD key per hop,
  `session_key[i]`, with **two** derived nonces (`nonce_payload[i]`,
  `nonce_instructions[i]`). An implementer who took the amended RFC-0853 at its word would
  have derived three keys where the protocol has one, and every hop would have failed to
  open. The names are now `session_key`, `nonce_payload` and `nonce_instructions`, and the
  small-order check and the MAC-key separation are stated alongside them.
- **RFC-0850's §8.7.3 withdrawal left a stale sentence behind** — "The stream stays open for
  the route's lifetime. Multiple hops on the same route reuse the stream." The paragraph above
  it had just withdrawn the per-route stream. The sentence is now replaced by what is true:
  there is **no per-route onion stream**, and each hop's carrier envelope goes to that hop's
  own peer.
- **RFC-0850 carried a stray code fence** after the `EnvelopeFlags` note — a fence with no
  opener, which a Markdown renderer treats as opening a block that then runs to the **next**
  fence, 1,070 lines later, rendering the "Envelope ID Derivation" heading and everything
  between it and §Implementation Phases as a code block. The fence is removed; the document's
  fences now balance.
- **RFC-0856's amended §11.3 ended with a stray `tic).`** — the tail of the sentence it
  replaced, left behind by the edit. It now reads "**Validation remains deterministic.**".
- **RFC-0860's Phase 1 task table carried the amendment note in the "RFC Dependency" cell**
  of row 1.1, and a blank line that **split the table in two**. The note is in the version
  history where it belongs, and the table is one table again.
- **RFC-0858's §Dependencies still described RFC-0852 and RFC-0857 as onion-capable** —
  "gossip propagation of onion envelopes" and "onion-wrapped intent submission" — which the
  round's own finding said neither RFC specifies. Both are now marked as **future integration
  points**, in §Dependencies and in §Related RFCs.
- **RFC-0858's §6.2 still listed "Burst matching: Cover traffic during detected burst
  patterns"** as a supported mechanism, two paragraphs above the mapping table that says
  `Burst { sensitivity }` produces **no cover traffic at all** in this revision. The bullet now
  says so.
- **The architecture document's ORR line counts were wrong twice over** — the graph node and
  the module table said 1,048 lines (an early revision), and the module table's "Files"
  column said 5 where the module has 7 files. All three are now the current figures.
- **The neighbour amendments' history rows said they were corrected against RFC-0858 v1.8.0**
  when the round's own result is v1.9.0. Every such reference now says v1.9.0.

**What the round adds to the loop's central point.** Eighteen rounds in, every finding had
been **inside** the document: its claims, its rules, its bytes, its cross-references, its
prose. Round 19 found that the document's **neighbours** had been describing it, and that
they had been describing it for **eighteen rounds** without either side noticing. RFC-0853
prescribed a key derivation RFC-0858 forbids; RFC-0850 carried an onion frame RFC-0858 cannot
accept; RFC-0856 hid a route length that is public; RFC-0853 claimed a forward secrecy RFC-0858
disclaims in three places. **A specification's real surface is not its own text but the text
that points at it.** The same lesson the loop had been teaching internally — _one place states
each thing, and everything else refers to it_ — turns out to be a lesson about the **whole
repository**, and it is the reason this round's two CRITICALs were not found earlier: they
were never in the file anyone was reading.

### Round 20 — the closure-verification lens

Round 20 asked one question of every one of round 19's 35 closures: **is this actually
closed?** Not "was the defect described correctly" and not "does the round record say it is
closed" — but **is the text in the state the closure claims**.

**15 findings: 0 CRITICAL, 5 HIGH, 5 MEDIUM, 5 LOW.** v1.10.0 closes all 15.

**Every one of them has the same shape: a closure written in one section and left standing
elsewhere.** Round 19 amended five documents and closed 35 findings, and applied each closure
as a **local edit**. Nothing in the process asked whether the edit propagated. It did not, in
fifteen places, and in two of them the closure was not merely incomplete but **newly wrong** —
it replaced a defect with a different defect.

**The most consequential finding was older than round 19.** Round 18's §2.3 closure was a
HIGH finding — "a relay learns the previous hop's gateway id from the cleartext hop record",
which §2.7.2 denies — and round 18's round record says it was corrected. **§2.3 was
byte-identical in v1.7.0, v1.8.0 and v1.9.0.** The sentence stayed; the six table cells
stayed; only the round record said otherwise. Round 19 then amended RFC-0853, RFC-0856 and
the architecture document to state the **opposite** of what §2.3 said — which is the only
reason the contradiction was ever noticed. A closure that is written in the record and not in
the text is not a closure; and it is invisible to the round that writes it, and to the next
round, and to the one after that, until something downstream contradicts it.

**The five HIGHs.**

- **§2.3's previous-hop sentence was false on the wire format**, and its table cells, §3.2's
  per-hop-knowledge table and §Roles and Authorities all repeated it. §2.7.2's hop record
  carries **no previous-hop field**, and §3.1's layering means a relay at hop `i` receives
  `record[i]` and, after peeling, `record[i+1]` — it never sees `record[i-1]`, which was
  inside `payload_blob[i-1]`. What a relay observes of the hop before it is the **transport
  peer address** it was handed the envelope by. The privacy conclusion the paragraph was
  making survives; its stated mechanism did not, and the real property is **stronger**.
- **§What This Protocol Does Not Do item 8** still said the Proof-of-Relay "is carried in the
  carrier envelope's authenticated data" — the exact slot §Proof-of-Relay Integration had just
  denied — in a section that declares itself **governing over every other section**.
- **§4.1's conformance obligation** still said RFC-0853 §1.1 "still describes its HKDF as RFC
  5869" and that "RFC-0858 does not amend RFC-0853 itself", contradicted by round 19's own
  amendment of RFC-0853 to v1.2.0.
- **RFC-0850's withdrawal of the per-route onion stream** left the stream in its normative
  stream table, its framing sentence, its §8.7.5 integration row and its **Phase 5
  implementation task** — so an implementer working from RFC-0850's task table would build
  the protocol round 19 withdrew.
- **The three neighbours' "previous hop's gateway id" claims**, which contradicted §2.3 and
  had to be re-checked once §2.3 itself was corrected.

**The two newly-wrong closures.** Round 19's Proof-of-Relay closure prescribed carrying the
proof "in the transport framing that already delimits it (RFC-0850 §8.7.2) or in a side
channel" — but RFC-0850's frame is `[u32 frame_len][u16 type][envelope_bytes]`, which has no
proof field, no proof type code and no proof framing, so the MUST was unsatisfiable without
extending RFC-0850. And the architecture document's replacement `struct OnionHop` was
presented in **wire order** under the RFC's own type name, with §2.2's "MUST NOT be
serialised field-by-field" warning dropped — re-creating in a new form the very defect
RFC-0853's round-19 amendment had been written to prevent.

**What the round adds to the loop's central point.** Twenty rounds in, the loop has found
defects at every level of the document — its claims, its rules, its bytes, its cross-references,
its prose, and its neighbours' prose. **Round 20 found a new level: the closures
themselves.** A review that verifies only the _finding_ is verifying half the work; the other
half is whether the _fix_ landed, everywhere it needs to, and whether it landed correctly. That
half had never been audited — not in round 19, and, as §2.3 shows, **not in round 18 either**.

### Round 21 — the propagation lens and a fresh-eyes correctness pass

Round 21 did two things. It **re-verified round 20's fifteen closures** — did they land, in the
text, everywhere? — and it ran a **fresh-eyes correctness pass** over the document as a
specification, reading it as an implementer who must build it.

**11 findings: 2 HIGH, 5 MEDIUM, 4 LOW.** v1.11.0 closes all 11.

**Round 20's closures held.** All fifteen of round 20's corrections are in the text where they
were put, and none of them introduced a new contradiction. The §2.3 relay-knowledge correction
propagated to its two companion tables and to the three neighbours that had been made to
contradict it; the Proof-of-Relay correction reached the exclusion list; the RFC-0853
conformance obligation is closed; RFC-0850's onion-stream withdrawal reached all five of the
places it had to reach. **That is the first round in twenty-one whose closures were all
verified as applied** — and it is worth saying plainly, because round 20 found fifteen that
were not.

**The two HIGHs were in the reason-name registry, and they are the registry's own fault.**

- **The rule that forms a reason name invalidated six of the registry's own thirteen
  normative names.** The registry said a reason name **is** the §2.4 variant's name in
  `snake_case`, and that "a name that is not the snake_case of a variant is not a reason
  name". But `replay` is not the snake_case of `ReplayDetected`, `mac_failure` is not that of
  `MacVerificationFailed`, `decryption_failure` is not that of `DecryptionFailed`,
  `unsupported_version` is not that of `UnsupportedProtocolVersion`, and neither
  `counter_rewind` nor `version_unsupported_source` is the snake_case of anything. Read
  literally, the rule said that **a third of the registry's normative names did not exist**.
  An implementer had to choose between the table and the rule. The rule is now stated
  correctly: the **registry governs**, the snake_case derivation is the usual case, and the
  seven exceptions are enumerated with the variant each is raised by.
- **`HighWaterStateLost` carried a MUST to be exposed "as a distinct signal", and the
  exhaustive registry had no name for it.** §2.4 says "the relay MUST expose it as a distinct
  signal"; the loss procedure in §Operational Requirements says a relay that loses its
  high-water store MUST "**count and expose** the loss as a distinct event (below)"; and the registry
  below had thirteen names, none of them for this. The registry also forbids inventing a name
  that is not in it. There was therefore **no compliant way** to comply. The registry now has
  **fourteen** names, and the fourteenth is `high_water_state_lost`.

**The three MEDIUMs besides those are one actor, one count, and one procedure step.**

- **§6.2 said "Gateways generate cover traffic"** while §6.1, the rest of §6.2 and the
  Operational Requirements all make the **source** the emitter and the holder of the cover
  route's keys and counter. The section's first sentence named the wrong party.
- **§2.7.4 said the destination receives "exactly **four** header values"** — but the
  destination is handed the whole **172-byte outer header**, and `hop_count` is a fifth value
  it uses. §2.3's and §3.2's tables already gave it the route length; §2.7.4 did not.
- **§3.2 step 4 said "reject the envelope if it exceeds the protocol bounds"** without naming
  the range or the variant — while the reason-name registry and §Error Handling both cite
  _that step_ as where the `hop_count` bound is enforced. The step now states the range
  (**2 to 8 inclusive**), the variant (`InvalidHopIndex { index: hop_count, max: 8 }`) and the
  reason name, and distinguishes it from the carrier-ceiling drop.

**The LOWs.** Vector 4 called a 132-byte descriptor plus a 24-byte payload a "**156-byte
descriptor**"; the operational values table cited §3.2 for the in-flight bound that only
§Capacity planning states; the registry's `Actor` column called `unsupported_version`
relay-only although the destination runs the same version gate and counts it — which also made
the registry's own "nine of the thirteen are relay-side … and one is the destination's" wrong.

**And the propagation lens found three more, all of them the same failure mode as round 20's.**
§2.7.7's new carrier-coverage correction named **three** carriers excluded at every hop count
(**Twitter, Bluesky, BLE**) when **five** are — **LoRa** at 256 bytes and **IRC** at 512 are
also below the 1342-byte threshold at `H = 2`. One citation still attributed all four
"Unlimited" carriers to RFC-0850 §8.5, which lists two of them. And four references named a
neighbour's version that the same round had moved on (**RFC-0853 v1.2.0** and **RFC-0850
v1.4.0**).

**What the round adds to the loop's central point.** Twenty-one rounds in, the loop has now
found defects at every level it can reach — the document's claims, rules, bytes,
cross-references and prose, its neighbours' prose, and **its own closures**. Round 21 found
the third of those last: **the closure-verification lens is itself only a lens**, and a round
that verifies closures still has to verify the document independently. The fresh-eyes pass
did, and it found two HIGHs in a registry that nineteen earlier rounds had treated as settled.
**A registry is a document like any other, and it has to be read as carefully as the prose
that depends on it.**

**A positive result worth recording.** The fresh-eyes pass **re-implemented BLAKE3, §4.1's
extract-and-expand HKDF-BLAKE3, X25519 and ChaCha20-Poly1305 from this RFC's text alone** and
re-derived Vectors 1, 2, 2b, 2c, 3, 4, 6, 7, 8, 9, 10, 11, 12 and 13 — the route id, the hop
leaves, the layered route root, every session key, nonce and MAC value, the destination
layer's ciphertext, both published `hop_mac`s, all three blobs and records, the Merkle roots
and paths for `H = 5` and `H = 6`, and the whole `MAX_PLAINTEXT` table with the 1454-byte
envelope. **Every published value reproduced byte-exactly.** The wire format and the vector
suite are sound; every defect this round found is in the prose and in the registry, not in the
bytes.

### Round 22 — the registry and operational-text lens

Round 22 read the document's **two registries** and the **operational text around them** as a
single object: every reason name, every `OrrError` variant, every drop §3.2 performs, every
count the document states, and every sentence the operational sections make about the two.

**12 findings: 1 HIGH, 9 MEDIUM, 2 LOW.** v1.12.0 closes all 12. Ten came from the
registry lens; two more — the `freshness_witness`'s unaccounted leakage and the exception
table's count — were found by a further read of the operational text while closing the
first ten.

**Round 21's eleven closures all held.** The registry grew to fourteen names, the
name-formation rule was corrected, the exception table enumerated, `unsupported_version`'s
actor was fixed, §6.2's emitter, §2.7.4's header-value count and §3.2 step 4's bound all
landed. None of them left a residue.

**The HIGH was that four of §3.2's drops had no name and no variant at all.** §3.2's
sixteen steps name a variant at every point where an envelope is discarded — and four points
named none:

1. **step 5**, the hop record's `relay_gateway` naming none of this relay's configured
   gateway ids — a drop with no `OrrError` variant and no reason name;
2. **step 11**, the **instruction block's** AEAD failing to open — a drop with no variant, and
   one that an implementer would most plausibly have conflated with the payload blob's
   `decryption_failure`, although the two are **different AEAD opens**, distinguished by their
   AAD's purpose byte (`0x01` against `0x00`);
3. **step 11**, the instruction block's 16 padding bytes or its 26 reserved bytes being
   non-zero — a protocol violation, not a cryptographic failure, and so a distinct condition
   from step 11's first;
4. **step 12**, the transport vector the relay just read not hashing to the
   `transport_vector_root` in its **own** hop record — distinct from `commitment_failure`,
   which compares the hop **leaf** against the **header's** root.

The registry forbids inventing a name, so an implementer reading §3.2 as written had **no
compliant way** to count these four drops at all — the same shape as round 21's
`HighWaterStateLost` finding, in the same registry, and the lesson is the same one: **a
registry that is declared exhaustive has two failure modes, and only one of them is a name
that should not be there.** A name no rule raises is a defect; a drop no name reaches is a
defect; and this round found the second kind in a registry that round 21 had just corrected
in the first.

**The closure went further than the finding, and had to.** Naming the four drops was not
enough: the other twelve steps of §3.2 that drop an envelope named their variant in the
**Error Handling** table but not **at the step** — "DROP the envelope", "DROP it", "drop the
envelope and do not forward" — so an implementer coding the procedure as written had to look
the variant up somewhere else, and the procedure was the thing being implemented. **Every
drop in §3.2 now names its variant and its reason name at the step that raises it**, the
destination's steps included, and the three Error Handling rows that carried a variant but no
reason name now carry both.

**The eight MEDIUMs.**

- **A fifth un-named drop**: §3.2 step 12's transport-vector-root mismatch, separated from
  the HIGH's fourth item once the two were seen to be one drop with two names in the making.
  It now has its own variant, `TransportVectorMismatch`, and its own reason name.
- **A registry name that no rule raises.** `version_unsupported_source` was in the registry,
  in the exception table and in round 21's compatibility entry — and **no rule in the document
  ever raised it**. §2.7.6's version gate is one check, counted by a relay and by the
  destination, and §3.2's step 2 raises `unsupported_version`. A name with no rule behind it
  is a name an operator will eventually see on a dashboard and cannot explain. **It is
  deleted**, and the registry is now **seventeen** names: fourteen from round 21, plus the
  four new ones, less the deleted one.
- **The `replay` row's actor and citations.** The row said the actor was the relay alone, but
  §10.1 gives the destination two duplicate checks that raise the same name, and §10.2 and
  §3.2 step 6 raise it at the relay. The actor is now "relay and destination", and the row's
  citations name all three sites.
- **§4.1's family table claimed an exhaustiveness it did not have.** The obligation read
  "every derivation in this RFC uses a label from this table and no other", but **five
  unlabelled `BLAKE3-256` constructions** sit outside the table: the `transport_vector_root`,
  the Merkle tree's internal node, and the `relay_hash`, `transport_hash` and
  `diversity_hash`. They are single digests with no label, no salt and no info string, and
  they are not run through the extract-and-expand primitive at all. The obligation's true
  scope is **every derivation that carries a label**, and it now says so.
- **The revision pointer in §Adversary Analysis was stale.** The 5-Question test was answered "for
  the specification as corrected by revision **1.6.0**" — a pointer that was already one
  revision stale when it was written and is now six rounds out. It points at 1.12.0, and the
  answers were re-checked against this text.
- **The replay-window eviction predicate differed by one.** §10.2 said an entry becomes
  evictable when the mark has advanced **more than** `ORR_REPLAY_WINDOW` messages past it;
  the Operational Requirements said the window is the number by which the mark must advance
  **at least** that many messages. Two implementers would have built two relays that evict
  on different schedules. The predicate is now exact and stated once: `m >= e +
ORR_REPLAY_WINDOW`.
- **`high_water_state_lost` was counted as a drop, and it is not one.** The registry's metric
  identifier was `orr_drop_total{reason="high_water_state_lost"}`, so a relay that lost its
  high-water store — a **security event** — reported it as a discarded envelope. It has its
  own counter, `orr_high_water_state_lost_total`, and the row says why.
- **The exception table's count was five, and it is six.** `instruction_decryption_failure` is
  also not the `snake_case` of `InstructionDecryptionFailed` — it is named for **what failed**
  (the instruction block) rather than for the class of failure, because the payload blob's
  AEAD failure is `decryption_failure` and the two must be distinguishable. The table was
  missing a member of a set it declared exhaustive, and the count was wrong in the sentence
  and in the table. The table gains the sixth row, the count reads **six** wherever it is
  stated, and the row says why the name differs — which is also where the two AEAD failures'
  distinction is now made in the registry itself.
- **The `freshness_witness`'s leakage was unaccounted for.** The source's per-route counter
  is on the wire in the cleartext, but no leakage account named it: the Traffic Analysis
  section's per-route-volume row named only the `message_id`, and assumption **A10** listed
  only `message_id`, `hop_count` and `dest_ephemeral_public`. This is the round's own
  finding, made while auditing the operational text. The witness leaks **more** than the
  keyed `message_id` does: it leaks the **order and the spacing** of a route's messages, not
  just the count. The account now says so — in §2.3's list of what is public, in the Traffic
  Analysis row, in A10 and in §What This Protocol Does Not Do.

**The two LOWs** were two truncated sentences — "no single relay holds both" without its
object, in two places — and `high_water_state_lost`, which was counted on `orr_drop_total` as
though a relay that lost its high-water store had discarded an envelope, and whose "Where"
cell was not a § reference. The former has its own counter now, and the latter is a §
reference. The registry's own **actor tally** was also wrong — it counted the relay-only
names wrongly once round 21's `unsupported_version` correction landed — and it is now derived
from the table: **eleven relay-only, two relay-and-destination, one all-three, two
source-only, two destination-only**.

**A positive result.** The registry's arithmetic was checked end to end: **seventeen** names,
**twenty-two** enum variants, **six** exception rows, every one of §3.2's sixteen steps
naming a variant or a reason name that exists, and every capacity and threshold figure
recomputed from its inputs. The registry now agrees with the prose everywhere it is read from.

### Round 23 — the dry check, and the registry's citations

Round 23's job was a **dry check**: verify that every closure round 22 recorded is actually
applied in the text, and look for anything new. **It is not dry.**

**2 findings: 1 HIGH, 1 MEDIUM.** v1.13.0 closes both.

**Round 22's twelve closures all held** — the second consecutive round whose closures all
verified — and every derived claim recomputes correctly from the text: **eighteen** reason
names, **twenty-three** enum variants, **seven** exception rows, the actor tally, and every
dropping step of §3.2 naming its variant and its reason name **at the step**.

**The HIGH was that §3.2 step 14 — the payload blob's AEAD open — named no variant and no
reason name.** The step read:

> 14. Decrypt this hop's payload blob with nonce_payload → the plaintext of this hop's layer
>     (§3.1 step 2j).

and went straight on to the length checks. It never said what happens if the decryption
fails. `DecryptionFailed` does not appear in §3.2 at all. Yet the registry **cited step 14 as
its home** — `decryption_failure | relay | §3.2 step 14` — and the Error Handling table had
the row. So the registry pointed at a step that did not contain the failure it claimed to
locate, and an implementer reading §3.2 as the procedure — which is what §3.2 is — had **no
instruction at all** for the protocol's most likely rejection.

**Why round 22 missed it.** Round 22's HIGH was "four of §3.2's drops have no reason name and
no variant", and it was found by reading the **dropping** steps. Step 14's failure is not a
**drop** — it is the **absence of a drop instruction**. The lens looked for steps that said
"DROP" and did not name a variant; step 14 says nothing at all, which is invisible to that
search. Round 23 found it by checking the registry's **"Where" citations against what each
cited step actually contains** — the check round 22 did not perform, because round 22 was
verifying that names existed, not that the citations resolved.

**The MEDIUM was that the destination's own AEAD open had no name at all.** The destination's
procedure opens the destination layer with its AAD's purpose byte `0x02`, and nothing in
§3.2 says what the destination does if that open fails — its numbered steps 1 to 5 all begin
"Check that the descriptor's …", which presupposes an open descriptor. The Error Handling
table's `DecryptionFailed` row has the actor **relay**. So the document describes **three**
AEAD opens and named the failure of **one** (§3.2 step 11, `instruction_decryption_failure`):
the relay's payload blob's (now closed) and the destination layer's were both unnamed.

**The lesson is a sharper version of round 22's.** A registry's **"Where" column is a claim
about another section**, and it must be checked against that section's text. Round 22 checked
that every name had a row; round 23 checked that every row's **citation resolved** — and two
citations pointed at steps that do not contain what the registry says they contain. **A drop
that is not written as a drop is invisible to a search for unnamed drops**, and there are two
of them.

**The wire format is confirmed sound again.** Round 23 changed no byte:
the new variant carries no wire field, the new reason name is a metric label, and the
protocol version stays `0x0105`.

### Round 24 — the citations, one level deeper

Round 23's lesson was that **a registry's "Where" column is a claim about another section,
and it must be checked against that section's text**. Round 24 applies that lesson to **every**
registry in the document rather than to the reason registry alone, and to the **Error Handling
table** — the document's second table of normative drop conditions, which rounds 22 and 23
both amended without ever auditing its rows against the registry.

**2 findings: 1 MEDIUM, 1 LOW.** v1.14.0 closes both.

**Round 23's two closures both held**, and every derived claim recomputes correctly:
**eighteen** reason names, **twenty-three** `OrrError` variants, **seven** exception rows,
the actor tally, every dropping step of §3.2 naming its variant and its reason name at the
step, and every `§3.2 step N` citation resolving.

**The wider sweep found no other defect.** Every `§3.2 step N` citation in the document
resolves; every registry row's "Where" cell resolves and names the variant and reason name
the row claims; every cross-RFC `§X.Y` reference is correctly attributed to a neighbour; all
fourteen `ocrypt:onion:v2:*` labels are in §4.1's family table and every table entry is used;
and the carrier arithmetic (the 1342- and 3562-byte thresholds, the five excluded carriers, the
61974-byte `MAX_PLAINTEXT`, UDP's 65535 against Matrix's 65536) and the wire-format figures
(the 172-byte header, the 354-byte hop record, the 96 + 16 + 16 instruction field, the
132-byte descriptor, `320 + 370·H`) all recompute exactly.

**The MEDIUM was that the Error Handling table's first row named the variant but not the
reason name.** The row is the relay's own hop index not below the header's `hop_count`
(§3.2 step 5), and it read:

> `InvalidHopIndex { index, max }`

with no reason name. §2.4's `InvalidHopIndex` doc comment assigns one explicitly — "The
operator-visible reason name is `invalid_hop_index`" — and the **second** `InvalidHopIndex`
row in the same table, the other of §2.4's two ways, does carry it. So the table had two rows
for one variant and **the two rows disagreed**. The registry's `invalid_hop_index` row cites
**both** conditions, so an implementer coding from the table alone had a name for one and none
for the other. §3.2 step 5 names the reason, so the procedure was right and the table was the
odd one out.

**The LOW was that the registry's `oversize` row's actor did not match the table.** The
registry says "relay"; the Error Handling table has a **source-side** `oversize` row ("the
source refuses to construct it, nothing is emitted"), and the registry's own citation —
§2.7.7 — is where the source-side rule lives ("If the payload exceeds `MAX_PLAINTEXT`, the
source **MUST drop the message**"). The registry's actor is now "relay and source", its Notes
say which is which, and the **actor tally** is recomputed: **ten relay-only, two
relay-and-destination, one relay-and-source, one all-three, two source-only, two
destination-only** — still eighteen names.

**The lesson extends round 23's.** Round 22 built the registry; round 23 found that a
registry row's citation could point at nothing; round 24 found that **a table can disagree
with the registry about a row it shares with it**. The check is the same in both rounds:
**take every normative row and ask what the other normative sections say about it.**

**The wire format is confirmed sound again.** Round 24 changed no byte.

### Round 25 — the code lens

Round 25 is the first round in a while to look **outward** — at the shipped code the RFC
describes, rather than at the RFC's own prose. The question it asked is narrow and useful:
**are the RFC's statements about the code accurate?**

**8 findings: 1 HIGH, 5 MEDIUM, 2 LOW** — seven distinct defects, with one of the eight
folding into a closure already made in this revision. v1.15.0 closes all of them.

**The code is in the state the RFC says it is in.** All **thirteen** live code defects the RFC
enumerates are live, and the majority of the RFC's forty code claims were checked and
**hold**: the 96/128/112 widths, `peel_layer` ignoring the 16 padding bytes, the unverified
reserved region, the empty AAD everywhere, the shared `(key, nonce)`, the absent `message_id`
in both KDFs, the public-`route_id` ephemeral, the flat route root, the absent small-order
check, the absent `inclusion_path`, the two-test-file-only consumer set, the dead
`ocrypt/onion.rs`, and all three published `transport_vector_root` values.

**The HIGH was in the test vectors, not the code: Vector 2c's published instruction block is
95 bytes, not 96.** The suite's headline claim is that "every value below reproduces from the
text", and §Key Files to Modify requires the suite to be transcribed as an executable test.
The published block was:

> `instructions_plaintext (hop 1) = 0404…04040004d2…d2000503030000…`

**One `d2` byte pair is missing from the `domain_id`.** The block is therefore 95 bytes, its
`domain_id` field is 31 bytes where the layout makes it 32, and every field after it is
shifted by one: the block parses as `priority = 0x0503` (1283, not 5), `censorship_score = 0`
(not 3), and 25 reserved bytes (not 26). The RFC's own prose one line above the value says
"the published `type 4 / D2 x 32 / priority 5 / bandwidth 3 / censorship 3`", and the
normative layout of §2.7.3 — which the RFC declares to be the shipped code's layout — makes
the block 96 bytes. An implementer transcribing the published value would have built a
**95-byte instruction block**, and Vector 8's 96-byte block, which does match the code
exactly, would not have reproduced beside it.

**The four MEDIUMs.**

- **The RFC's list of what the code's error enum lacks named five variants; it lacks
  thirteen.** §2.4's enum has twenty-three variants, `error.rs` has ten, and the list was
  last written for v1.4.7 — so the four variants v1.12.0 added and the one v1.13.0 added were
  never listed. The document's own statement of the outstanding implementation work was
  **seven rounds out of date**.
- **The RFC's own account of the shipped hop MAC was wrong.** Defect 8 said the MAC covers
  "neither the outer header's `layered_route_root` and `hop_count` nor the payload blob". It
  **does** cover the blob — `compute_hop_mac` takes it as its second argument. What is
  missing is the blob's **4-byte length prefix**, which is what §3.1 step 2k binds and what
  makes the omission exploitable.
- **The RFC put the non-constant-time MAC comparison in the wrong function.** Defect 4 said
  it is "at its call site in `construct_onion`"; `construct_onion` performs **no comparison**
  at all — it is the construction side and computes the MAC. The comparison is in the
  relay-side `peel_layer`.
- **The RFC pointed at the wrong file for the RFC-canonical derivation.** The KDF-alignment
  row said the `ocrypt:onion:v2:*` derivation "lives in `crates/octo-network/src/ocrypt/onion.rs`" —
  which is the **dead, forbidden** parallel implementation using the `"ocrypt:onion:v1"` and
  `"ocrypt:onion:nonce:v1"` domains that §Key Files to Modify orders **deleted**. The v2
  family exists nowhere in the tree: it has to be **written**, not found.

**The two LOWs** were that §4.1 claimed the shipped code's class annotations "are reconciled
to that in the Implementation Phases section", a section that mentions **no** execution class at all,
while the code's own `ORR_EXECUTION_CLASS_TABLE` has **two** entries that contradict this RFC
("Onion construction" as Class C, where route construction is Class A, and "Cover traffic
generation" as Class C, where the RFC states there is no cover-traffic timing model to
classify); and that the RFC says the AEAD is **Class B** in §4.1 while the §RFC-0008
Execution Class Mapping table says **Class A**.

**And one more code claim the RFC makes is now corrected**: §2.7.3's "verified against the
tree" list did not record that `peel_layer` **never performs the transport-vector-root check**
at all — it parses the transport vector out of the instruction block and never compares it
against the relay's own hop record.

**The lesson.** The loop's characteristic defect, at its largest scale yet: a section that
states a fact about **something outside itself** is not re-checked when the other thing
changes — and this RFC's own review rounds are what changed it.

**The wire format is confirmed sound again.** Round 25 changed no byte:
the one value it corrected, Vector 2c's published instruction block, is a **test vector**,
not a wire field.

### Round 26 — every published vector, re-derived

Round 25's HIGH was a **published test vector that was wrong by one byte**, and it survived
twenty-four rounds of review because every earlier round checked the vectors against
**themselves**. Round 26 applies the lesson one level deeper: **re-derive every published
value from the text alone, with no reference to the published value, and compare.**

**1 finding: 1 MEDIUM.** v1.16.0 closes it.

**Every published value reproduces.** The whole chain was re-derived from this document's own
text — BLAKE3, the §4.1 extract-and-expand construction, ChaCha20-Poly1305 and X25519 — and
every value matches: the three transport vector roots, the three hop leaves, the Merkle root,
all three inclusion paths and the root recomputed from each, both halves of Vector 1, the
keyed `message_id`, the ephemeral publics and all three shared secrets, all three session
keys with their six nonces and three MAC keys, the destination key and nonce, the keyed hop
MAC, both replay keys, the diversity digest in both widths, the relay and transport hashes,
the route commitment, **the three instruction blocks (decrypted from the published
`encrypted_next_hop` fields)**, **the destination descriptor (decrypted)**, both XOR
assertions in the corrected construction and both in the legacy one, and all nine cells of
Vector 13's carrier table.

**Two positive results worth recording.** The **legacy** construction's negative half holds:
the legacy payload and instruction ciphertexts XOR to the same value as the destination layer
and the instructions plaintext, because the shared `(key, nonce)` makes the keystream cancel
— the defect v1.2.0 removes, demonstrated executably. And the **corrected** construction's
two XORs **differ**, which is the same fact from the other side.

**The MEDIUM was about the RFC's honesty, not its protocol.** §Test Vectors opened with the
claim that "every value below reproduces from the text", and rounds 21 and 22 both recorded
that claim as a **positive result**. **It was false for one vector for at least three
revisions**, and the claim was asserted as verified. Round 26 also **proved** that round 25's
correction is the right one rather than a guess: hop 1's published `encrypted_next_hop`
**decrypts** under hop 1's published key, nonce and AAD to exactly the corrected 96-byte
value, and the old 95-byte value does not decrypt to anything. The ciphertext was always
right; the published plaintext was a transcription typo.

**The lesson.** **A claim that a suite was verified is itself a claim about the suite, and it
goes stale exactly like any other.** The RFC recorded the suite's coverage claim as a
positive result and did not re-check it when the vectors changed around it — the same
defect the loop has been closing in the registry, in the citations, and in the code claims,
now caught in the suite's own claim.

**The wire format is confirmed sound again, and now on stronger
evidence than ever**: the suite is not merely internally consistent, it is **reproducible
from the text alone**.

### Round 27 — the historical record

Rounds 19 to 26 audited the protocol's **rules**, its **registries**, its **citations**, its
**claims about the shipped code**, and its **published vectors**. None of them audited the
**record** — the version numbering, the round numbering, the per-round finding counts, the
artifact references, and the sentences in which the document says how much review it has
had.

**Why the record is different from everything else the loop has audited.** A rule is checked
against the protocol. A registry is checked against the rules that raise its entries. A
citation is checked against the section it names. But a statement about the document's own
history has **no referent inside the document** — nothing checks it, so it rots silently.
Round 21's lesson was that a registry is a document like any other. Round 27's lesson is
one level further out: **so is the review record**.

**7 findings: 1 HIGH, 4 MEDIUM, 2 LOW.** v1.17.0 closes them.

**The HIGH was two rows for one version, saying different things.** The Version History
table carried **two** `1.15.0` rows. The first was an **earlier draft** of round 25's entry,
written before the HIGH (the 95-byte published instruction block) was merged in, saying
"**3 findings (1 MEDIUM / 2 LOW)**" — and it was never removed when the completed entry was
added beside it saying "**8 findings (1 HIGH / 4 MEDIUM / 2 LOW)**". The completed entry's
count is the one the Adversary Review table and the mission both carry, so the stale row was
simply wrong; but it was **wrong in the direction that hides the round's worst finding**, and
a reader of the version history — the canonical place to ask "what happened in each round" —
would have read it.

**The MEDIUMs were the record disagreeing with itself in four places.** The table was **not
ascending**: rounds 19 and 20 **appended** their rows at the bottom instead of inserting them,
so `1.9.0` and `1.10.0` sat _after_ `1.16.0` — while the mission asserted, as a **closed**
gap, that "the version history is ascending and complete". The record said there were
**fifteen** `ocrypt:onion:v2:*` labels in §4.1's family table; the table has **fourteen**
(the fifteenth string a scan finds is the family wildcard itself). The mission's four
round-count statements were stale by one round. And the document's rounds were counted **two
ways**: the 2026-05-27 series (the `1.1.0` row's "Round 1", 35 findings "across rounds 1–4")
and the 2026-11-20-onward series in the table share the word "round", so "how many rounds
does this RFC record?" had no single answer — which is why the section now says which is
which, and why the mission's counts state their subject.

**The LOWs were a sentence that contradicted itself and an ordinal that was not true.** Round
14's narrative gave two counts for the same set of prior rounds in one sentence ("the
fourteen rounds of context behind it … because the previous thirteen rounds"), and the four
"the wire format is confirmed sound for the twenty-seventh time" ordinals were literally
false for the rounds that found wire defects — the convention was really "the Nth round in
the series", so the ordinals are dropped and the substantive claim kept.

**What the sweep found sound.** The Adversary Review rounds table is ascending and covers
rounds 2 through 27 with no gap (round 5 has two rows because it ran two lenses). Every
per-round finding count in that table agrees with the same round's Version History row and
with the mission's table, for every round from 5 to 27 — the single exception being the
stale `1.15.0` row above. Every review artifact path the RFC and the mission cite **exists
on disk**. The enum has **twenty-three** variants, the registry **eighteen** names and the
Error Handling table **26** rows, matching every count the record asserts about them.

**The lesson.** **Every document needs a lint pass over its own record** — the version
numbering ascending and unique, the counts matching what they count, and every "how much has
been done" sentence naming its subject. Until round 27, this document had none, and its
record had been wrong in seven places for up to twenty-six rounds.

### Round 28 — the neighbours' own records

Round 27 audited **this** document's record. Round 28 applies the same lens to the
**documents that describe ORR**: the neighbour RFCs and the architecture document. Round 19
amended five of them against RFC-0858 v1.9.0; **eight revisions later**, three of their
statements about ORR had gone stale — and every one of them had gone stale **because this
RFC changed**, not because the neighbour was wrong when it was written.

**3 findings: 3 MEDIUM.** v1.18.0 closes them, and **two neighbour RFCs are amended**.

**The first was an Accepted substrate asserting an exhaustiveness the subject had withdrawn.**
RFC-0853 §10 says: "RFC-0858 §4.1's family table is exhaustive, and every derivation in it
uses a label from that table and no other." RFC-0858 **v1.12.0** scoped that obligation —
five **unlabelled** `BLAKE3-256` constructions (`transport_vector_root`, the Merkle tree's
internal node, `relay_hash`, `transport_hash`, `diversity_hash`) sit outside the table — and
the correct scope is "every derivation that **carries a label** uses a label from that table
and no other". RFC-0853 is **Accepted**, and it was still claiming the withdrawn form.

**The second was two documents claiming to state §2.3's partition "exactly".** RFC-0853 §10
and RFC-0856 §11.1 both say it. RFC-0858 **v1.12.0** added a **third public fact** — the
source's **per-route message ordering**, because the `freshness_witness` is a cleartext
outer-header field — and **neither** listed it. RFC-0853's threat table's "Onion routing
de-anonymization" row did not account for it either. A relay's knowledge list that omits a
cleartext counter is a knowledge list that understates what an observer learns.

**The third was the architecture document's version pins.** Its module table and its diagram
pinned RFC-0858 at **v1.10.0** — seven revisions behind — and RFC-0850, RFC-0853 and RFC-0856
each one behind. Every one of those versions moved **because of this loop's own amendments**,
and the pins were never moved with them. The document's other columns — the file counts and
the line counts — were checked and **hold**.

**The lesson.** **A neighbour's description of the subject is a claim about the subject, and
it decays every time the subject is revised.** Round 19 fixed the neighbours against
v1.9.0; nothing re-checked them against v1.17.0. The loop's rule that "the whole repository
is the specification's surface" is not satisfied by a **one-time** sweep: a sweep is a
snapshot, and the subject moves. **What makes the difference is that the sweep is cheap when
the subject's changes are recorded** — and this RFC records them.

### Round 29 — the record's arithmetic

Round 27 found the record wrong in seven places. Round 28 found the neighbours' records
wrong in three. Round 29 turns the lens on **the numbers themselves**: every per-round
finding total, its severity breakdown, and the sub-breakdowns of a multi-lens round — each
checked against **the other** and against **the round's own artifact**, which is the only
witness that survives.

**5 findings: 3 HIGH, 2 MEDIUM.** v1.19.0 closes them.

**The numbers did not add up, and they had been wrong for a long time.** Round 6 was
recorded as "**43 findings** — wire 22 (2C/4H/7M/9L), crypto 21 (0C/5H/9M/9L): **2
CRITICAL, 9 HIGH, 16 MEDIUM, 18 LOW**". The crypto lens's own artifact opens with "**Counts:
0 CRITICAL, 5 HIGH, 9 MEDIUM, 9 LOW**" — which is **23** findings, not 21. And the RFC's
own combined breakdown, 2C + 9H + 16M + 18L, is **45**. So the record stated a total
(43) that contradicted its own breakdown (45), and a lens count (21) that contradicted its
own artifact (23). **The truth is 45**: 22 wire findings and 23 crypto findings, and the
breakdown was always right. Round 12 was the same shape: "**36 findings** — **1 CRITICAL,
12 HIGH, 19 MEDIUM, 2 LOW**", where the breakdown sums to **34** and the artifact's own
summary reads "**34 findings: 1C/12H/19M/2L**". The breakdown was right; the total was
wrong. **Both errors have been carried since v1.4.1 and v1.4.7 respectively — twenty-three
and twenty-two revisions** — and no round checked the totals against the artifacts, because
the artifacts live in a gitignored directory that the tracked record never looks at.

**The third HIGH was structural.** The narrative under §Adversarial Review carried a
**duplicated heading**: `### Round 25 — the code lens` appeared **twice, consecutively**,
the first with nothing under it. **The same defect was present for round 28 — twice — and
round 28 introduced it itself**: the round-28 closure inserted a narrative section under a
heading it had already written, and nobody looked. The defect class is **easy to
reintroduce**, which is the argument for a mechanical check rather than a careful read. And the narrative's rounds were **not in order**: rounds 3
to 18 ascend, and then the section runs 26, 27, 28, 25, 25, 24, 23, 22, 21, 20, 19 — neither
ascending nor descending, because each new round's narrative was inserted where the author
was editing. A reader arriving at "Round 24" to check a closure, and finding "Round 26"
first, learns that the section cannot be trusted as a sequence.

**The MEDIUM was round 25's own breakdown.** "**8 findings** — **1 HIGH, 4 MEDIUM, 2 LOW**"
sums to **7**. The artifact's eight findings are F1 (HIGH), F2 to F6 (MEDIUM) and F7, F8
(LOW), so the breakdown is **1 HIGH, 5 MEDIUM, 2 LOW**, and the round-25 narrative's own
phrasing — "1 HIGH, 4 MEDIUM, 2 LOW, 1 further MEDIUM" — was the same count wearing a
disguise.

**The lesson.** **A record is arithmetic, and arithmetic is checkable by machine.** Every
total in this document's review record is now consistent with its own breakdown, with the
lens sub-counts, and with the round's artifact. The check costs a script; the failures had
cost twenty-three revisions. **A summary that cannot be checked is not a summary — it is a
story**, and the story was wrong. And a second lesson, learned the hard way in this very
round: **the defect class this round was closing was reintroduced by the round before it**,
which is the strongest possible argument for making the check mechanical rather than
editorial.

### Round 30 — the mechanical check

Round 29's lesson had two halves. The first was that the record's **arithmetic** had never
been checked. The second was that the defect class round 29 had just closed was
**reintroduced by the round before it** — round 28 inserted a narrative section under a
heading it had already written, and nobody looked. A careful read does not survive
contact with the next revision. So round 30 does the only thing that does: it **makes the
check mechanical**.

**The deliverable is `scripts/lint-orr-review-record.py`.** It checks, for RFC-0858 and its
mission:

1. the **Version History** — strictly ascending, every version present exactly once, and
   the frontmatter `version:` equal to the latest row;
2. the **review rounds** — the rounds table ascending with no gap; the narrative's
   `### Round N` headings ascending, with no **duplicate heading** and no heading with an
   **empty body**;
3. the **arithmetic** — every per-round total equal to the sum of its own severity
   breakdown, in all three places the record states one;
4. the **cross-agreement** — the rounds table, the Version History and the mission's round
   table agree about every round, and a multi-lens round's sub-counts agree with their own
   sub-breakdowns.

It has no baseline, because every finding it can report is a defect an edit introduced, and
a lint that fails on arrival gets switched off. It is wired into the lint workflow as a
**gating** step, beside the two RFC lints that are already gating.

**1 finding: 1 HIGH.** v1.20.0 closes it — and the finding is the argument for the
deliverable.

**The linter's first finding was a HIGH that no amount of reading had caught.** The rounds
table's row for **round 7** read "**10 findings** — wire 10 (0C/2H/4M/4L): **0 CRITICAL,
2 HIGH, 4 MEDIUM, 4 LOW**". Round 7 ran **two** lenses: a wire lens of ten findings and a
cryptographic lens of **twenty**. The row had published **the wire lens's count as the
round's total** and left the crypto lens out of the breakdown entirely — so the row
understated the round by two thirds, and it contradicted **three** other places that all
said 30: the round-7 narrative ("**30 findings between them: 1 CRITICAL, 10 HIGH, 12
MEDIUM, 7 LOW**"), the `1.4.2` row of the Version History, and the mission's round table.
The artifacts agree with the majority: the crypto artifact holds twenty findings (1
CRITICAL, 8 HIGH, 8 MEDIUM, 3 LOW).

**Why reading missed it.** The row was internally consistent — ten findings, and a breakdown
that summed to ten — so any reader checking that one row against itself found nothing. The
error was only visible by comparing the row with the **other** three statements of the same
round. **A consistency check that only looks at one place at a time cannot find a
disagreement between places.** That is what the linter does, and it did it in seconds.

**The linter was mutation-tested before it was trusted**, because a check that cannot
fail is not a check: a duplicated version row, a duplicated narrative heading, a rounds-table
total changed without its breakdown, and a mission total changed without its breakdown were
each planted, each caught with a precise message, and each reverted. **The lesson.**
**The record's invariants belong in a script, not in a reviewer's head.**
Rounds 27, 28 and 29 found ten defects in the record by reading. Round 30 found the
eleventh in seconds, and then made the eleventh class unrepeatable — for the record's
arithmetic, its ordering and its uniqueness. That is the difference between a review that
finds defects and a review that **stops** them coming back.

### Threat coverage

The "Verification" column below states what exists today. "Specified" means the requirement
exists in this RFC (v1.4.5) and no test exercises it yet; "Not implemented" means there is
neither a requirement nor a test.

| Threat                       | Impact   | Mitigation                                                                                                                                                                                                                                                                                                                                                              | Verification (as of v1.8.0)                                                                                          |
| ---------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Global passive adversary     | Critical | **Stated, not mitigated.** A global passive adversary sees every envelope and every route id; §Threat Model says ORR does not protect against it. **Cover traffic does not hide the presence of real traffic under this RFC**: it is a rate with no timing model and no volume equality (§6.3, G4). It hides neither the presence nor the structure of the real traffic | Specified; no test exists                                                                                            |
| Entry relay compromise       | High     | Does not know destination                                                                                                                                                                                                                                                                                                                                               | Specified in §3.2 Decryption at Each Relay; no test exists                                                           |
| Exit relay compromise        | High     | Does not learn the payload's **contents**, but **can substitute the payload** — the destination layer carries no source authentication, so the exit can mint a layer the destination accepts (§3.3, the destination layer's limits)                                                                                                                                     | Specified (destination layer); **not implemented**                                                                   |
| Route poisoning              | High     | DRS determinism + the destination's own policy                                                                                                                                                                                                                                                                                                                          | Specified in §2.6 Route Commitment and §8; **not implemented**; the commitment is a consistency check, not a defence |
| Cover traffic fingerprinting | Medium   | Indistinguishable format                                                                                                                                                                                                                                                                                                                                                | Not implemented                                                                                                      |
| Timing correlation           | High     | **Stated, not mitigated.** Cover traffic is a **rate** (§6.2) and this protocol has **no jitter and no timing model** (§6.3), so a timing correlation is not mitigated                                                                                                                                                                                                  | Not implemented                                                                                                      |
| Sybil relay majority         | Critical | Trust scoring + diversity                                                                                                                                                                                                                                                                                                                                               | Not implemented                                                                                                      |
| Replay of old routes         | High     | Source-side `message_id` uniqueness + the relay's replay window                                                                                                                                                                                                                                                                                                         | Specified in §10.1 and §10.2; **not implemented**                                                                    |
| MAC forgery                  | Critical | BLAKE3-keyed MAC under a separated key                                                                                                                                                                                                                                                                                                                                  | Specified in §3.1 step 2k and §4.1; **not implemented**                                                              |
| Forward secrecy violation    | High     | **Stated, not mitigated.** The protocol has no forward secrecy against a relay's key compromise, so there is no invariant to violate: §3.3 Key Freshness states the property the construction does and does not have, and §Future Work F9 records the remedy                                                                                                            | Specified in §3.3 Key Freshness; **not implemented**                                                                 |
| Nonce reuse across purposes  | Critical | One nonce per purpose, distinct info strings                                                                                                                                                                                                                                                                                                                            | Specified in §4.2 Nonce Construction; **not implemented**                                                            |
| Nonce reuse across messages  | Critical | Durable per-route `message_id` counter                                                                                                                                                                                                                                                                                                                                  | Specified in §10.1; **not implemented**                                                                              |
| Small-order shared secret    | High     | All-zero shared-secret rejection                                                                                                                                                                                                                                                                                                                                        | Specified in §3.1, §3.2, §3.3; **not implemented**                                                                   |
| Envelope tampering           | Medium   | AEAD integrity, hop MAC, header cross-checks                                                                                                                                                                                                                                                                                                                            | Specified; a tampered header is denial of service, not forgery                                                       |

### Round 31 — the mission's own rules

Round 30 made the **review record** mechanical. Round 31 turns the lens on the other half
of the specification's surface: **the mission** — the document an implementer actually
works from, and the one that carries the rules the RFC gained in rounds 20 to 30.

**4 findings: 2 HIGH, 2 MEDIUM.** v1.21.0 closes them, and the mission is amended.

**The first HIGH was a registry that is one name short, and it is the registry that
forbids inventing names.** The mission's round-22 addendum states the reason-name
registry's **exhaustive set** as **seventeen names** — and **lists them**. The list omits
`destination_decryption_failure`, which round 23 added when it gave the destination
layer's own AEAD open a name. The same mission says **eighteen** elsewhere. So the
mission carried **two contradictory statements of an exhaustive set**, and the one written
as a list was the wrong one — an implementer working from it would have implemented
seventeen names and exposed **no** reason name for the destination layer's AEAD failure,
which is one of the three AEAD opens the protocol has.

**The second HIGH was a name the RFC deleted, still being taught.** The mission's round-21
addendum lists the registry's exceptions to the snake_case rule and includes
**`version_unsupported_source`** among them. RFC-0858 **v1.12.0 deleted that name** —
"no rule in the RFC raised it, and a name with no rule behind it is one an operator will
see on a dashboard and cannot explain". The mission was therefore instructing an
implementer to expose a reason name that must **never** appear.

**The MEDIUMs were the same failures the neighbours had.** The mission said "**the KDF
family table is exhaustive** (§4.1)" — the claim RFC-0858 v1.12.0 scoped to the **labelled**
derivations, because five **unlabelled** `BLAKE3-256` constructions sit outside the table.
That is round 28's finding in RFC-0853, verbatim, in a document round 28 did not read. And
the mission stated the registry's count in **five places with four different values**
(fourteen, seventeen, seventeen, eighteen, eighteen) and the enum's count in **two places
with two values** (twenty-two, twenty-three), with nothing saying which was current.

**The fix is a single authoritative statement.** The mission's addenda are organised **by
round**, so each states the counts that were true **at that round** — which is right as
history and wrong as a rule. The mission now states the registry's eighteen names, the
enum's twenty-three variants, the family table's fourteen labels, the Error Handling
table's twenty-six rows and the vector suite's thirteen vectors **in one place**, marked as
governing, with the earlier counts explicitly marked as history. **A mission's counts are
rules, not history.**

### Round 32 — the archived record

Round 31 audited the **mission** — the document an implementer works from. Round 32 turns
the lens on the two **archived** ORR missions: the records of the work that built the code.
They are the oldest ORR documents in the repository, they were written against RFC-0858
**v1.2.0**, and nobody had read them in twenty-one review rounds.

**8 findings: 2 HIGH, 4 MEDIUM, 2 LOW.** v1.22.0 closes them, and both missions are
**amended** — with a correction block that leaves the original text as the record and states
what is no longer true.

**The HIGHs are the two claims that assert security properties this protocol does not
have.** Mission 0858's acceptance criteria still read "**Forward secrecy via ephemeral
X25519 keys per session**". This protocol has **no forward secrecy against a relay's key
compromise**: the hop agreement is **ephemeral-static** — the source contributes a fresh
ephemeral per message, the relay contributes its **static** long-term key — so a relay's
static key compromise exposes that relay's **past and future** hop layers (§3.3, §What This
Protocol Does Not Do item 1). The identical claim was withdrawn from **RFC-0853** in v1.2.0.
And the same mission's KDF criterion still names the **`v1` domains** — `"ocrypt:onion:v1"`
— which §4.1 **forbids by name**, with an info string that has **no `message_id`**, so
every implementation that followed it derived keys no other implementation would derive.

The second HIGH is the Implementation Note "**Each relay knows ONLY: previous hop, next
hop, local relay instructions**", which is false in **both** directions: a relay does **not**
learn the previous hop's gateway id (§2.7.2's hop record has no previous-hop field — the
correction round 20 made), and it **does** observe the source's per-route message ordering
through the cleartext `freshness_witness` (the public fact round 22 added).

**The MEDIUMs and LOWs are the rest.** "Cover traffic … **indistinguishable from real
traffic**" — the cover traffic is a rate with no timing model, off by default, and it does
not resist traffic analysis (§6.2, §6.3, §What This Protocol Does Not Do item 3). A replay
protection described as "`(route_id, sequence, logical_timestamp)` in DOT envelope
authenticated data" — which is not this protocol's replay protection at all (§10.1's keyed
`message_id`, the `freshness_witness`, the relay's high-water mark and the destination's
duplicate set). "`OrrError` enum with **all** error variants (per RFC §2.4)" — ticked, when
the shipped enum carries **ten** of §2.4's **twenty-three**. And mission 0858a's note
"**Route rotation prevents long-term traffic analysis**" — a security claim this protocol
does not make, and one its own §Security Considerations contradicts attack by attack.

**The lesson.** **An archived record is still a record, and a record that asserts a security
property the protocol does not have is a live hazard.** The archive is where people look
when they ask "what did we build?" — and it answered with a forward-secrecy guarantee that
does not exist. The amendment does not rewrite history: it keeps the original text and says
what is no longer true, with citations. **That is the only honest way to correct a record
you did not write.**

### Round 33 — the developer-facing record

Round 32 audited the **archive**. Round 33 audits the document a **developer** reads before
touching the code — the networking implementation guide — and follows the one thread it
found into this RFC's own **cost model**.

**3 findings: 1 HIGH, 2 MEDIUM.** v1.23.0 closes them.

**The HIGH was this RFC contradicting itself about its own defaults.** §Economic
Analysis's Cost Model said:

```text
onion_relay_cost = base_relay_cost * hop_count * (1 + cover_traffic_ratio)
```

"Where `cover_traffic_ratio` is the percentage of decoy traffic (**default 20%**)."

Three separate things are wrong with that sentence. The **name** is not the protocol's —
§6.2's constant is **`COVER_RATIO`**, and `cover_traffic_ratio` is defined nowhere in this
RFC. The **unit** is wrong: the protocol's ratio is in **basis points** (10000 = 1.0×), not
percent. And the **default** is wrong in the way that matters: §6.2 says `COVER_RATIO`'s
default is **0**, and the table in §Operational Requirements says the same for both knobs, and
§Summary says the cover traffic is "**off by default**: both cover knobs default to 0 … so
a default deployment emits **no** cover traffic at all". A cost model that says the default
is 20% does not merely misprice — it tells an operator that a fifth of the traffic is
decoy, and the configuration that follows it **turns cover traffic on** in a protocol whose
normative text says it is off.

**The MEDIUMs were the guide's picture of the code.** The developer guide's module tree
lists the ORR module as `mod.rs`, `route.rs`, **`construction.rs`**, **`peeling.rs`**,
`cover_traffic.rs` and `error.rs`. **Two of those files do not exist**, in the tree or in
this RFC's §Key Files to Modify — the construction and the peeling are both in
`orr/onion.rs`, as they have been since the module was written — and three files that do
exist are **missing** from the tree: `onion.rs`, `session.rs` and `types.rs`. It also puts
`OnionHop` in `route.rs`, where it has never lived: it is in `types.rs`. A developer
following the guide looks for files that are not there.

And the guide's config example set `orr: cover_traffic_ratio: 0.20` — the cost model's
wrong default, propagated into an operational configuration.

**The lesson.** **A cost model is a specification of the deployment's shape, and it goes
stale when the protocol's defaults move.** The cover traffic's default was settled at 0 in
v1.4.6 and restated in the operational table and the summary; the cost model was written
against an earlier shape and never revisited, and nothing in the document connects the
economics to the normative defaults — so the two never met. **The fix is the connection**:
the cost model now names the protocol's own constant, in its own unit, with its own
default.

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
onion_relay_cost = base_relay_cost * hop_count * (1 + COVER_RATIO / 10000)
```

Where `COVER_RATIO` is the protocol's **own** constant (§6.2), in **basis points**
(10000 = 1.0×), and its **default is 0** — the cover traffic is **off by default** (§6.2,
§Operational Requirements, §Summary), so the default deployment pays for none of it. A
deployment that configures a ratio pays for it in this term; that is a **deployment**
parameter, not a protocol default. (Corrected in v1.23.0: this said `cover_traffic_ratio`, a
name the protocol does not define, in percent, with a **default of 20%** — which
contradicted §6.2, §Operational Requirements and §Summary, all of which state that both cover
knobs **default to 0** and that a default deployment emits **no** cover traffic at all. The
name was also the wrong unit: the protocol's ratio is in basis points, not percent.)

## Proof-of-Relay Integration

**Where the proof lives (stated in v1.4.8, corrected in v1.9.0).** The proof is **outside the
onion**, and the onion's layers are unaffected by it. An implementation MUST NOT insert a proof
into a layer's plaintext.

**The slot is named precisely, because RFC-0850's envelope has no proof field of its own.**
RFC-0850's `DeterministicEnvelope` is a fixed **282-byte** structure whose fields are
`version`, `network_id`, `message_type`, `envelope_id`, `mission_id`, `source_peer`,
`origin_gateway`, `logical_timestamp`, `ttl_hops`, `payload_hash`, `route_trace_root`,
`flags` and `signature` — there is **no** proof field and no authenticated-data region beyond
the signature. RFC-0860 §10 puts proof **commitments** in the **GDP advertisement** (RFC-0851),
not in the carrier envelope. So the honest statement of the integration point is:

- The **proof commitments** travel in the **GDP advertisement** (RFC-0860 §10, RFC-0851) — that
  slot **exists**.
- The **`RelayForwardProof` itself** has **no slot** in RFC-0850's envelope as it stands, and
  **this RFC does not add one**: adding a field would change the 282-byte envelope that every
  size calculation in the stack depends on. RFC-0850 v1.5.0 defines **no proof field, no
  proof type code and no proof framing**: the transport frame is `[u32 frame_len][u16
type][envelope_bytes]` (RFC-0850 §8.7.2), the control stream's type codes are an enum with
  no proof variant (RFC-0850 §8.7.2), and the onion occupies the **whole** payload
  (RFC-0850 §8.7.3), which forecloses appending a proof to it. **A proof-carrying deployment
  MUST define the out-of-band channel in the deploying protocol**, and MUST NOT extend the
  carrier envelope or the transport frame without a corresponding amendment to RFC-0850. (The
  proof **commitments** in the GDP advertisement are unaffected: that slot exists.)

v1.4.7 said the proofs "are attached as the innermost authenticated data in each onion layer",
which cannot be true as written: §2.7.5 pins every layer's plaintext to a fixed structure and
a fixed size, and §3.2's length floors are computed from those sizes. A `RelayForwardProof`
of unbounded size inside a layer would make the layer's size unbounded, would make the
518-byte floor wrong, and would make the onion's header and layer sizes unparseable. Relay
proof generation and verification follow RFC-0860 **§3.1** (the forwarding proof) and **§5**
(recursive proof aggregation). (v1.4.3 cited "RFC-0860 Section 6", which is that RFC's Trust
Registry.) Detailed specification of the `RelayForwardProof` struct and its integration with
onion envelopes is defined in RFC-0860.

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

### v1.12.0 is not a wire change, and every drop in §3.2 has a name

**Added in v1.12.0.** v1.12.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 22 read the registry as a document.** It found that **four of §3.2's sixteen steps
discarded an envelope without naming a variant or a reason name**, that a fifth registry name
was raised by **no rule in the document**, and that the `freshness_witness`'s leakage — which
is more precise than the keyed `message_id`'s — was **named by no leakage account at all**.

**What an implementation must follow (v1.12.0).**

- **Every drop in §3.2 names its variant and its reason name at the step that raises it.**
  Four variants are new:
  `GatewayIdMismatch { hop_index }` (reason `gateway_id_mismatch`), `InstructionDecryptionFailed
{ hop_index }` (reason `instruction_decryption_failure`), `InvalidInstructionBlock
{ hop_index }` (reason `invalid_instruction_block`) and `TransportVectorMismatch
{ hop_index }` (reason `transport_vector_mismatch`). The instruction block's AEAD failure is
  a **distinct** condition from the payload blob's `decryption_failure` — the two are
  distinguished by their AAD's purpose byte, `0x01` against `0x00` — and the transport
  vector's mismatch is a **distinct** condition from `commitment_failure`, which compares the
  hop **leaf** against the **header's** root.
- **The registry has seventeen names.** `version_unsupported_source` is **deleted**: no rule
  raised it. The names are `unsupported_version`, `oversize`, `malformed_envelope`,
  `invalid_hop_index`, `replay`, `invalid_shared_secret`, `mac_failure`, `commitment_failure`,
  `decryption_failure`, `descriptor_failure`, `message_id_collision`, `counter_rewind`,
  `high_water_state_lost`, `gateway_id_mismatch`, `instruction_decryption_failure`,
  `invalid_instruction_block` and `transport_vector_mismatch`.
- **`high_water_state_lost` is not counted on `orr_drop_total`.** A relay that loses its
  high-water store has discarded no envelope; it reports the loss on its own counter,
  `orr_high_water_state_lost_total`.
- **The replay window's eviction predicate is exact.** An entry whose witness is `e` becomes
  evictable on age grounds once the route's mark `m` satisfies `m >= e + ORR_REPLAY_WINDOW` —
  the mark has advanced **at least** the window, not more than it.
- **§4.1's family-table obligation is scoped to the labelled derivations.** Five unlabelled
  `BLAKE3-256` constructions — the `transport_vector_root`, the Merkle tree's internal node,
  and the `relay_hash`, `transport_hash` and `diversity_hash` — are **not** in the family and
  are **not** covered by it.
- **The `freshness_witness` leaks a route's message ordering.** It is the source's per-route
  counter and it is in the cleartext, so an observer sees the **order and the spacing** of a
  route's messages, which the keyed `message_id` does not. It is on the wire because §10.2's
  replay defence depends on it, and this revision does not mitigate it.

### v1.13.0 is not a wire change, and every AEAD open's failure has a name

**Added in v1.13.0.** v1.13.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 23 checked the registry's citations, not just its names.** Round 22 had closed every
drop that was **written as a drop**. Round 23 checked each registry row's **"Where" cell
against the step it names**, and found two steps that did not contain what the registry said
they contained: the payload blob's AEAD open and the destination layer's AEAD open — **the
two AEAD opens whose failures were never written as drops at all.**

**What an implementation must follow (v1.13.0).**

- **§3.2 step 14 names its failure.** If the payload blob's AEAD does not open, the relay
  MUST drop the envelope with `DecryptionFailed { hop_index }` and the reason name
  `decryption_failure`.
- **The destination's AEAD failure has a name.** If the destination layer's AEAD does not
  open, the destination MUST reject the envelope with
  `DestinationDecryptionFailed { route_id }` and the reason name
  `destination_decryption_failure`. **This is the third AEAD**: the payload blob's purpose
  byte is `0x00`, the instruction block's is `0x01` and the destination layer's is `0x02`, and
  the destination's is the only one a **destination** performs.
- **The registry has eighteen names.** `destination_decryption_failure` is the eighteenth.
  The seventeen from v1.12.0 are unchanged, including the deletion of
  `version_unsupported_source`.
- **`OrrError` has twenty-three variants**, and the exception table has **seven** rows — the
  seven registry names that are not the `snake_case` of their variant.
- **The actor tally is eleven relay-only, two relay-and-destination, one all-three, two
  source-only and two destination-only** (`descriptor_failure` and
  `destination_decryption_failure`).

### v1.14.0 is not a wire change, and the Error Handling table agrees with the registry

**Added in v1.14.0.** v1.14.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 24 audited every registry in the document, and the Error Handling table against the
registry and against §2.4.** It found one row that named its variant but not its reason name,
and one registry row whose actor did not match the table's.

**What an implementation must follow (v1.14.0).**

- **The Error Handling table's `InvalidHopIndex` rows both carry the reason name
  `invalid_hop_index`.** The first row is the **relay's own hop index** not below the header's
  `hop_count` (§3.2 step 5) and the second is the **header's `hop_count`** outside 2 to 8
  (§3.2 step 4). §2.4 names both as the two ways the same variant is raised.
- **The `oversize` name is raised by a relay and by a source.** A relay drops a received
  envelope whose measured size exceeds the carrier's ceiling (§3.2 step 4); a source refuses
  to construct an envelope that exceeds `MAX_PLAINTEXT` (§2.7.7), so on the source side
  nothing is emitted and nothing is counted on `orr_drop_total`.
- **The actor tally is ten relay-only, two relay-and-destination, one relay-and-source, one
  all-three, two source-only and two destination-only** — eighteen names.
- **The registry has eighteen names**, `OrrError` has **twenty-three** variants, and the
  exception table has **seven** rows. All three are unchanged from v1.13.0.

### v1.15.0 is not a wire change, and the RFC's statements about the code are current

**Added in v1.15.0.** v1.15.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 25 checked every claim this RFC makes about the shipped code.** The code is in the
state the RFC says it is in; the RFC's statement of **how much work remains** was not, and
**one published test vector was wrong**.

**What an implementation must follow (v1.15.0).**

- **The code's `OrrError` lacks thirteen of §2.4's twenty-three variants**, not five: the
  two from v1.3.0 (`UnsupportedProtocolVersion`, `MessageIdCollision`), the six from v1.4.7
  (`Oversize`, `MalformedEnvelope`, `CommitmentFailure`, `InvalidSharedSecret`,
  `DescriptorFailure`, `HighWaterStateLost`), the four from v1.12.0 (`GatewayIdMismatch`,
  `InstructionDecryptionFailed`, `InvalidInstructionBlock`, `TransportVectorMismatch`) and the
  one from v1.13.0 (`DestinationDecryptionFailed`). An implementation MUST add all thirteen.
- **The AEAD and the X25519 agreements are Class B.** The §RFC-0008 Execution Class Mapping
  table's "Encryption/decryption" row said **Class A**, contradicting §4.1. The protocol is
  **Class A for its decisions and Class B for its cryptography**, and an implementation MUST
  classify it that way.
- **The shipped code's execution-class table is not reconciled.** `ORR_EXECUTION_CLASS_TABLE`
  in `crates/octo-network/src/orr/cover_traffic.rs` maps "Onion construction" to **Class C**,
  where route construction is **Class A**, and it maps "Cover traffic generation" to **Class
  C**, where this RFC classifies the cover **rate** as Class C and states that there is no
  cover-traffic timing model to classify.
- **Vector 2c's published instruction block is 96 bytes.** The published value was **95**,
  with one `d2` byte pair missing from its `domain_id`, so every field after it was shifted.
  It now parses as the layout of §2.7.3 — `next_gateway` 32, `transport_type` 2,
  `domain_id` 32, `priority` 2, `bandwidth_class` 1, `censorship_score` 1, `reserved` 26 —
  and the suite's claim that every published value reproduces from the text holds again.
- **The `ocrypt:onion:v2:*` family exists nowhere in the tree.** The derivation has to be
  **written**, not found: the module this RFC previously pointed at,
  `crates/octo-network/src/ocrypt/onion.rs`, is the dead parallel implementation using the
  forbidden `"ocrypt:onion:v1"` domains, which §Key Files to Modify orders deleted.
- **The shipped hop MAC does cover the payload blob** — what it omits is the blob's **4-byte
  length prefix**, which §3.1 step 2k binds.
- **The shipped code performs no transport-vector-root check.** `peel_layer` parses the
  transport vector out of the instruction block and never compares it against the relay's
  own hop record.

### v1.23.0 is not a wire change, and the cost model is connected to the defaults

**Added in v1.23.0.** v1.23.0 changed **one economic formula**, one developer guide, and this
RFC's review record. The wire version stays `0x0105` and **no migration entry is required**;
every published byte is unchanged.

**What an implementation must follow (v1.23.0).**

- **Nothing changes for an implementation of ORR's protocol.** v1.23.0 corrects a **cost
  model** and a **guide**.
- **The cost model in §Economic Analysis now names the protocol's own constant** — `COVER_RATIO`
  (§6.2), in **basis points** — and states its **default of 0**. The cover traffic is off
  by default, and a deployment that configures a ratio pays for it in the cost term.
- **The developer guide's ORR module tree now matches the tree** and §Key Files to Modify,
  and its config example no longer switches cover traffic on.

### v1.22.0 is not a wire change, and the archived record is corrected

**Added in v1.22.0.** v1.22.0 changed **two archived mission records** and this RFC's review
record. The wire version stays `0x0105` and **no migration entry is required**; every
published byte is unchanged.

**What an implementation must follow (v1.22.0).**

- **Nothing changes for an implementation of ORR.** v1.22.0 corrects what the **record of
  the past work** says about the protocol.
- **The two archived ORR missions carry correction blocks.** The original text is left as
  it was written — it is the record of that work — and the blocks state what is no longer
  true against RFC-0858 v1.22.0.
- **Two claims are withdrawn outright**: that the protocol provides **forward secrecy**
  against a relay's key compromise, and that **route rotation prevents long-term traffic
  analysis**. Neither is a property this protocol has.

### v1.21.0 is not a wire change, and the mission's counts are stated once

**Added in v1.21.0.** v1.21.0 changed **the mission's** statement of the rules, and this
RFC's review record. The wire version stays `0x0105` and **no migration entry is
required**; every published byte is unchanged.

**What an implementation must follow (v1.21.0).**

- **Nothing changes for an implementation of ORR.** v1.21.0 corrects the _mission's_
  statement of the rules.
- **The mission now states the registry, the enum, the family table, the Error Handling
  table and the vector suite once**, and the statement governs where an addendum states a
  different count — the addenda's counts are history, marked as such.
- **`version_unsupported_source` is not a reason name**, and no implementation may expose
  it.

### v1.20.0 is not a wire change, and the record's invariants are now a script

**Added in v1.20.0.** v1.20.0 changed **the document's own record** in this RFC and in the
mission, and added **one script**. The wire version stays `0x0105` and **no migration entry
is required**; every published byte is unchanged.

**What an implementation must follow (v1.20.0).**

- **Nothing changes for an implementation.** v1.20.0 corrects the _record_ of the review.
- **`scripts/lint-orr-review-record.py` is a gating check.** It verifies the record's
  arithmetic, its ordering and its uniqueness, and it compares the three places the record
  states each round against each other. An edit that breaks any of them fails the lint
  rather than waiting for the next review to notice.
- **Round 7's row in the rounds table now states 30 findings**, with both lenses named.

### v1.19.0 is not a wire change, and the record's arithmetic is made to add up

**Added in v1.19.0.** v1.19.0 changed **the document's own record** in this RFC and in the
mission. The wire version stays `0x0105` and **no migration entry is required**; every
published byte is unchanged.

**What an implementation must follow (v1.19.0).**

- **Nothing changes for an implementation.** v1.19.0 corrects the _record_ of the review.
- **Every per-round total in §Adversarial Review, §Version History and the mission now
  agrees** with its own severity breakdown, with the lens sub-counts, and with the round's
  own artifact. Round 6 is **45** findings (22 wire, 23 crypto), round 12 is **34**, and
  round 25's breakdown is **1 HIGH / 5 MEDIUM / 2 LOW**.
- **The narrative under §Adversarial Review reads in round order**, and the duplicated
  `### Round 25 — the code lens` heading is gone.

### v1.18.0 is not a wire change, and the neighbours' records are re-synchronised

**Added in v1.18.0.** v1.18.0 changed **rules and prose** in this RFC, and **amended two
neighbour RFCs**. The wire version stays `0x0105` and **no migration entry is required**;
every published byte is unchanged.

**What an implementation must follow (v1.18.0).**

- **Nothing changes for an implementation of ORR.** v1.18.0 corrects the _descriptions_ of
  ORR in other documents.
- **RFC-0853 is amended to v1.4.0**: its §10 now scopes RFC-0858 §4.1's family-table
  obligation to the **labelled** derivations, completes the public-facts list with the
  source's per-route message ordering, and accounts for that ordering in its de-anonymization
  threat row. No derivation, label, key, nonce, byte count or wire format changed.
- **RFC-0856 is amended to v1.3.0**: its §11.1 relay-knowledge list names the
  `freshness_witness` and no longer claims to state §2.3's partition "exactly". No DRS
  scoring, weighting or selection rule changed.

### v1.17.0 is not a wire change, and the document's own record is corrected

**Added in v1.17.0.** v1.17.0 changed **the document's own record** in this RFC only. The
wire version stays `0x0105` and **no migration entry is required**; every published byte is
unchanged.

**What an implementation must follow (v1.17.0).**

- **Nothing changes for an implementation.** v1.17.0 corrects the RFC's Version History
  table, its round numbering, and its counts — the record of the review, not the protocol.
- **The Version History table is strictly ascending and every version appears once.** The
  duplicate `1.15.0` row is deleted and the `1.9.0` and `1.10.0` rows are moved into
  place.
- **The Adversary Review table records rounds 2 through 27 of the 2026-11-20-onward
  series.** The 2026-05-27 series is recorded in the `1.1.0` Version History row and counts
  as one round; a count of this document's rounds must state which set it means.
- **§4.1's family table has fourteen labels**, not fifteen.

### v1.16.0 is not a wire change, and the suite's coverage claim is scoped

**Added in v1.16.0.** v1.16.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 26 re-derived every published value from the text alone.** Every value reproduces.

**What an implementation must follow (v1.16.0).**

- **The vector suite is reproducible from the text alone**, and the claim is now **scoped**:
  every published value re-derives, including the three instruction blocks (decrypted from
  the published `encrypted_next_hop` fields), the destination layer (decrypted), the route
  commitment, the Merkle tree and all three inclusion paths, all three session keys with
  their nonces and MAC keys, the keyed hop MAC, both replay keys, the diversity digest in
  both widths, and all nine cells of Vector 13's carrier table.
- **Vector 2c's instruction block is 96 bytes.** The published value was **95**, with one `d2`
  byte pair missing from its `domain_id`, for at least three revisions. The **ciphertext was
  always right** — hop 1's published `encrypted_next_hop` decrypts to exactly the corrected
  value — so the published plaintext was a transcription typo.

### v1.11.0 is not a wire change, and the reason-name registry is made coherent

**Added in v1.11.0.** v1.11.0 changed **rules and prose** in this RFC only. The wire version
stays `0x0105` and **no migration entry is required**; every published byte is unchanged.

**Round 21 re-verified round 20's fifteen closures and then read the document independently.**
All fifteen held. The fresh-eyes pass then found **two HIGHs in the reason-name registry**, and
the lesson is the one the loop has been teaching for twenty rounds: **a registry is a document
like any other, and it has to be read as carefully as the prose that depends on it.**

**What an implementation must follow (v1.11.0).**

- **The reason-name registry governs, and it now has fourteen names.** A reason name is
  _usually_ the §2.4 variant's name in `snake_case`, but six are not, and the registry's name
  is the one that governs in every case: `unsupported_version` and `version_unsupported_source`
  (both `UnsupportedProtocolVersion`), `replay` (`ReplayDetected`), `mac_failure`
  (`MacVerificationFailed`), `decryption_failure` (`DecryptionFailed`) and `counter_rewind`
  (`MessageIdCollision`, the source-side counter condition). The registry enumerates each
  exception with its variant.
- **`high_water_state_lost` is a reason name.** §2.4 and §Operational Requirements both
  require the high-water store's loss to be counted and exposed as a distinct signal; until
  v1.11.0 there was no name to expose it under, and the registry forbids inventing one. The
  registry now has **fourteen** names.
- **The cover traffic's emitter is the source**, not a gateway (§6.2).
- **The destination receives the whole 172-byte outer header** and uses **five** of its
  values — `route_id`, `message_id`, `dest_ephemeral_public`, `layered_route_root` and
  `hop_count` (§2.7.4).
- **§3.2 step 4 names the bound and the variant**: a relay's `hop_count` must be **2 to 8
  inclusive**, and an envelope outside that range is dropped with
  `InvalidHopIndex { index: hop_count, max: 8 }` and the reason name `invalid_hop_index`. A
  carrier-ceiling breach is a different condition, dropped as `oversize`.
- **Five carriers are excluded from onion routes at every permitted hop count** — **Twitter**
  (~206 bytes), **Bluesky** (~221), **BLE** (244), **LoRa** (256) and **IRC** (512) — all
  below the 1342-byte threshold at `H = 2` (§2.7.7).

### v1.10.0 is not a wire change, and the round-19 closures are made to propagate

**Added in v1.10.0.** v1.10.0 changed **rules and prose** in this RFC and in the documents
round 19 amended. The wire version stays `0x0105` and **no migration entry is required**; every
published byte is unchanged.

**Round 20 was the closure-verification lens.** It asked one question of every one of round
19's 35 closures: _is this actually closed?_ The answer was **no, in fifteen places**, and the
shape was uniform — **a closure written in one section and left standing elsewhere**. Two of
the fifteen were not merely incomplete but **newly wrong**: round 19's Proof-of-Relay closure
replaced a slot RFC-0850 does not have with another slot RFC-0850 does not have, and the
architecture document's replacement struct was presented in **wire order** under the name
`OnionHop`, dropping the warning the same round was written to preserve.

**The most consequential finding was older than round 19.** Round 18's §2.3 closure — the
HIGH finding that a relay learns the previous hop's gateway id, which §2.7.2 denies — was
**recorded but never applied**. §2.3 was byte-identical in v1.7.0, v1.8.0 and v1.9.0: the
sentence stayed, the six table cells stayed, and only the round record said they were
corrected. Round 19 then amended three neighbours to state the **opposite** of what §2.3
said, which is how the contradiction became visible. §2.3 is now corrected in this revision,
and the three neighbours agree with it.

**What an implementation must follow (v1.10.0).**

- **§2.3's relay-knowledge partition is corrected.** A relay does **not** learn the previous
  hop's gateway id: §2.7.2's hop record carries **no previous-hop field**, and §3.1's
  layering means a relay at hop `i` receives `record[i]` and, after peeling, `record[i+1]` —
  it never sees `record[i-1]`. What a relay observes of the hop before it is the **transport
  peer address** it was handed the envelope by. The privacy conclusion is unchanged and in
  fact **stronger** without the false premise. This applies to §2.3's table, §3.2's
  per-hop-knowledge table and §Roles and Authorities.
- **§What This Protocol Does Not Do item 8 now matches §Proof-of-Relay Integration.** The
  proof is in **neither** the onion's layers **nor** the carrier envelope: RFC-0850's envelope
  has no proof field and this RFC does not add one. A proof-carrying deployment must define
  its own out-of-band channel.
- **§4.1's conformance obligation on RFC-0853 is closed.** RFC-0853 v1.3.0 carries the
  extract-and-expand construction and the `v2` domains; the obligation no longer says the
  divergence is open.
- **§2.7.7 now covers RFC-0850's platform table as well as §8.5.** **Twitter (~206 bytes)**,
  **Bluesky (~221)**, **BLE (244)**, **LoRa (256)** and **IRC (512)** are all below the
  1342-byte threshold at every permitted hop count and are therefore **excluded from onion
  routes**; **UDP's 65535-byte ceiling** is one byte below Matrix's, so Matrix remains the
  largest finite byte ceiling and the published `MAX_PLAINTEXT` figures are unchanged; and a
  ceiling RFC-0850 states in **characters** is not a byte ceiling and is not used by this
  RFC's bound.

### v1.9.0 is not a wire change, and five neighbouring RFCs are amended to match it

**Added in v1.9.0.** v1.9.0 changed **rules and prose** in this RFC, and **amended five other
documents** so that they describe ORR as it now stands. The wire version stays `0x0105` and
**no migration entry is required**; every published byte is unchanged.

**No envelope field, byte count, size, platform identifier or protocol version changed in any
of the amended documents.** The amendments correct _descriptions_ of ORR, and one primitive
definition.

| Document           | Version | What changed                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------ | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0853 (OCrypt)  | 1.2.0   | §1.1's `HKDF-BLAKE3` is now the **extract-and-expand** construction (it was RFC 5869's HKDF over HMAC-BLAKE3, which RFC-0858 §4.1 forbids substituting); §10's derivation uses the **v2** labels and the **`message_id`**; the layer order names the destination layer; the relay-knowledge sentence matches §2.3; the **forward-secrecy claim is withdrawn**; the threat table's two ORR rows no longer credit cover traffic |
| RFC-0850 (DOT)     | 1.4.0   | §8.7.3's onion-hop frame is **withdrawn** — the onion is carried verbatim as the carrier payload, one carrier envelope per ORR message; §7.3's `RouteCommitment` is marked a different object from RFC-0858 §2.6's; the overlay layer's forward-secrecy column records per-message ephemerals                                                                                                                                 |
| RFC-0856 (DRS)     | 1.1.0   | §11.1's knowledge list states §2.3's partition and says the **route length is public**; §11.3 no longer calls the onion encryption probabilistic; §4.2's `route_id` is marked a different object                                                                                                                                                                                                                              |
| RFC-0860 (PoRelay) | 1.2.0   | The privacy table's traffic-analysis row no longer credits ORR's cover traffic as a mitigation                                                                                                                                                                                                                                                                                                                                |
| RFC-0855 (MON)     | 1.1.0   | §18.1's future-concealment list no longer offers cover traffic as a way to hide traffic volume                                                                                                                                                                                                                                                                                                                                |

What v1.9.0 changes **in this RFC**:

- **§Proof-of-Relay Integration names the slot that exists.** The proof **commitments** travel
  in the **GDP advertisement** (RFC-0860 §10, RFC-0851). The `RelayForwardProof` itself has
  **no slot** in RFC-0850's 282-byte `DeterministicEnvelope`, which has no proof field, and
  **this RFC does not add one** — an implementation MUST carry it outside the carrier
  envelope until RFC-0850 defines a field.
- **§2.7.7 cites both of RFC-0850's ceiling tables**, and says which one this RFC uses where
  they disagree (BLE: 244 bytes in §8.5, 512 in the platform table).
- **§2.7.1's length rule names the transport framing**, not a length field inside RFC-0850's
  envelope — the envelope has none.
- **§9's rotation rule says the route commitment is recomputed**, not re-published: it travels
  nowhere and no peer recomputes it.
- **The RFC-0008 execution-class table** classifies the cover **rate** (a configured value)
  rather than a cover-traffic timing that does not exist, and justifies transport selection by
  determinism rather than by "configurable timeouts".
- **§Dependencies** no longer describes RFC-0852 or RFC-0857 as onion-capable, and the
  `NodeEnvelope::verify_version` citations are replaced with RFC-0871's carrier-envelope
  version check, which exists.

None of this changes a byte on the wire. An implementation of v1.8.0 that adopted the rules
above stays conformant; one that did not must change.

### v1.8.0 is not a wire change, but four statements that contradicted the body are corrected

**Added in v1.8.0.** v1.8.0 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

What v1.8.0 changes that an implementation must follow:

- **§2.3's knowledge table is corrected.** A relay does **not** learn the previous hop's
  **gateway id** — §2.7.2 says a relay sees its own record and, after peeling, the next
  hop's record, and no other. What it learns of the hop before it is the **transport peer
  address** it was handed the envelope by, which is not the source's address except at the
  entry relay. The isolation invariant is unchanged and now rests on a premise the format
  supports.
  **(This correction was recorded in v1.8.0 but NOT applied to the text: §2.3 was
  byte-identical in v1.7.0, v1.8.0 and v1.9.0. It is applied in v1.10.0 — see the round-20
  record. An implementer reading v1.8.0 or v1.9.0 must treat this bullet as a statement of
  intent, not of the text.)**
- **§10.1's account of the three uncovered header fields is a table**, one row per field, with
  the effect of a rewrite stated exactly: the `route_nonce` is a **no-op**, the
  `dest_ephemeral_public` fails at the **destination's** AEAD, and the `protocol_version` is
  caught by the **version gate** — which §2.7.6 says protects **nothing**.
- **the §Error Handling section's outstanding-variants bullet** now says that `Oversize`,
  `InvalidSharedSecret` and `DescriptorFailure` have been in §2.4's enum since v1.4.7, and
  that what is outstanding is the **implementation**.
- **RFC-0860 is in the Dependencies' Requires block**, which it was missing from.
- **§4.1's family discriminator classifies every row** — a family derivation, a family
  derivation with a truncated salt, a prefixed hash, and the AEAD AAD prefix, which is not a
  derivation at all.
- **the §Performance Targets section's per-hop decryption row states its measurement basis** — an envelope
  of 1024 payload bytes at the maximum permitted hop count.

What v1.8.0 withdraws or corrects:

- **§Capacity planning's high-water bound** is **65536 routes** (as §3.4's table says), and
  2752512 bytes is **2.625 MiB**, not the "2.75 MiB" the document had been calling it. The
  same figure in §10.2 and in the round-10 review record is corrected.
- **RFC-0850's two tables together list four carriers with no finite ceiling** — Webhook and QUIC in §8.5, NativeP2P and TCP in the platform table — Webhook, NativeP2P, QUIC and
  TCP — not two, so §2.7.5's second envelope maximum is reachable over two more carriers than
  the document said.
- Several cross-references now point at the section that holds the claim (§2.7.3, §2.7.4), the
  §Threat coverage table's verification column is re-dated, and §Compatibility's two
  version-pinning MUSTs are marked historical.

None of this changes a byte on the wire. An implementation of v1.7.0 that adopted the rules
above stays conformant; one that did not must change.

### v1.7.0 is not a wire change, and the wire format is confirmed sound

**Added in v1.7.0.** v1.7.0 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

**What v1.7.0 confirms.** A mechanical audit recomputed the whole wire format: every offset
and size in §2.7 sums, the assembly formula `320 + 370 × H + payload` reproduces for every
permitted `H`, and about **sixty published vector values** — the hop MACs, the blobs, the
instruction ciphertexts, the destination layer, the outer header, the Merkle roots and paths,
the route ids, the message ids, the replay keys, the commitment and all nine
`MAX_PLAINTEXT` cells — were recomputed independently and **every one reproduces exactly**.
There is **no** `(key, nonce)` reuse and every preimage is unambiguous. **The wire format of
RFC-0858 is sound**, and an implementation that follows §2.7, §3.1, §4.1 and §10 produces a
byte-compatible envelope.

What v1.7.0 changes that an implementation must adopt:

- **The version field is bound by nothing, and §2.7.6 says so.** `protocol_version` is in
  three of the header's uncovered fields: no AAD contains it, the hop MAC's preimage does
  not, and the descriptor does not carry it. **The version gate is a cleartext gate**, an
  active attacker can trip it with two bytes, and the downgrade it exists to prevent is not
  protected. **A peer MUST NOT treat the version field as an authenticated statement.**
  (Binding it would change the preimage and every AAD — a wire change — and is a matter for
  a future revision.)
- **The source's work bound is `2 × hop_count + 1` AEAD encryptions** (§3.4) — **17** at the
  maximum route of 8 hops, not the 9 v1.6.0 stated.
- **`hop_count` MUST NOT exceed 65534** while the destination's ephemeral is separated from
  the hop ephemerals by the reserved value `0xFFFF` rather than by its own label (§4.1).
- §3.1's step 2k now names **three** header fields as outside the MAC's coverage, and
  the §Security Considerations section's header-tampering row now states what a rewrite of each of them
  actually does.

What v1.7.0 withdraws or corrects:

- **The route commitment is not publicly auditable** (§2.3, §2.1, §Security Considerations):
  it binds source-local diversity scores and the whole ordered hop list, so **no node but the
  source can recompute it**.
- §4.1's family table no longer restates the destination ephemeral's info string, and the
  cover domain key's preimage is no longer restated there.
- §3.2's length-floor row states that 670 bytes is the floor for **that read**, and that the
  smallest **conforming** envelope is 1060 bytes.

None of this changes a byte on the wire. An implementation of v1.6.0 that adopted the rules
above stays conformant; one that did not must change.

### v1.6.0 is not a wire change, but it fixes a restated preimage and a construction that leaked

**Added in v1.6.0.** v1.6.0 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

What v1.6.0 changes that an implementation must adopt:

- **§4.1 gives the label and points at the section that defines the bytes.** v1.5.0's family
  table restated the route id's preimage and did it **wrongly** — four of its eight fields, in
  the wrong order — so an implementation that built from the table derived a different route
  id, different session keys, nonces and MAC keys, and every envelope was dropped at the
  peer's hop MAC. **A preimage is normative in the section that defines it, and nowhere else.**
- **The cover route MUST have the same `hop_count`** as the live route's, and MUST be a
  **separate route instance** with a fresh `route_nonce` (§Operational Requirements).
  v1.5.0 required a **different** `hop_count`, which terminated the construction but made every
  cover envelope a multiple of 370 bytes away from every real envelope — a length oracle.
- **`min_trust_score` is in RFC-0860's composite points**, not on a 0-to-1000 scale
  (§Operational Requirements, §7.2). On the old scale the whole permitted range sat below
  every relay's composite, so the threshold filtered nothing.
- **The relay's hop-count bound violation raises `InvalidHopIndex`** with the reason name
  `invalid_hop_index` (§Error Handling, §2.4, §Monitoring). It previously raised the
  **source-side** `InvalidRouteCount` and carried the reason name `malformed_envelope`, so one
  reason name covered two conditions.
- **The carrier-exclusion threshold is one inequality**: a ceiling **at or below**
  `DOT_OVERHEAD + ONION_OVERHEAD(H)` MUST be excluded (§2.7.7).
- **§4.1 states that the destination's ephemeral uses `0xFFFF` in place of the hop index**
  (§3.1 step 1a). Deriving it with a hop index fails every message at the destination's AEAD.
- **The cover-overhead target is at most 30 percent of the total**, i.e. `COVER_RATIO` at most
  **4285** basis points (§Performance Targets, §Operational Requirements). v1.5.0's 3000 was
  23 percent of the total, not the maximum that meets the target.
- **`entry_gateway` and `exit_gateway` are the route's endpoint ids**, not the hop records'
  `relay_gateway` fields (§2.1).

What v1.6.0 withdraws or corrects:

- **The largest constructible envelope is 65254 bytes on a route with a finite carrier**, and
  the 68816-byte arithmetic maximum remains constructible on an all-unbounded route
  (§2.7.5, §3.4). v1.5.0 said 68816 was not constructible at all.
- **The hop MAC leaves three of the header's eight fields uncovered**, not two: the
  `route_nonce`, the `dest_ephemeral_public` and the `protocol_version` (§10.1, §Security
  Considerations). Rewriting the `route_nonce` is a **no-op**, not a denial-of-service
  vector.
- **The route commitment is not a "consensus-verifiable proof"** (§RFC-0008 Execution Class
  Mapping): it travels nowhere and is verified by no one (§2.6).

None of this changes a byte on the wire. An implementation of v1.5.0 that adopted the rules
above stays conformant; one that did not must change.

### v1.5.0 is not a wire change, but it fixes two rules that were impossible to implement

**Added in v1.5.0.** v1.5.0 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

What v1.5.0 changes that an implementation must adopt:

- **The cover-rate formula divides by 10000** (§6.2). `COVER_RATIO` is in basis points and the
  formula now says so: `cover_rate = max(MIN_COVER_RATE, real_traffic_rate * COVER_RATIO /
10000)`, with the division rounded **down**. v1.4.9's formula omitted the division, so a
  configured ratio of 15000 produced 15000 times the real rate.
- **The destination's duplicate-pair insertion is step 7 of its own** (§3.2, §10.1). It
  happens after the duplicate check of step 6 and before the payload is delivered. v1.4.9's
  placement — "after steps 1 to 5 have all passed, that is, only immediately before the
  payload is delivered" — put the insertion **before** the duplicate check, so a conforming
  destination rejected every envelope it accepted.
- **There is one registry of reason names** (§Operational Requirements → Monitoring): eighteen
  names, each with its actor, its §2.4 variant and its metric identifier. The ten-name list
  that lived in this section's v1.4.7 entry has been removed, because a registry in a
  changelog is not a registry. An implementation that counted drops under its own names SHOULD
  adopt these.
- **§4.1 distinguishes the family's two kinds of member.** The route id, the route commitment,
  the hop leaf, the replay key, the message id and the cover domain key are **prefixed
  hashes** with no salt and no info string, and MUST NOT be run through the extract-and-expand
  primitive. v1.4.9's "every derivation uses a label as both the salt and the leading bytes of
  the info string" said otherwise of six of the derivations it tabulated.
- **`DescriptorFailure { check }` enumerates its `check` values** as the number of the
  destination step that failed (§2.4, §3.2), and the length-floor drops raise
  `MalformedEnvelope { expected_min, actual }` (§3.2 step 2, §Error Handling).

What v1.5.0 withdraws or corrects:

- **`MAX_PLAINTEXT` may be negative** (§2.7.7): a negative value means the route is
  inadmissible, which is what Vector 13's `-1562` cell has always meant.
- **The largest constructible envelope is 65254 bytes** on a route with a finite carrier,
  while the arithmetic 68816 remains constructible on an all-unbounded route (§2.7.5, §3.4),
  because §2.7.7 caps the payload at `MAX_PLAINTEXT`.
- **The epoch's duration has a minimum** — at least 1 hour (§Operational Requirements), which
  §2.1 and §9 now point at rather than contradicting.
- The Determinism Requirements no longer say the replay cache's eviction **reads a clock**:
  the window is counted in messages (§10.2).

None of this changes a byte on the wire. An implementation of v1.4.9 that adopted the rules
above stays conformant; one that did not must change.

### v1.4.9 is not a wire change, but it withdraws claims and fixes three rules

**Added in v1.4.9.** v1.4.9 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

What v1.4.9 changes that an implementation must adopt:

- **`COVER_RATIO`'s range is 0 to 65535**, not 0 to 100000 (§6.2, §Operational Requirements,
  §2.5's field comment). The ratio is carried in a `u16`, so v1.4.8's upper half was
  unrepresentable and an implementer would have clamped silently.
- **`domain_key` is a SHOULD, not a MUST**, as the source's sole entropy input to route
  selection (§7.2). This RFC does not specify the DRS input set (A13) and RFC-0856's selection
  is not required to accept a domain key, so v1.4.8's MUST was unsatisfiable.
- **The cover route MUST have the same `hop_count`** as the live route's and a **fresh
  `route_nonce`** (§Operational Requirements). v1.4.8's construction relied on a `domain_key`
  swap that the selection may not consume, so its difference assertion had no terminating
  case; v1.4.9's replacement — a **different** `hop_count` — terminated but handed the
  observer a length oracle, and v1.6.0 replaced it.
- **`ORR_REPLAY_WINDOW` is counted in messages, not in time** (§10.2, §Operational
  Requirements). v1.4.8 gave two incompatible eviction rules, and the witness-based one could
  never fire, so the cache grew without bound.
- **§10.2 no longer claims the `route_nonce` is an audit hook.** No auditor can use it: three
  of the route id's preimage fields are never published (§2.1).

What v1.4.9 withdraws rather than changes:

- The claim that **cover traffic mitigates traffic analysis**, that it **hides the presence of
  real traffic**, and that there is **jitter** in this protocol. §6.2 specifies a rate, not a
  timing model, and §6.3 says in terms that there is no jitter. The **new normative §What
  This Protocol Does Not Do** section is the single authoritative statement of these limits,
  and it governs over any summary, goal or threat table elsewhere in this document.

None of this changes a byte on the wire. An implementation of v1.4.8 that adopted the three
rules above stays conformant; one that did not must change.

### v1.4.8 is not a wire change, but it adds two checks and settles the relay's procedure

**Added in v1.4.8.** v1.4.8 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged.

What v1.4.8 changes that an implementation must adopt:

- **The relay performs two new checks.** It checks that the instruction block's transport
  vector hashes to its own record's `transport_vector_root` (§3.2 step 12), and it checks that
  its own `hop_index` is not less than the header's `hop_count` (§3.2 step 5). An
  implementation of v1.4.7 that coded the procedure as written made **neither** check.
- **The relay's length floors are corrected and split.** The payload blob's plaintext floor is
  **518 bytes at a relay hop** and **148 bytes at the exit hop** — the exit's blob is the
  destination layer, whose minimum is the 132-byte descriptor plus its 16-byte tag. v1.4.7's
  single 518-byte floor meant that **every conforming exit hop dropped every conforming
  envelope**, and an implementation that adopted it broke the protocol on its first two-hop
  route.
- **The relay's two AEAD opens state their AAD**, and the relay forwards **bytes** rather than
  re-serialized fields.
- **The destination enforces the 65536-byte payload maximum**, keeps its duplicate set in
  **insertion order** with a 65536-entry bound, and applies a version gate before anything
  else.

None of this changes a byte on the wire. An implementation of v1.4.7 that made the two checks
and adopted the split floors stays conformant; one that did not must change.

### v1.4.7 is not a wire change, but it adds an error enum, an operational section, and a source rule

**Added in v1.4.7.** v1.4.7 changed **rules, prose and the error enum**, not the format: the
wire version stays `0x0105` and **no migration entry is required**. Every published byte is
unchanged.

What v1.4.7 changes that an implementation must adopt:

- **§2.4's error enum grows by six variants** — `Oversize`, `MalformedEnvelope`,
  `CommitmentFailure`, `InvalidSharedSecret`, `DescriptorFailure` and `HighWaterStateLost` —
  and the protocol acquired the **normative reason names** that §Operational Requirements
  uses as metric labels. (The **registry** of reason names is the table in §Operational
  Requirements → Monitoring; it is exhaustive and it was the only place a name was defined.
  The ten-name list that used to live here was moved there in v1.5.0, because a registry in a
  changelog is not a registry.) An implementation that counted drops under its own names
  SHOULD adopt these, so that two implementations' counters are comparable.
- **A new §Operational Requirements section** states the operational defaults, the cover
  route's construction, the key lifecycle, the bounds and their loss procedures, the drain and
  rollback procedure, and the capacity numbers. It is **normative on the operator** and
  **implementative on the node**, and it is the section a deployment reads.
- **§5.2.1** states where this RFC's `TransportVector` comes from, and **§7.2**, **§9**,
  **§10.1** and **§2.7.7** gain the rules the operator lens found missing (the cover route's
  construction, rotation's requirements, the counter's atomicity and bound, and the carrier
  set).
- **§6.2's cover-policy mapping table is corrected** — it named a `CoverPolicy` variant that
  does not exist — and the two cover constants now have **defaults**.

Nothing that a conforming v1.4.6 implementation emits changes. What changes is what it must
**count**, what it must **do when its state is lost**, and what an operator must **configure**.

### v1.4.6 is not a wire change, but it settles several rules an implementation had to guess

**Added in v1.4.6.** v1.4.6 changed **rules and prose**, not the format: the wire version stays
`0x0105` and **no migration entry is required**. Every published byte is unchanged — the
vectors of §Test Vectors reproduce exactly as they did in v1.4.5 — and the envelope a
conforming source emits is byte-identical to v1.4.5's.

What v1.4.6 settles are the rules a conforming implementation had to **guess**:

- **The replay-state write point** (§10.2). The insert happens **after the hop MAC has
  verified and the layer has opened** (§3.2 step 15) — not after the MAC alone. An
  implementation that inserted on MAC validity alone was the pre-v1.4.2 behaviour and was
  **not conformant**; it must be corrected.
- **The persisted counter's meaning** (§10.1). The durable record holds the **value in use**,
  and a value that is in the record is **spent**.
- **The counter's reservation is atomic** (§10.1 rule 5). Two concurrent emissions MUST NOT
  take the same counter value.
- **`MAX_PLAINTEXT`'s carrier set** (§2.7.7). The `min` runs over every hop's forwarding
  transport and is conservative; the **binding** carrier is the source → entry transport, and
  a source MUST check the envelope against that ceiling as well.
- **The relay's "measured size"** (§2.7.7) excludes the DOT envelope's 282 bytes.
- **The minimum envelope lengths** (§3.2 step 2), and the requirement that the onion occupy
  the whole carrier payload (§2.7).
- **The destination's duplicate-set insertion point** (§10.1) — only after every descriptor
  check has passed.
- **The relay's transport-vector-root check** (§2.7.3): a relay MUST verify that the
  instruction block's transport fields hash to its own record's `transport_vector_root`.
- **The error set** (§2.4): three variants the protocol requires are added, and two rows of
  the §Error Handling table are reassigned to the transport layer and to the source.

An implementation of v1.4.5 that guessed differently MUST change its behaviour to match
v1.4.6. An implementation of v1.4.5 that guessed the way v1.4.6 now specifies is unchanged.

### v1.4.5 is not a wire change either, but it changes two rules a peer enforces

**Added in v1.4.5.** v1.4.5 changed **published values, validation rules and routing rules**, not
the format: the wire version stays `0x0105` and **no migration entry is required**. What it
changed that a peer must notice:

- **The minimum relay-hop plaintext.** §3.2 step 14's floor moves from "354 bytes plus 16
  bytes" to "354 bytes plus 164 bytes" — 518 bytes, the smallest plaintext a conforming
  envelope can have (a hop record plus the exit's 148-byte destination layer and its 16-byte
  tag). A peer that accepted the looser floor was accepting plaintexts no conforming
  envelope contains; it MUST drop them, and it now has a rule that says so. **This is a
  validation change, not a format change**: no conforming envelope is affected, because no
  conforming envelope was ever shorter.
- **The carrier-ceiling exclusion is now per hop count.** §2.7.7's threshold is
  `282 + (320 + 370 * H)` for the route's own `H` — 1342 bytes at `H = 2`, 3562 bytes at
  `H = 8` — instead of the two-hop figure regardless of the route's length. A **source**
  that selected hops against the old rule MUST re-evaluate: a carrier that was admissible
  for a two-hop route is not admissible for an eight-hop one, and `MAX_PLAINTEXT` for such a
  route is now defined to be excluded rather than negative. A **relay** is unaffected.
- **The `min` in `MAX_PLAINTEXT` is taken over finite carrier ceilings only.** RFC-0850
  two tables list Webhook, NativeP2P, QUIC and TCP as "Unlimited", so a route over those carriers had no defined
  `MAX_PLAINTEXT` before; it now has the source's own payload limit.

The **published values** also grew: Vector 2c (hop 1's key material), the `mission_id`-bound
route id in Vector 1, the `hop_index = 1` replay key in Vector 6, the two legacy rejection
assertions in Vector 4, and Vector 13 (the carrier-ceiling table). An implementation that
built its conformance suite from the v1.4.3 or v1.4.4 published vectors should extend it
with those, but nothing it already had becomes wrong.

### v1.4.4 is not a wire change

**Added in v1.4.4.** v1.4.4 changed **published values and prose**, not the protocol: the wire
version stays `0x0105` and **no migration entry is required**. What changed is that the
document's own published test vector was a v1.4.0-era envelope — Vector 7's outer header
carried `protocol_version = 0x0104` while §2.7.1 and §2.7.6 mandate `0x0105` — and that three
restatements printed the `message_id` construction in its pre-v1.4.3 **unkeyed** form. Both are
now corrected, and every value that depends on them is republished.

An implementation that built its conformance suite from **v1.4.3's published vectors** and
therefore emitted `0x0104` bytes must correct that suite. It does **not** need to change the
protocol, and it does **not** need to change `protocol_version`: the bytes it emitted were
never conformant to §2.7.1, and every conforming peer rejected them at the version gate
(§Error Handling).

### v1.4.2 and v1.4.3 Wire Incompatibility and Migration

**Added in v1.4.2, extended in v1.4.3.** The onion's protocol version moves to `0x0105`.
Three changes since `0x0104` break the wire:

1. **The hop MAC's preimage grew.** Since v1.4.0 it covers the outer header's
   `layered_route_root` and `hop_count` and a 4-byte length delimiter for the payload blob,
   in addition to the domain label, the hop index, the route id, the message id, the
   freshness witness, the record's cleartext fields, the blob and the `encrypted_next_hop`
   field (§3.1 step 2k). A `0x0104` peer computes a different MAC for the same envelope and
   drops it.
2. **The `transport_vector_root` field acquired a pinned meaning.** It is now, by §2.7.2,
   `BLAKE3-256(transport_type(u16 BE) ‖ domain_id ‖ priority(u16 BE) ‖ bandwidth_class(u8) ‖
censorship_score(u8))` over that hop's transport vector — the same value RFC-0856 §5.3's
   route-level root is **not**. A `0x0104` peer that takes the field as the source published
   it computes a different hop leaf, and therefore a different route root, a different route
   id and different keys.

3. **The `message_id` became a keyed digest** (§10.1, v1.4.3). `message_id` is now
   `BLAKE3-keyed(source_onion_secret, "ocrypt:onion:v2:message_id" || route_id ||
counter)`. Every key derivation binds the message id, so every session key, nonce and MAC
   in an envelope changes with it: a `0x0104` peer derives a different key for the same
   envelope and drops it.

A `0x0104` peer therefore rejects a `0x0105` envelope at the version gate, and a `0x0105`
peer rejects a `0x0104` envelope there. As with every version bump, there is no negotiation
and no mixed-route mode: a route is one version from end to end.

### v1.4.0 Wire Incompatibility and Migration

**Added in v1.4.0.** v1.3.x onions and v1.4.0 onions are **not** interchangeable, for three
reasons, and the onion's protocol version moved to `0x0104` at that revision:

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
§2.7.6). That revision's value was `0x0103`; the current value is `0x0105` (§2.7.6). A peer
MUST read it before any
decryption and MUST drop an envelope whose version it does not implement, counting an
**unsupported-version drop** — an outcome distinct from a MAC failure, a commitment failure
and an oversize drop. **This field is the onion's version gate and nothing else is**: the
RFC-0850 carrier envelope has its own `version` field, which versions the DOT envelope and
not the onion, and **RFC-0871's carrier-envelope version check** checks the carrier — it MUST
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
  **This requirement was historical and no longer holds (marked in v1.8.0).** From v1.4.2
  onward the wire version is `0x0105` for every revision, so the versions **interoperate**
  and there is nothing to pin: the version is a **peer** property, not a **route** property.
  §Operational Requirements says so, and the MUST above is retained here only as the
  requirement that applied **between v1.2.0 and v1.3.0**.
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
  **This requirement was historical and no longer holds (marked in v1.8.0),** for the same
  reason as the v1.2.0-to-v1.3.0 requirement above: from v1.4.2 onward every revision speaks
  `0x0105`.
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

**Revised through v1.4.5.** The vectors below are **byte-exact**: every value is the exact
byte string a conforming implementation MUST produce, computed with the BLAKE3 keyed
extract-and-expand instantiation of §Key Derivation Function. `hop_index` and `epoch` are
big-endian. The vectors were last rebuilt by an independent implementation written against
the text alone, and every value below reproduces from the text.

**That claim is now scoped, and it is scoped because it was false for one vector
(corrected in v1.16.0).** Round 26 re-derived **every** published value from this document's
text alone - BLAKE3, the section 4.1 extract-and-expand construction, ChaCha20-Poly1305 and
X25519 - and every value reproduces, **including the three instruction blocks (decrypted
from the published `encrypted_next_hop` fields), the destination layer (decrypted), the route
commitment, the Merkle tree and all three inclusion paths, all three session keys with their
nonces and MAC keys, the keyed hop MAC, both replay keys, the diversity digest in both
widths, and all nine cells of Vector 13's carrier table.** But **Vector 2c's published
instruction block was 95 bytes, not 96** - one `d2` byte pair short of its `domain_id` - for
at least three revisions, while this section claimed that every value below reproduces.
The **ciphertext was always right**: hop 1's published `encrypted_next_hop` decrypts under
hop 1's published key, nonce and AAD to exactly the corrected 96-byte value, and the old
95-byte value does not decrypt to anything. So the published plaintext was a transcription
typo, and the corrected value is what the protocol produces. **A claim that a suite was
verified is itself a claim about the suite, and it goes stale exactly like any other.**

**What this suite does NOT cover (stated in v1.4.5).** The suite is a conformance suite for
the constructions it publishes, not for the whole protocol, and the gaps are listed here so
that no implementer mistakes "every published value reproduces" for "the protocol is fully
exercised". The gaps, and what closes each:

| Gap                                                                                                                                                                                                                                                                             | Closed by                                                                                      |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| The two byte-level "MUST be zero" rules — the instruction block's 26 reserved bytes (§2.7.3) and the 16-byte padding of `encrypted_next_hop` — have **no negative control**: no published envelope with a non-zero byte in either, and no published expected-rejection outcome. | **Open.** A negative vector per rule would close it. This is a suite gap, not a contradiction. |
| The **cover envelope** (§6.1) has no vector, and the field that would distinguish it is **not part of the format** (v1.4.5, F12).                                                                                                                                               | **Deferred** to F12.                                                                           |
| **§7's mission-scoped onion domain** — the `domain_key` of `OnionDomain` — is not an input to any derivation the vectors exercise, and has no published value.                                                                                                                  | **Open.** Vector 1's `mission_id` binding is now published; the `domain_key` is not.           |
| The **freshness witness's** scoping of the high-water mark, and the **replay window**'s eviction order (§10.2), have no vector.                                                                                                                                                 | **Open.** The replay key's per-hop scoping is now published (Vector 6).                        |
| The **exit relay's** wire form — the exit's hop record as **transmitted**, as against the exit's **peeled** layer — has no vector.                                                                                                                                              | **Open.**                                                                                      |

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

````text
mission_id              = 0000000000000000000000000000000000000000000000000000000000000000
route_epoch             = 1000            (0x00000000000003E8)
hop_count               = 3
entry_gateway           = 01 x 32         (0x01 repeated 32 times)
                          (the route's entry ENDPOINT id, §2.1 — deliberately distinct from
                           hop 0's `relay_gateway`, which is 02 x 32)
exit_gateway            = 04 x 32         (0x04 repeated 32 times)
                          (the route's exit endpoint id, §2.1 — equal to hop 2's
                           `relay_gateway` in this suite)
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
  hop 0: relay_gateway = 02 x 32
  hop 1: relay_gateway = 03 x 32
  hop 2: relay_gateway = 04 x 32

per-hop forwarding transport vectors (§2.7.3):
  hop 0: transport_type = 3 (Matrix), domain_id = D1 x 32, priority = 7,
         bandwidth_class = 2, censorship_score = 4
  hop 1: transport_type = 4 (Nostr),  domain_id = D2 x 32, priority = 5,
         bandwidth_class = 3, censorship_score = 3
  hop 2: transport_type = 3 (Matrix), domain_id = D3 x 32, priority = 6,
         bandwidth_class = 2, censorship_score = 2

the `transport_vector_root` of each hop is **derived**, not given: it is
`BLAKE3-256(transport_type(u16 BE) || domain_id || priority(u16 BE) || bandwidth_class(u8) ||
censorship_score(u8))` over that hop's transport vector, exactly as §2.7.2 pins it and
exactly as the shipped `compute_transport_vector_root` computes it. The values are:

```text
transport_vector_root[0] = 140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b
transport_vector_root[1] = 0d80efa730f03253af3523e7017b9809b7cc66204865e8c24dbeca7b41a2b469
transport_vector_root[2] = 0f3255645fcfcfe2c8047294042837e8817eeb7895595cef449798fa73e5456b
````

(The v1.3.x vectors took the root as a **given** input, `A1 x 32`, `A2 x 32` and `A3 x 32`.
That was a defect: with the encoding pinned by §2.7.2, a source using these common inputs
computes the roots above, not `A1`/`A2`/`A3`, so the given roots and the given transport
vectors contradicted each other and **no conforming implementation could reproduce the
vectors**. v1.4.2 derives the roots.)

per-hop diversity scores (§2.6 Route Commitment), each an 8-byte big-endian integer, in the
order transport, geo, trust, org, temporal:
hop 0: 3, 2, 2, 3, 2
hop 1: 3, 2, 2, 3, 2
hop 2: 3, 2, 2, 3, 2

the payload plaintext used by Vectors 4 and 10 (24 bytes):
00112233445566778899aabbccddeeff0102030405060708

````

**The `message_id` and the `freshness_witness` of every vector.** Both are **derived**, not
free inputs:

```text
message_id       = 7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b
freshness_witness = 0            (8 bytes, big-endian: 0000000000000000)
````

`message_id` is the §10.1 derivation for **counter 0** on this route
(`BLAKE3-keyed(source_onion_secret, "ocrypt:onion:v2:message_id" || route_id ||
counter(u64 BE))`, Vector 11), and `freshness_witness` is that same counter. A conforming source emitting its first message on
this route therefore puts exactly these two values on the wire, and every vector below is
the envelope that source would emit.

The `route_id` these vectors use is the one of **this** source's route instance: §2.1 binds
a per-source, per-route-instance `route_nonce` into the route id preimage, so the route id is
**not** a function of the route alone. Two sources that select the same relay list have
different route ids, and a source that re-selects a route it has used before has a
different route id again — which is what makes the counter restart of §10.1 safe.

### Vector 1 — route id binds the ordered hop list

```text
hop_leaf[0]           = 644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f44
hop_leaf[1]           = 4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd
hop_leaf[2]           = 8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310c
layered_route_root    = d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815
route_id              = 97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a

inclusion paths (each 3 slots of 32 bytes; path_length = ceil(log2(3)) = 2, so the third
slot is zero-filled; the slot order is bottom-up):

  hop 0: slot 0 = 4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd
         slot 1 = 37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
  hop 1: slot 0 = 644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f44
         slot 1 = 37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
  hop 2: slot 0 = 8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310c
         slot 1 = b3cfa7e2d74328960e13d5c539244f7d3612cd86fc881fbf1e2f533e2422829b
         slot 2 = 0000000000000000000000000000000000000000000000000000000000000000
```

Recomputing the root from `hop_leaf[0]` and the two path slots MUST yield
`d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815`. The path length rule is `ceil(log2(hop_count))`, which is 2 for
`hop_count = 3`. The recomputation follows the pseudocode of §2.6 Route Commitment: the
sibling is on the right when the current index at that level is even, and on the left when
it is odd — the direction is encoded in the leaf index, not in a path byte.

**Negative half of Vector 1 — the middle hops are bound.** With the same mission, epoch, hop
count, entry, exit and timestamp, but with hop 1's gateway id changed from `03 x 32` to
`07 x 32`:

```text
hop_leaf[1]           = af95a9504bdb65e54068477b6e289bacd2c4a5a79e2f9daeb56ce8aec14fbff7
layered_route_root    = 87fda88bfb5e71d2d87a2146b7036649a6fc08473dcf79401367d15863bf140b
route_id              = 1a4c6bd7ec61e56a35415713ffa14c663bdda450f146f187d011f5b97933f5e6
```

**The `mission_id` is bound, and this is the value that shows it.** The common inputs publish
`mission_id` as **32 zero bytes**, and every other preimage field is exercised with a
non-trivial value, so a conforming implementation that omitted `mission_id` from the preimage
entirely, or that read it as 16 bytes, or that placed it after `route_epoch`, would compute
the **same** route id — and with it the same `message_id`, the same session keys, the same
nonces and the same MACs — and would pass every published value in this suite. The
`mission_id` was therefore the one unexercised field of the route id preimage. This value
closes that gap: it is the route id of the **same** route with **every other input
unchanged** and `mission_id` set to `AA x 32`:

```text
route_id (mission_id = AA x 32) = 89e68a3af676c5d453f665b08c777b2a2110d8184f06999dbfe5d14b4dc43c22
```

It MUST differ from the route id above. An implementation that does not bind `mission_id`
into the route id produces the published value in both cases and fails this check.

The route id MUST differ from the one above. A route id that ignores the middle hops is the
defect this vector exists to pin down.

### Vector 2 — hop 0 key material (one KDF family, separated nonces)

```text
ephemeral_private     = 7f568d995bd49d0c648a6710aa340ef787f0f0ba23466f99af58f83f6582073a
ephemeral_public      = 79ccc232c2ea66e3da557e464d603076135d6b7644ba223db151ef242483497e
shared_secret         = 45cfd55abf7b99da726d34d59edbc37235fb295c15e3503c88a33b0c261bbf76
session_key           = 83b4e1d8ad4902d5886ecc5c1f84fb35c8d7ffdab9cfe427ea6b774daa808a7b
nonce_payload         = ef94b96f9d922b20d5cba8fb
nonce_instructions    = 86a1c4a7b184c411b2dcfb2a
mac_key               = db70e81ca838061e077c4d4d449ed0426784ecb515074aa4c5d82b2938a6c075
aad_payload           = 6f63727970743a6f6e696f6e3a76323a616164000097cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b00
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a616164000097cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b01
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
ephemeral_private     = 82b423fe6c96de387cf338cb61a9631dad254d3b6e14178ca800cb94eb7438e5
ephemeral_public      = 8365c8e1fe69ca35ce8cd4a5e7770e05880f6e25986610c630f0aeed60839b2d
shared_secret         = 42919db84b823f7a9c33fd4b6ffac688228a2aae9d723f73edf1ec0f954d3513
session_key           = f7a6d298c8c5a029e87c77cd6b62fc5c749708d2b1adadf480e5b66b61b2190b
nonce_payload         = 61e555fca9d356d4f0dbdfcb
nonce_instructions    = 2883281eda50d7f3a4c34aaa
mac_key               = 2eb97f54ec85a71093d8848c707342d45c96e1c1cf9518a1e2a5aa0d1a45993c
aad_payload           = 6f63727970743a6f6e696f6e3a76323a616164000297cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b00
aad_instructions      = 6f63727970743a6f6e696f6e3a76323a616164000297cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b01
```

`nonce_payload` and `nonce_instructions` at hop 2 differ from hop 0's, and `session_key` at
hop 2 differs from hop 0's: the hop index is in the derivation's info string, so two hops
never share a key or a nonce.

### Vector 2c — hop 1 key material

> **v1.4.5.** The suite published hop 0's key material (Vector 2) and hop 2's (Vector 2b) but
> **not hop 1's**, even though `blob_1`, `hop_record_1` and hop 2's `hop_mac` are all
> functions of it. A peer had no published value against which to compare its own derivation
> of hop 1, and a defect that only manifests at odd hop indices — an index-parity error in
> §4.1's info string, a `hop_index` truncation — would pass the whole suite. Hop 1's material
> is published here.

```text
hop_index               = 1
ephemeral_private       = 9f6157b4090f3c95f7e58d4ac199c83bd68771fe0e2bfcc92108ab54ea6deb6f
ephemeral_public        = a321a5eb8a19555ca59190cf2c7722c4cc3f68c5f64bcf777080916e500e035a
shared_secret           = d03f7593cb4e68a48018f8278240f447beb67b4e6873c9aed5d4d3cb558c8647
session_key             = 5e43a934c641bd38883d223b564458f6bb70d0504ea0fd55400df7355c65811b
nonce_payload           = a8e3f148c22e86973a9a7b31
nonce_instructions      = bb8211347747aecd7f24fe08
mac_key                 = 9dfd1a21f2ca93ed38fcae669a7e35fe895f64411cd7fa38e06bdcfcc0310f4d
aad_payload             = 6f63727970743a6f6e696f6e3a76323a616164000197cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b00
aad_instructions        = 6f63727970743a6f6e696f6e3a76323a616164000197cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b01
```

The hop 1 instruction block, whose `next_gateway` is `04 x 32` and whose transport fields are
the published `type 4 / D2 x 32 / priority 5 / bandwidth 3 / censorship 3`:

```text
instructions_plaintext (hop 1) =
  04040404040404040404040404040404040404040404040404040404040404040004d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2d2000503030000000000000000000000000000000000000000000000000000
                           (96 bytes — the layout of §2.7.3: `next_gateway` 32, `transport_type` 2,
                            `domain_id` 32, `priority` 2, `bandwidth_class` 1, `censorship_score` 1,
                            `reserved` 26)
```

### Vector 3 — destination layer

```text
destination_static_public = 0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20
dest_ephemeral_private   = d28e4e6f9d0acd3f2de969e8250958ba3105b37e205956ca6484ffd34fe4b8bd
dest_ephemeral_public    = 4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605
dest_shared_secret       = 8b265ab19b6e43d9af27971ba3712099d5faf719b957190ebf4a4699f807a04b
dest_key                 = 2f7e1df87f8e3ccaf9f952249e71bee896b30278848a0680fb245715352cfaec
nonce_destination        = 9606e900e13cd7426278c9c8
aad_destination          = 6f63727970743a6f6e696f6e3a76323a616164ffff97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b02
```

`dest_ephemeral_public` is the value the source places in the outer header (offset 100,
§2.7.1) and the value the destination reads to compute `dest_shared` — without it the
destination layer cannot be opened at all. `dest_key` MUST differ from every hop session key,
and `nonce_destination` MUST differ from every hop nonce.

### Vector 4 — the exit hop's layer: separated nonces, and the rejected legacy construction

**Inputs (hop 2 of the common route — the exit):**

```text
payload plaintext     = the destination layer of Vector 10
                       (172 bytes = 132-byte descriptor + 24-byte payload + 16-byte tag)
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
corrected_ct_payload     = 55d91d2ac946d5eb37549012d29d4d0d8fb4efa170cfd286caa83210470f864372346710e9da80c042e0e6bf39f6a06057e7725c5d35460fff3046842de4fca99ef807af4e488a63e54b9fbf92012b97d4af4c7fa37a2ff925fe26a4c2a095e9f50c58e12b085436ae1083cc954ce138005be897e0580963e4f4b0030e4cb78eed7eabb35ce29baa354fca16de03558bc31f458801e14691af049bc8283c7de498fb12052965b3076c01574706627196a288c6511318594df7c480d1
                           (188 bytes = 172-byte ciphertext + 16-byte tag)
corrected_ct_instructions = 8734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e301797
                           (112 bytes = 96-byte ciphertext + 16-byte tag)
encrypted_next_hop       = 8734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e30179700000000000000000000000000000000
                           (128 bytes — the on-wire field of §2.7.3: ciphertext,
                           tag and 16 zero padding bytes)

corrected_ct_payload[0..24] XOR corrected_ct_instructions[0..24]
                        = d2edd5a4398784977e62ac4d12210c8be5141c41c4218204
destination layer[0..24] XOR instructions plaintext[0..24]
                        = 73879d8306aa7f2eb06b4d31dc8e4cd3d07d8afec8045ab4
```

The two values are **different**: the keystreams are not shared.

**The hop MAC** (BLAKE3-keyed, §3.1 step 2k; the PREIMAGE covers, in this order: the
header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`;
the hop record's cleartext fields `relay_gateway`, `transport_vector_root`,
`ephemeral_public_key` and `inclusion_path`; this hop's payload blob as received —
ciphertext **and** tag — preceded by its 4-byte length; and the whole 128-byte
`encrypted_next_hop` field, padding included):

> **v1.4.5.** v1.4.3's description of this preimage omitted three fields that §3.1 step 2k
> has included since v1.4.0 — the header's `layered_route_root` and `hop_count`, and the
> payload blob's 4-byte length delimiter. The published `hop_mac` reproduces **only** under
> the full §3.1 step 2k preimage, not under the shortened enumeration v1.4.3 printed. The
> enumeration above is now the full one, field for field and in the same order.

```text
hop_mac = 251acf1c8ddc56a03e04133e9a3499f53723ff98b48eb5fe151967f1273e6fa9
```

**Legacy construction (v1.1.0) — one nonce for both plaintexts.** The legacy derivation is
pinned here so that the negative half is executable:

```text
legacy_nonce = HKDF-BLAKE3(salt="ocrypt:nonce:v1", ikm=session_key,
                            info="ocrypt:nonce:v1" || hop_index(u16 BE), length=12)
             = c3800cc71fd8e421dc3276cd
legacy_ct_payload     = 7b52a5559d95937715cdba5a7f5cc335129c9b2afa2e7bb78cc72ff28cd753acae122d87d55c8e89f6eaa42f3d0090d310e3c01f54f518f3623fcc5b9df6864614ec123cc8fa755982598b1c767d0a8a29fd88f4406d5000574cf1fe111d8c4eeb34355e6bc62ced6cb3b5f64e93e49f91b13c3e6106c5bd6b13fc4a3726dad8c904aec091fce8f249312fefac16d28f43e3531c2ef3a66b76cabc2c1b6494f73919c77078a27873fefbed54895403e8c171de004f6c07beda083737
                        (188 bytes; empty AAD)
legacy_ct_instructions = 08d538d69b3fec59a5a6f76ba3d28fe6c2e111d4322a2103725037683d1359af2bf5515843830537daf03d8845470aafb17218f669b88e9f0fdb925376e5fd91f2e5184213e266f43b3b071ac40b1af4452eaa64939547f91e8c73a4cd4edc18a75b2ecf8df000278fcacf831d57c066
                        (112 bytes; empty AAD)

legacy_ct_payload[0..24] XOR legacy_ct_instructions[0..24]
                      = 73879d8306aa7f2eb06b4d31dc8e4cd3d07d8afec8045ab4
destination layer[0..24] XOR instructions plaintext[0..24]
                      = 73879d8306aa7f2eb06b4d31dc8e4cd3d07d8afec8045ab4
```

The two values are **equal**: the legacy construction leaks the XOR of the two plaintexts to
any party holding both ciphertexts — the relay holds both. This is the defect v1.2.0 removes.

**Rejection assertions.** A conforming implementation MUST reject all of these:

```text
AEAD-open(session_key, nonce_instructions, corrected_ct_payload,     aad_payload)      -> FAIL
AEAD-open(session_key, nonce_payload,      corrected_ct_instructions, aad_instructions) -> FAIL
AEAD-open(session_key, legacy_nonce,        legacy_ct_payload,       aad_payload)      -> FAIL
legacy_nonce != nonce_payload                                                                 -> TRUE
```

> **v1.4.5.** v1.4.3's two assertions only tested the **corrected** construction against its
> own swapped nonce and AAD. They never asserted the rejection the vector is **titled** for —
> that the **legacy** construction fails to open under the current construction. The legacy
> values are published precisely so that the negative half is executable, and v1.4.3 then
> never used them in an assertion; the negative half was a demonstration (the XOR equality)
> rather than a rejection test. The two legacy assertions above are added here: the legacy
> ciphertext does not open under the current payload nonce and AAD, and the legacy nonce is
> not the current payload nonce.

### Vector 5 — route commitment

```text
relay_hash      = 0ced8d957b103425d143968adea4ef162336a89755304933220e8c5cb57a6374
transport_hash  = f0ab2ec4e2004f600111ea6ac64719aa2bf138a9774edcc187b1971d65ddc26f
diversity_hash  = f224e5205425975ffe252dc15c06b2316db3ce3a3bfc3405452f52166be4ace4
commitment      = 166efb0e211bf2f199117b5fa5822bcbcd037f64efef739cca1fa31ff70604e1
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
replay_key = db15436ab41a2875e70a0c9e912903c3fe61cba321500caa10ea7998fe66223a
replay_key (hop_index = 1) = debfbcacd60009e882bd79fc28e6df24a4209d637a4e18057e526acc5934c160
```

computed over `route_id`, `message_id` and `hop_index` as specified in
§10.2 What a relay keeps, and when it checks.

> **v1.4.5.** v1.4.3 published only the `hop_index = 0` value, so the **per-(route, hop)**
> scoping of §10.2 was not pinned by any published value: an implementation that dropped the
> hop index from the preimage would compute one key for every hop and a relay at hop 1 would
> treat a hop 0 envelope as its own replay. The `hop_index = 1` value is published here and
> is different, which is what makes the scoping testable.

### Vector 7 — the outer header on the wire (172 bytes)

The outer header of the common route, serialized as §2.7.1 prescribes:

```text
outer_header = 97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3bd06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815010500034859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf486057e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c80000000000000000
```

which decodes as:

```text
97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a   route_id
7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b   message_id
d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815   layered_route_root
0105                                   protocol_version = 0x0105 (v1.4.2 onward)
0003                                   hop_count = 3
4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605   dest_ephemeral_public
7e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c8   route_nonce (the source's per-route-instance nonce, §2.1)
0000000000000000                       freshness_witness = 0 (the per-route counter)
```

The header is **172 bytes**: 32 + 32 + 32 + 2 + 2 + 32 + 32 + 8. There is no
`route_commitment` field: the commitment does not travel on the wire (§2.6 Route
Commitment, §2.7.1). There is no `transport_vector_root` field either: the route-level
transport binding is not on the wire, because no single hop can check it (§2.7.1).

The `message_id` and the `freshness_witness` in this header are **the pair a conforming
source emits for counter 0 of this route** (Vector 11): the message id is the §10.1
digest and the witness is the counter itself. The message id is a **keyed** digest — see
§10.1 for why — so **no peer can recompute it**, and this section states no recomputation
rule. What a peer can check is the _witness_, against the relay's own high-water mark.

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
hop_record_0 = 00000202020202020202020202020202020202020202020202020202020202020202140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b79ccc232c2ea66e3da557e464d603076135d6b7644ba223db151ef242483497e4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b00000000000000000000000000000000000000000000000000000000000000008d78f58e7b5c1eec893ba48edea69a0b540e806bddf519a38391ebdfe62283541ff5680e9599e0e95e5546f1c3d72940dc28162d9d13aa8440eec7406ffdda2d5290c95b91d5b0e3ea75eee09aac0a0a48269506ade3f5ef2187cd449fc0e523cb05a41f5d2b7b4b72f102c2ccde949a000000000000000000000000000000008713ef3ae53832952a03612417825505bc1d5a2884c9aea5063ef9997a95693f
```

The `hop_mac` in that record is

```text
hop_mac = 8713ef3ae53832952a03612417825505bc1d5a2884c9aea5063ef9997a95693f
```

and it is computed over the preimage of §3.1 step 2k, whose last two fields are **hop 0's
payload blob as received** (928 bytes: the AEAD ciphertext of
`record[1] || blob[1]` followed by its 16-byte tag) and the 128-byte `encrypted_next_hop`
field. The blob is:

```text
blob_0 = 619d82856bb4b5e79200b5ee3151f8dcd80ab15b395c11b4bcbd5fa773e45a91e999f7c0027ffac760f35ced8ba5e5bc565b84b89634d30728bcf6e22862c9d0f0537244ea8f1c99cbfba09b9c4924e2468620e524c26a8239083cb56f209f8b91e9f693b83797d1a0436797ea000f01a8ff953e0ce1642ee8966261014c2994e183c71b0c4e1771a8c6861bb42dfaae4d1090559978e9d8c498c76fbd3a84e4464df9b6defd9b18f037bce52f6ed88c13b1c5b14edcdd4ffc6b98588e0ba80c820cc92273083c68fe36fbafb3feb6a0213728ec679d201e510b9fa1c7a3bfaf26588d8be3e0f9f71dd2be305b802bf399a0d5aad9f0de0ddf1365bad3d7500ffba76b67f3c7daad63e484e36f230ba3623b6c53131114b8e6b331ecbb1f8c75e5f0a04d0ff1396df5c86693504016c6f13220ec1de240fcfaee212f31e3a458a06c27de94133f276967d2132eff34d468e4ad1f99e0e88159ace9331c9d32e2a2c08a55c6178637961104f3e5545a6e2bbfe499e810fde4d3c255169ef8f7edc4feceb23572adfb6eb9d2b1606f34e47fbe22139e5179c503b955e55d7083252af002da481defcfc17395fcc61075c618bc536d5d7a5c548c0ca2288603891aaaf150b0e5599af484d78b56fe6d4e691aaf78e332dacb4700b3e321326c74557eb17e12c39977aa73d40324dc89791433f457a569a25780a1bb595ea5cbb495794b9ff8b1f36c544aa9b2c474df9527c84bf49764584f1c562279d26e27679d7ae38d620aef279c6faa9e3e873e1b2c1ae0533be4d4c653fc9a350ad74a9e96d02eb0ebf003cdb8467dbfb0e850e98ec4fef5cb34d60ad4b45401941767d1abb0ead039a626c8d8fbc04d7fd6e5b39cf4d27e10b5cab6ba294fd73e149945dcfa95fe7f67ca2683a14e67660223a006cd1c26b7b9dcd819af78cf44037b5bbca86160c14103a2e8f922b5845c7c67d4a375cb3959b4e251d8c7429f98bea0e423559098f80b33bb8d1cb6c7e7440b2ccc21b47b25c12b27b06d4aaba3c9615789063f3616f8e0454073342ed3b1c49167356dc455f962e7a10960d585f76c8e3231f3cafbd87d0ba0c30378ae9e86892821c3d8143022d93a588a66ba11da8b86200d5e95027cec1a6a1868545928b46965dd79b568ee2fc2aeb7ef1d7b039a8498664e6bcfa07c64ca2484360b3c289e60540dd626f7f971a90e9fd2878f6fba99a63ea469cac11b32db505821e798a132c8be8a329c574fab5fbfaf9b5e896de619c71b52a170cccc3375851ed6d6848be62c57b7179c56d6942d7292b92b
```

The blobs of the other hops, for completeness:

```text
blob_1 = 86acda87f68a2d9f32b8e6bc8e656b6f2b59de8873242323d5ecd1816e7d3777b64eb8033c6e41d77e0b8ca22d6226184bd16fa5e9f2b2011251e6d1460dd3bea8113471c8b299c0ad43cfdf55e52710b2cc73ad9024d609807d57b72dd146f3e50c850c4137ecb33574b3ba413e703eed8b6388a3d4d4c19eb9c6ed194405b1eb6ca17116d59ea27a0f3ed0fe463042326bdc9e0761eebdc755adceea08571a104195d1a80798fbbc36391f6754b2b6edc16d81efc73df82d47a0e6bd976eda9c94986ef6adcc4da96ad5910fbf9f62f5b47aadf5fc31f50e87e2993006849e6f1b7e1bf445246e3033f292cb00fbd1d3cd32abe90b885e7273e8d6786e797eb736ee449d2b22edf31ec4df46570c3c8b31cc7ba419738498e52a13e19e9a2692e832d3fc58882283732e878d5599f05933e8edaecb4d680fbba60983de26adc8d0520567374be2292e6183ac74e8c3fc355153a8bcba48f3bdf7abc587f532a30ed46fa3a70b1ec4bc54034f6fb924c4dfa27621e226edc828ec936e67c32e5c269e6b5474b43fce975c3a4d36cc1d566bbf0879cf866faa69fbd01ef62b9c445d9e543e2625bb30dd40664fe20606207dc4026ea2baa3df9ecf26c959bfabcb20b674ecf59115de165548f6747fdbcfc104fddd6eff8bcaea6ca8e3ed2ae081a349a5a8859e6eae1afc90f08b0bee562487550270038fd051b239cf5731cf9fc19424546562d2704ef1ac7f4f31fa7e5369ac93ab8ae4a18e7b3613bee6864432e77f2d3c71c2506a0cb1ced6
blob_2 = 55d91d2ac946d5eb37549012d29d4d0d8fb4efa170cfd286caa83210470f864372346710e9da80c042e0e6bf39f6a06057e7725c5d35460fff3046842de4fca99ef807af4e488a63e54b9fbf92012b97d4af4c7fa37a2ff925fe26a4c2a095e9f50c58e12b085436ae1083cc954ce138005be897e0580963e4f4b0030e4cb78eed7eabb35ce29baa354fca16de03558bc31f458801e14691af049bc8283c7de498fb12052965b3076c01574706627196a288c6511318594df7c480d1
```

and the other two hop records:

```text
hop_record_1 = 000103030303030303030303030303030303030303030303030303030303030303030d80efa730f03253af3523e7017b9809b7cc66204865e8c24dbeca7b41a2b469a321a5eb8a19555ca59190cf2c7722c4cc3f68c5f64bcf777080916e500e035a644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f4437c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b000000000000000000000000000000000000000000000000000000000000000045a7ce82a5552d55ff145c6b3ed2fefa292e0e15a6f724d9e95a62c6255adf5952a7b31a0b01fb5bf55b4db2cf69c77fe8f1b3ec5339754ed0bcc56ad6f616efbf93d3f7436f7ba37ef9e8c9da2fd43027b0b3240650ec18eb3167cd2363b00bd7b8d77eaa20543211cb0084fd0b3bb500000000000000000000000000000000bc52f6dcb10c621a7ff234ca9afab8bbb3eba4d3f3d2baccdfc5fe06c3876a15
hop_record_2 = 000204040404040404040404040404040404040404040404040404040404040404040f3255645fcfcfe2c8047294042837e8817eeb7895595cef449798fa73e5456b8365c8e1fe69ca35ce8cd4a5e7770e05880f6e25986610c630f0aeed60839b2d8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310cb3cfa7e2d74328960e13d5c539244f7d3612cd86fc881fbf1e2f533e2422829b00000000000000000000000000000000000000000000000000000000000000008734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e30179700000000000000000000000000000000251acf1c8ddc56a03e04133e9a3499f53723ff98b48eb5fe151967f1273e6fa9
```

The whole envelope is `outer_header || hop_record_0 || blob_0`, which is
**1454 bytes** — and `320 + 370 × 3 + 24 = 1454`, as §2.7.5 requires.

### Vector 10 — the destination descriptor and the destination layer

The destination layer's plaintext is the `DestinationLayer` descriptor of §2.7.4 — the route
id, the message id, the destination's ephemeral public key and the layered route root travel
inside it, and **no** hop descriptor and **no** inclusion path do:

```text
destination_descriptor = 97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e08150000001800112233445566778899aabbccddeeff0102030405060708
                   (156 bytes = 132 + 24)
destination_layer_ciphertext = 7682988603af7a2bb56e4834d98b49d6d5788ffbcd015fb1fb921d9fb4c10f0685e4af0c450c586dffc94a74ab9449af72420b3aee9e45bfbe378ddb38c0a80435da0a78d91a13adb9628c06b276107e6cd32290d3f817f949c0825adc535056cbcd804e7c136d83868177106baea3b8791599599e0f2a0d7f35337c1b2d9d1cbcae0dbc7411ea4482c61f11ae7cde8d90099552b8c4387e5a3453ef262b195bdac42efd98155c255f8555ff
                   (172 bytes = 156 + 16)
```

The destination opens it with `dest_key` and `nonce_destination` (Vector 3) and the AAD
`aad_destination`, and then checks the descriptor's `route_id`, `message_id`,
`dest_ephemeral_public` and `layered_route_root` against the outer header's copies.

### Vector 11 — message identifier generation

`message_id = BLAKE3-keyed(source_onion_secret, "ocrypt:onion:v2:message_id" || route_id ||
counter(u64 BE))`
(§10.1 Message identifier uniqueness — a **keyed** digest under the source's secret; the
unkeyed `BLAKE3-256` form that earlier revisions of this section printed yields
`fce95df84f55cdfbce7e0985a6838402286a92b571cf9895e83380649fe162a4` for counter 0 and matches
no published value), for the common route:

```text
counter = 0  message_id = 7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b
counter = 1  message_id = bec2c5d2fb3b96d16d4256e8fcfa7696f12770de1d2bfda70fd747758acecad0
counter = 2  message_id = 598097d09615f09db93772cc9094513453d02b2060ab82a8bc4bffd7a6649a9b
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

> **v1.4.5.** The `X x 32` shorthand of this section means **one byte repeated 32 times**:
> `A0 x 32` is `0xA0` repeated 32 times, `02 x 32` is `0x02` repeated 32 times, and so on.
> (v1.4.3 gave the shorthand only by example, for values that also appear in hex elsewhere,
> so `A0 x 32` was never defined. The reading above is the one the published roots were
> computed under, and it is now stated rather than inferred.)

The transport vector roots here are **given**, as they are in no other vector: this vector
pins the **tree shape**, not the §2.7.2 encoding. A source that applies §2.7.2 to the
transport vectors of this route computes different roots, and therefore a different root and
a different route id — which is exactly the padding-rule hazard this vector exists to pin.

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

### Vector 13 — the carrier ceiling and `MAX_PLAINTEXT`

> **v1.4.5.** v1.4.3 published `MAX_PLAINTEXT` as the single number 61974, with no derivation
> and no vector, and the suite exercised `hop_count = 3` only. `MAX_PLAINTEXT` is a source-side
> **MUST** (§2.7.7) computed from another RFC's table, so it is now published as a table, for
> three carriers and three route lengths.

`MAX_PLAINTEXT(route) = min over the route's hops i of ( carrier_max_payload(i) - 282 - (320 + 370 * H) )`
(§2.7.7), with `DOT_OVERHEAD = 282`. The carriers are RFC-0850's **byte-valued** ceilings, taken from §8.5 and the platform table
together (§2.7.7); the table lists the
**three whose ceilings bind** — the two with the smallest finite byte ceilings and the largest
finite one. The rest of RFC-0850's carriers are either **Unlimited** (Webhook,
NativeP2P, QUIC and TCP — no bound at all, so they are omitted from the `min`), carry a
ceiling that **excludes them at every permitted hop count** — **Twitter** at ~206 bytes,
**Bluesky** at ~221, **BLE** at 244, **LoRa** at 256 and **IRC** at 512 are all below the
1342-byte threshold at `H = 2` and therefore at every `H` — or state their ceiling in
**characters** rather than bytes, which this RFC's bound does not use (§2.7.7). **A negative value
means the route is inadmissible** and the hop MUST be excluded by route selection before the
route is committed — the rule is stated in §2.7.7 and the exclusion is per hop count.

```text
carrier ceiling   H = 2      H = 3      H = 8
    2000 (Discord)     658        288       -1562   (inadmissible at H = 8)
    4096 (Telegram)   2754       2384        534
   65536 (Matrix)    64194      63824      61974
```

**One cell in this table is negative, and that is the point.** v1.4.3's exclusion rule
compared a carrier's ceiling against the **two-hop** overhead (1342 bytes) regardless of the
route's length, so Discord's 2000-byte ceiling passed the rule and then produced a negative
`MAX_PLAINTEXT` for an eight-hop route, with no rule for what a source does with a negative
budget. §2.7.7 now states the threshold as a function of the route's own `H` — 1342 bytes at
`H = 2`, **3562 bytes at `H = 8`** — and states that a **negative** `MAX_PLAINTEXT` means
the route is inadmissible and the hop is excluded first. (v1.4.9 said "two rows in this table
are negative"; exactly **one cell** is negative — the other eight are positive.)

A carrier with **no finite ceiling** (RFC-0850's two tables list Webhook, NativeP2P, QUIC and TCP as "Unlimited")
imposes no bound and is omitted from the `min`; if every hop on a route is unbounded, the
source's own payload limit governs.

## Alternatives Considered

| Approach                 | Pros                               | Cons                             | Decision                          |
| ------------------------ | ---------------------------------- | -------------------------------- | --------------------------------- |
| Tor-compatible protocol  | Existing tooling                   | TCP-only, no multi-transport     | Rejected                          |
| Signal-style ratchets    | Strong forward secrecy             | Centralized relay infrastructure | Rejected                          |
| Nostr NIP-59 (gift wrap) | Simple, federated                  | No multi-hop, limited privacy    | Insufficient                      |
| Mixnet (Loopix)          | Strong traffic analysis resistance | High latency, single-transport   | Partially adopted (cover traffic) |
| Garlic routing (I2P)     | Bundled messages                   | Complex, high overhead           | Rejected                          |
| Custom single-hop proxy  | Simple                             | No anonymity                     | Rejected                          |

**Decision:** ORR combines layered encryption with multi-transport overlay routing and
deterministic route selection over heterogeneous social carriers. **It does not claim forward
secrecy or destination authenticity** (§3.3, and the list in §What This Protocol Does Not
Do), and it does not claim resistance to traffic analysis or to a global passive observer.

## Implementation Phases

### Phase 1: Core Onion Construction (Months 1-3)

| Task | Description                                                                                                                                                                          | RFC Dependency |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------- |
| 1.1  | Implement `OnionRoute` struct with DCS serialization                                                                                                                                 | RFC-0850       |
| 1.2  | Implement `OnionHop` struct with encrypted fields                                                                                                                                    | RFC-0853       |
| 1.3  | Implement layered encryption (ChaCha20-Poly1305)                                                                                                                                     | RFC-0853       |
| 1.4  | Implement session key derivation (BLAKE3 keyed extract-and-expand, §4.1)                                                                                                             | RFC-0853       |
| 1.5  | Implement nonce construction (deterministic)                                                                                                                                         | —              |
| 1.6  | Implement onion construction (source side)                                                                                                                                           | —              |
| 1.7  | Implement onion peeling (relay side)                                                                                                                                                 | —              |
| 1.8  | Write unit tests for encryption/decryption round-trip                                                                                                                                | —              |
| 1.9  | Write integration tests for 3-hop onion                                                                                                                                              | —              |
| 1.10 | Implement the **keyed `message_id`** and the per-route-instance `route_nonce` (§2.1, §10.1)                                                                                          | —              |
| 1.11 | Implement the source's **durable per-route message counter** and its high-water mark, persisted **before** the envelope is emitted (§10.1, A4, A12)                                  | —              |
| 1.12 | Implement the relay's **per-(route, hop) high-water mark** and its bounded, deterministically evicted **replay cache**, written only **after the layer opens** (§3.2 step 15, §10.2) | —              |

**Deliverables:** Core onion construction, encryption/decryption, unit tests.

### Phase 2: Route Construction and Transport (Months 3-6)

| Task | Description                                                                                                      | RFC Dependency |
| ---- | ---------------------------------------------------------------------------------------------------------------- | -------------- |
| 2.1  | Implement DRS-based onion route construction                                                                     | RFC-0856       |
| 2.2  | Implement diversity maximization in route selection                                                              | RFC-0856       |
| 2.3  | Implement `RouteCommitment` generation/verification                                                              | —              |
| 2.4  | Implement multi-transport onion forwarding                                                                       | RFC-0850       |
| 2.5  | Implement transport fallback logic                                                                               | —              |
| 2.6  | Implement mission-scoped `OnionDomain`                                                                           | —              |
| 2.7  | Write route construction tests                                                                                   | —              |
| 2.8  | Write multi-transport forwarding tests                                                                           | —              |
| 2.9  | Enforce the **two-hop minimum** and the **carrier-ceiling exclusion** for the route's own hop count (§2.7.7, §8) | RFC-0856       |

**Deliverables:** Route construction, multi-transport forwarding, mission domains.

### Phase 3: Cover Traffic and Privacy (Months 6-9)

| Task | Description                                                                                                                                                                     | RFC Dependency |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------- |
| 3.1  | Implement cover envelope generation                                                                                                                                             | —              |
| 3.2  | Implement constant-rate cover traffic                                                                                                                                           | —              |
| 3.3  | Implement proportional cover traffic                                                                                                                                            | —              |
| 3.4  | Implement the cover traffic **rate** (§6.2) — **no timing model and no jitter** (§6.3)                                                                                          | —              |
| 3.5  | Implement `RelayForwardProof` generation                                                                                                                                        | RFC-0860       |
| 3.6  | Implement recursive relay proof aggregation                                                                                                                                     | RFC-0860       |
| 3.7  | Write tests for the cover traffic's **rate** (§6.2) — **not** traffic-analysis-resistance tests, which this protocol does not provide (§What This Protocol Does Not Do, item 3) | —              |
| 3.8  | Write indistinguishability tests                                                                                                                                                | —              |

**Deliverables:** Cover traffic, relay proofs, tests for the cover traffic's rate.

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
| `crates/octo-network/src/orr/types.rs`            | `OnionRoute`, `OnionHop` (delete `encrypted_payload_fragment`; `encrypted_next_hop` is 128 bytes, and its doc comment at `types.rs:75` mislabels the contents as "96 plaintext + 16 MAC + 16 padding" — the first 96 bytes are **ciphertext**, not plaintext), the outer-header and destination-descriptor types of §2.7, `RouteCommitment` (the `layered_route_root` and the transport binding), `TransportVector`                                                                                                                                                                                                                                               |
| `crates/octo-network/src/orr/route.rs`            | Carrier selection: the carrier-ceiling filter and the `MAX_PLAINTEXT` computation of §2.7.7; route rotation must re-key and re-publish the route commitment                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/src/orr/cover_traffic.rs`    | Cover traffic must be an onion of the same shape, not a bare payload; the replay helper must use the §10.2 replay key. **Its `ORR_EXECUTION_CLASS_TABLE` must also be corrected**: it maps "Onion construction" to Class C, where §RFC-0008 Execution Class Mapping makes route construction Class A, and it maps "Cover traffic generation" to Class C, where this RFC classifies the cover **rate** as Class C and states that there is no cover-traffic timing model to classify                                                                                                                                                                               |
| `crates/octo-network/src/orr/error.rs`            | Add the **thirteen** variants §2.4 defines and the code does not have: `UnsupportedProtocolVersion` and `MessageIdCollision` (since v1.3.0), `Oversize`, `MalformedEnvelope`, `CommitmentFailure`, `InvalidSharedSecret`, `DescriptorFailure` and `HighWaterStateLost` (since v1.4.7), `GatewayIdMismatch`, `InstructionDecryptionFailed`, `InvalidInstructionBlock` and `TransportVectorMismatch` (since v1.12.0), and `DestinationDecryptionFailed` (since v1.13.0) — and wire them to the drop paths. **Corrected in v1.15.0**: this row said "the two v1.3.0 variants", which was the state at v1.3.0 and named five where thirteen are missing               |
| `crates/octo-network/src/orr/mod.rs`              | Module root: export the wire-format types and the version constant `0x0105`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/src/ocrypt/onion.rs`         | **Remove.** A dead, incompatible parallel onion implementation with zero call sites, using the forbidden `"ocrypt:onion:v1"` / `"ocrypt:onion:nonce:v1"` domains and a 32-byte HKDF output buffer truncated to a 12-byte nonce (the nonce width is right; the **domain labels** are not). It is the source of the "two different protocols" finding                                                                                                                                                                                                                                                                                                               |
| `crates/octo-network/src/ocrypt/mod.rs`           | `hkdf_blake3`: replace the `assert!` panic path with a fallible return, and document the construction as BLAKE3 keyed extract-and-expand rather than RFC 5869 HKDF (§4.1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `crates/octo-network/src/drs/mission_routing.rs`  | The duplicated `orr:hop_session:v1` session-key derivation must be replaced by the RFC's own family                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `crates/octo-network/Cargo.toml`                  | Dependency rationale comments for the Layer A primitives, and the **`zeroize` dependency that §3.3 Key Freshness requires and that the crate does not yet have** — this is an **addition** of a Layer A dependency, not a rationale fix for an existing one                                                                                                                                                                                                                                                                                                                                                                                                       |
| `crates/octo-network/tests/orr_onion.rs`          | Transcribe §Test Vectors as an executable suite: the wire-format and instruction-block vectors (Vectors 7 to 10), the exit-hop vectors (Vectors 2b and 4), **the middle hop's key material (Vector 2c)**, the **mission-id-bound route id (Vector 1)**, the **per-hop replay key (Vector 6)**, the **legacy rejection assertions (Vector 4)** and the **carrier-ceiling table (Vector 13)**. The suite must also cover the **coverage gaps §Test Vectors names**, or record in the test file that each gap is deliberately uncovered                                                                                                                              |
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
- **F10: Envelope length hiding** (added in v1.4.0, with the correction of the §Security
  Considerations row that had claimed a padding mechanism this RFC never specified). The
  envelope's length is `320 + 370 × hop_count + payload` and is visible on the wire, so
  the payload length is public. A fixed-size envelope class — the payload rounded up to a
  bucket, with the padding inside the encrypted descriptor — would close it, at the cost of
  bandwidth.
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
- **F12: The destination's recognition of a cover envelope** (added in v1.4.5, after the
  round-10 vectors lens found that v1.4.0's `CoverEnvelope` comment described a "cover flag"
  that this RFC never specified). A cover envelope is, in this revision, an ordinary envelope
  on a cover route (§6.1) with **no cover-specific field**; the destination therefore cannot
  tell a cover envelope from a real one. Two mechanisms are possible and this RFC does not
  choose between them: the destination is told which route ids are cover routes (which tells
  the destination about the source's traffic volume, and so trades cover traffic's
  unlinkability against the destination's ability to discard covers), or the destination
  simply **delivers cover envelopes as if they were real messages** (which preserves
  unlinkability and costs the destination the work). The choice changes the protocol's
  observable behaviour, so it needs its own adversarial review and a wire-version bump.
- **F14: Binding the transport vector's `domain_id` and `censorship_score` to directory data**
  (added in v1.4.7, after the round-12 cross-RFC interface pass found that two of the five
  fields the pinned `transport_vector_root` is computed over have **no published source** in
  RFC-0851 or RFC-0860, and that a third — `bandwidth_class` — has a `u16`/`u8` width
  conflict with RFC-0851). v1.4.7 states the provenance that exists, fixes the width rule, and
  declares the two fields source-local on the grounds that nothing off the wire depends on
  them. Binding them to the gateway directory would make the root — and therefore the route
  id — a function of published data rather than of the source's own choices, which is a
  stronger and more auditable property. It changes the source's inputs, not the wire, but it
  would need its own adversarial review because it would make two sources' route ids
  comparable in a way they currently are not.
- **F15: A burst model for cover traffic** (added in v1.4.7, after the round-12 operator
  lens found that §2.5's `CoverPolicy::Burst { sensitivity }` has **no defined behaviour**:
  §6.3 states in terms that this RFC specifies no burst model and no detection threshold, so
  the variant's `sensitivity` field has no meaning. v1.4.7 states that the variant selects
  **no cover traffic in this revision**, which is the honest answer, and a burst model — what
  counts as a burst, over what window, and what `sensitivity` scales — would need its own
  review, because a burst detector that fires on an adversary's traffic is itself a
  side channel.

- **F13: A relay-enforced mission domain** (added in v1.4.5, after the round-11 pass found
  that section 7's requirement — "routes within one mission domain MUST NOT be routable from
  another domain" — had no mechanism, and that the `domain_key`, `min_trust_score`,
  `min_transport_diversity` and `cover_policy` fields of `OnionDomain` were consumed by
  nothing). v1.4.5 states the three properties the protocol actually provides (key scoping
  by the `mission_id`, selection entropy from the `domain_key`, and the source's own
  enforcement of the thresholds) and narrows the claim to them. If a relay is to **refuse**
  another domain's traffic, the envelope must carry something that identifies the domain —
  and a domain identifier on the wire is itself an unlinkability cost, because a relay that
  can read it can group a source's envelopes by domain. That trade-off needs its own
  adversarial review and a wire-version bump.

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

**What the cover traffic does, and what it does not (corrected in v1.6.0).** It emits
envelopes on a **cover route** — a second, separate route instance with the **same
`hop_count`** (§Operational Requirements) — at a **rate** specified per domain (§6.2). That rate gives a source a way to
**emit traffic when it has none**, so that the **absence** of messages is not by itself
evidence of inactivity.

**It does NOT make real and dummy traffic indistinguishable, and it does NOT frustrate
traffic analysis.** There is **no timing model and no volume equality** (§6.3), there is **no
jitter**, and the cover route's length differs from the live route's. The §What This Protocol
Does Not Do section, item 3, **governs over this FAQ**. (v1.4.9 said here that "cover traffic
makes real and dummy traffic indistinguishable, frustrating traffic analysis" — the very claim
round 14 withdrew from the Threat Model and the Security Considerations, in a section the
withdrawal never reached. A summary that survives the withdrawal of a claim is the defect
round 14 found in six places, and this was the seventh.)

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
| 1.4.1   | 2026-11-21 | **Round 6 — two independent lenses over v1.4.0 (wire and layering; cryptographic soundness): 45 findings, 2 CRITICAL / 9 HIGH / 16 MEDIUM / 18 LOW, all closed here.** **§10.2 and §Security Considerations — the header-coverage statement is corrected**: the hop MAC covers the header's `route_id`, `message_id`, `freshness_witness`, `layered_route_root` and `hop_count`, so only the `route_nonce` and the `dest_ephemeral_public` are outside its coverage — v1.3.x's statement, which named four fields, was the v1.3.x text and asserted the exact exploit v1.4.0 closed. **§3.2 step 10 — the hop MAC's preimage is enumerated in full**, in procedure order, because the v1.4.0 text restated only part of it and a peer following the procedure literally would have computed a different MAC and dropped every honest envelope. **§3.2 step 6 gains a third part — the MESSAGE-ID CHECK**: a peer recomputes the `message_id` from the header's `route_id` and `freshness_witness` and drops the envelope if they differ. The binding between the two values is now in the procedure, not only in §10.1, and the destination performs it too. **§3.2 step 15 — the exit's length check is corrected**: the exit can check that the destination layer is at least 148 bytes, and cannot check the exact length, because the payload length is a field of the descriptor the exit cannot open; the destination checks it. **§3.2 step 3 and step 15 — the relay's checks are stated precisely**: the relay reads the whole fixed header but uses only five of its fields; the relay hop's blob length is the remainder of the plaintext. **§3.2 step 11 — the ordering of the mark advance is stated**: the mark is advanced before the commitment and layer checks, and the cost falls only on the sending source, because the route id is bound to one source's route instance. **§Test Vectors — the two stale values are corrected**: the Common inputs' `message_id` was the pre-`route_nonce` value and Vector 1's negative half published the pre-`route_nonce` route id; both are now the values the v1.4.0 preimage produces, and every other vector reproduces byte-for-byte under an independent re-derivation. **§6.1 — the cover traffic's namespace is corrected**: a cover envelope is an ordinary envelope and its `message_id` is the §10.1 digest of its own route id and counter, so the separation comes from the cover route's own `route_nonce`, not from a second digest — the earlier requirement of "its own salt and label" would have made every conforming peer reject every cover envelope. **§10.1 — a counter rewind MUST be detected**: the source keeps a durable high-water mark of the counter and refuses to emit on a route whose restored counter is below it; the counter store's bound and pruning rule are stated. **The claims are corrected where they were still the v1.3.x text**: the summary, the threat model's relay-key row, the threat coverage table's forward-secrecy row, the design goals G1 and G4, the global-passive-adversary row, the route-id row of the determinism requirements, the Tor comparison in the compatibility section, implementation phase 4.4, and the `zeroize` dependency's rationale. **§2.1's `OnionRoute` struct gains the `route_nonce` field**, the §Implicit Assumptions Audit gains A11 and A12 for the nonce and the counter mark, §Error Handling gains the rows for the counter rewind, the message-id mismatch and the commitment failure, and the stale `§2.7.3` cross-reference and the two stale `in v1.3.0` sentences are corrected. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.4.2   | 2026-11-21 | **Round 7 — two independent lenses over v1.4.1 (wire and layering; cryptographic soundness): 30 findings, 1 CRITICAL / 10 HIGH / 12 MEDIUM / 7 LOW, all closed here.** **The CRITICAL: the exit relay can replace the payload.** The destination layer is keyed by the destination's static key and the source's ephemeral, so anyone holding the destination's static public key can mint a layer the destination opens; the exit relay holds it, holds `mac_key[exit]`, assembles the final wire form and can rewrite the header's `dest_ephemeral_public` because the hop MAC does not cover it. The round-7 lens demonstrated it with a proof of concept. The construction's real property — **confidentiality against the relays, no authenticity at all** — is now stated in §3.3, and §2.3, the roles table, §Security Considerations, §Threat coverage and §Adversary Analysis are corrected to match; the destination's replay set is recorded as writable by an unauthenticated party; the remedy is F11 in §Future Work. **The exit hop is excepted from the 'header tampering cannot produce an accepted envelope' claim**, which survives in three places — including a closure row this document wrote itself in round 5 — and is corrected in all three. **The `transport_vector_root` encoding is pinned here, byte for byte**, with the divergence from RFC-0856 §5.3's route-level Merkle root named: the two share a name and are not the same object, and leaving the encoding undefined was an interoperability failure, not a degraded check. **The minimum `hop_count` is 2**, because at one hop the single relay is both entry and exit and holds the source's transport peer address and the destination; the header's range, §3.4's bounds and §2.7.7's carrier arithmetic follow. **Deterministic route selection is recorded as an unlinkability cost** in §2.3, in the threat model and as assumption A13. **The relay's mark is keyed by (`route_id`, `hop_index`)**, and a retransmission is stated to be a replay rather than a retry — a source that resends must allocate a new counter, a new `message_id` and a new key set. **§6.3's cover-traffic requirements are rewritten** to the three properties the document delivers, with timing, size distribution and route construction listed as not delivered. **The `route_nonce`'s vacuous 'auditable' claim is deleted**, its MUST is made absolute, the determinism table's column is renamed and its rows answered consistently, and the clock claim is qualified by the replay cache's age-based eviction. **The live code defects are eight, not five**: no AAD at all, no destination layer, and the missing MAC preimage fields join the five already enumerated. **The wire lens's findings are closed too**: the MAC preimage's enumeration now includes the domain label, §3.1 step 0c uses §10.1's `message_id` construction, the replay section's step references follow the procedure's new third part, the review ledger gains the missing rounds, the assumptions are numbered in order, and the route expiry error is scoped to the source, the only party that can know the epoch. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.4.3   | 2026-11-21 | **Round 8 — two independent lenses over v1.4.2 (wire and layering; cryptographic soundness): 19 findings, 2 CRITICAL / 7 HIGH / 5 MEDIUM / 5 LOW, all closed here.** **The CRITICAL the review introduced and the review caught.** v1.4.2 pinned the `transport_vector_root` encoding in §2.7.2, but the test vectors still took the roots as given inputs (`A1`/`A2`/`A3 x 32`) — so the pinned encoding and the vectors contradicted each other, a source using the vectors' own transport vectors would compute different roots, and **no conforming implementation could reproduce a single published value**. v1.4.3 derives the three roots from the vectors' transport vectors and republishes every value that depends on them, and the wire version is `0x0105` — the move to `0x0105` happened in v1.4.2, and v1.4.3's keyed `message_id` is the third wire change under that version (§Compatibility). **The CRITICAL the review found: the anti-replay namespace was forgeable.** The `message_id` was an unkeyed digest of two public values, so anyone who had seen one envelope could compute the message id of any counter, derive the hop's session key from the relay's **public** key, and build an envelope whose hop **MAC verifies** while its payload blob is garbage. Under the v1.3.x ordering — which advanced the relay's high-water mark as soon as the MAC verified — that envelope poisoned the victim's mark and dropped every later envelope on that route: **one forged envelope, a permanent denial of service**. The same forgery pre-empted the destination's duplicate set. v1.4.3 makes the `message_id` a **keyed** digest under `source_onion_secret`, so the namespace cannot be minted by an outsider, and moves the replay-key insert and the mark advance to **after the layer check**, so a forged blob never writes the relay's state. The peer-side recomputation rule is **withdrawn** — a keyed digest cannot be recomputed — and the document says so. **§3.2's peel procedure is renumbered** and the two MAC-preimage enumerations are checked against each other field for field. **The minimum `hop_count` of 2 is propagated** to §2.6, §2.7.7, §8 and the error table, and §2.3's invariant is stated precisely — what the protocol hands a relay, and what a gateway-directory lookup does and does not reveal. **The live code defects are thirteen, not eight**: the route id derivation omits the layered route root, the `route_nonce` and the label, the layered route root is a flat hash rather than the Merkle tree, there is no all-zero shared-secret check, there is no replay state in the onion path at all, and the hop record has no inclusion path. **The exit relay's payload substitution is now in §Summary and §Adversary Analysis**, and the §Threat coverage's stale version labels, the destination rows' parentheticals, the unkeyed-MAC citation, the assumptions audit's A11 and the transport-root table row are corrected. Status remains **Draft**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |

| 1.4.4 | 2026-11-21 | **Round 9 — the re-derivation and direct pass over v1.4.3: 10 findings, 2 CRITICAL / 1 HIGH / 5 MEDIUM / 2 LOW, all closed here.** **Both CRITICALs were the v1.4.3 amendment's own changes, printed in one place and not in another.** **Vector 7's published outer header carried `protocol_version = 0x0104`** — the v1.4.0 byte — while §2.7.1 and §2.7.6 have mandated `0x0105` since v1.4.2; the vector is regenerated at `0x0105` and its decode listing corrected. **The `message_id` construction was restated as an UNKEYED digest in three places** (§3.1 step 1c, §10's Identifiers bullet, Vector 11's caption) while §10.1's normative rule — the fix that closed the forgeable anti-replay namespace in v1.4.3 — is a **keyed** digest under `source_onion_secret`; all three restatements now print the keyed form, and Vector 11 records the unkeyed value that matches nothing. **§Error Handling loses the row that mandated the withdrawn peer-side message-id recomputation rule** and states the consequence — no relay and no destination can verify the header's `message_id`. **§6.1's cover-traffic text** no longer refers to a peer-side recomputation that does not exist. **Thirteen stale §3.2 step cross-references** left by the v1.4.3 renumbering are corrected (the route-commitment check is step 13, not 14; the next-gateway read is step 12, not 13; the layer check is step 14, not 15; the replay-state write is step 15, not 11; the freshness and replay-cache checks are steps 6a and 6b, not 6b and 6c). **The move to `0x0105` is attributed to v1.4.2 and v1.4.3 together**, in §2.7.1, in the version history and in §Compatibility, instead of to one or the other. **§10.1's own revision labels** are corrected (the keyed digest and the withdrawal of the peer-side recomputation rule both landed in **v1.4.3**, not v1.4.2), and **two paragraphs in §10.1 that had lost their opening** are given their lead-in back. **The stale version labels** — the one in §Adversary Analysis ("revision 1.4.0"), the threat coverage's ("as of v1.4.2") and its preamble's ("this RFC (v1.3.0)") — are corrected, and **§2.4's `ForwardSecrecyViolation` variant** now says what it guards (key **scoping**, not key **erasure**), so its name is not read as a claim of the forward secrecy §3.3 withdrew. **The wire version does NOT move**: v1.4.4 changes published values and prose, not the protocol, so `protocol_version` stays `0x0105` and no migration entry is required. Status remains **Draft**. |

| 1.4.5 | 2026-11-21 | **Round 10 — the vector suite as an executable conformance suite, and the internal numeric and cross-reference sweep: 40 findings, 1 CRITICAL / 1 HIGH / 26 MEDIUM / 12 LOW, all closed here.** **The CRITICAL was structural, not cryptographic: the section Adversary Analysis was a broken table** — its five-question row was unterminated mid-sentence, the code-defect enumeration of the thirteen live defects spilled out of the table as loose prose with items 6 to 13 run together mid-sentence, and one statement was repeated verbatim. The table is terminated properly, the enumeration is moved into its own subsection with one line per defect, and the repetition is removed. **The HIGH was a bound that contradicted itself: section 10.2 said 65536 routes is at most 2 MiB of high-water state while stating the mark is per (route, hop) at 42 bytes per entry** — 2.75 MiB for a single-hop-per-route relay and up to 21 MiB in the worst case. The 2 MiB figure was the replay cache's, quoted from two paragraphs later. The bound is corrected and the number of routes is now the normative limit, with the byte figure derived. **Three cross-RFC mis-citations are corrected against the other RFCs:** RFC-0850's per-carrier ceiling table is **section 8.5**, not 3.3, and BLE is **244** bytes rather than 512, and **Webhook and QUIC are Unlimited**, so the largest _finite_ ceiling is 65536 and the min in MAX_PLAINTEXT is taken over finite ceilings only. **RFC-0860's section 6 is the Trust Registry**, not the forwarding proof (3.1) or the recursive aggregation (5). **RFC-0856's section 5.2 TransportVector has no domain_id, no priority and no bandwidth_class**, and a u32 censorship_score where this RFC has a u8 — a type divergence the document named only at the level of the root. **The carrier-exclusion rule is computed for the route's own hop count** (1342 bytes at H=2, **3562 at H=8**) and MAX_PLAINTEXT is stated never to be negative; the whole table is published as **Vector 13**. **The suite's coverage gaps are closed or stated:** hop 1's key material is published (Vector 2c), the all-zero **mission_id** is exercised by publishing the route id of the same route with mission_id = AA x 32, the **replay key's per-hop scoping** is published (Vector 6), and **Vector 4's rejection assertions now assert the legacy rejection** the vector is titled for. **Vector 4's prose contradicted its own bytes** — it omitted three fields the hop MAC preimage has carried since v1.4.0 — and the enumeration is now the full one. **The undefined cover flag is withdrawn**: it occurred once in the whole document and was never a field of any structure, so it is not part of the format and the question it raised is carried to Future Work as **F12**. The document's housekeeping is corrected too: the Merkle level-0 range is exclusive of hop_count, the minimum relay-hop plaintext is 518 bytes, the protocol version is the header's fourth field, the route id is not recomputable by an outsider, the withdrawn message-id rule has no residual sentence, and the KDF family table is exhaustive again. **The BLUEPRINT sections the earlier lenses never read are corrected**: the lifecycle table's replay trigger, the roles table's relay knowledge, the determinism table's message-id row, section 2.3's count of what is public, the architecture diagram, and the **implementation plan, which had no task for the source's durable counter, the relay's high-water mark and replay cache, the keyed message_id, the route_nonce or the two-hop minimum.** Every published byte reproduces from the text under an independent implementation, and the new values were verified the same way. **The wire version does NOT move**: v1.4.5 changes published values, validation rules and routing rules, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |

| 1.4.6 | 2026-11-21 | **Round 11 — the implementer's simulation: 35 findings, 0 CRITICAL / 6 HIGH / 19 MEDIUM / 10 LOW, all closed here.** **The round read the RFC as a specification to be implemented rather than as a protocol to be analysed**, and found a class none of the earlier rounds had. **All six HIGHs are places where two halves of the document disagreed, or where a rule had no mechanism behind it.** **Section 7's domain requirement had no mechanism**: one sentence, no enforcement, and four struct fields consumed by nothing — and the sentence was too strong, because the protocol stops a domain's traffic being _opened_, not _carried_; v1.4.6 states the three properties actually provided, narrows the claim to them, and carries the stronger requirement to Future Work as **F13**. **Section 10.2 stated the replay-state write point two ways** — its pseudocode and its bullet said after the MAC verifies, while section 3.2 step 15 and the lifecycle table said after the layer opens; the stale copy was the one with the security consequence, and it is corrected. **The persisted counter's meaning was never stated**: v1.4.6 fixes the convention as _the record is the value in use, and a value that is in the record is spent_. **MAX_PLAINTEXT ran its min over the wrong carrier set**: a hop's vector names that hop's _forwarding_ transport, the full onion travels on the source-to-entry link, and no hop's vector names that link — so the formula is conservative rather than exact, and the source is now required to check the envelope against the ceiling of the transport it is about to use to reach the entry relay. **The fallback-transport procedure had nowhere to live**: the RFC has no field for a fallback list, so the procedure is the relay's transport policy, and route reconstruction via DRS is something a relay cannot do at all. **The counter's reservation was not required to be atomic**, so two concurrent emissions could take the same value and repeat the nonce — rule 5 now requires the reservation and the durable write to be one atomic operation. The MEDIUMs and LOWs close the rest: the destination's duplicate-set insertion point, the relay's minimum-length floors, the onion's dependence on the carrier's framing, section 2.6's commitment-verification sentence against its own table, the cover-traffic constants and the CoverPolicy mapping, the epoch's definition and the expiry check's placement, the diversity scores' provenance, domain_id's preimage, the hop_count-to-hop-list binding, the transport-vector-root check, the error enum against the error table, the two undefined error triggers, and the residue — flags, sequence, the section 2.2 struct's order, the zero-length payload, the timestamp's clock and the all-zero route id. **The wire version does NOT move**: v1.4.6 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |

| 1.4.7 | 2026-11-21 | **Round 12 — the operator's view, and the cross-RFC interface pass: 34 findings, 1 CRITICAL / 12 HIGH / 19 MEDIUM / 2 LOW, all closed here.** **The CRITICAL was introduced by round 11's own closure**: the cover-policy mapping table named a variant `Adaptive` while section 2.5's enum says **`Burst`**, so the table covered a variant that does not exist and did not cover the one that does. It is the first defect in the loop that a previous round's _closure_ introduced rather than a previous round's _amendment_, and the lesson is recorded: **a closure may not introduce a name, a variant, a field or a constant the text did not already contain.** **The interface pass found the round's structural finding**: RFC-0858's `TransportVector` — the struct the pinned `transport_vector_root` is computed over — matches neither RFC-0851's `OverlayEndpoint` nor RFC-0856's `TransportVector`, two of its five fields have no published source anywhere, and a third has a width conflict with RFC-0851. **Section 5.2.1 now states the provenance that exists, fixes the width rule, and declares the two unsourced fields source-local**, with the reason that makes it safe: the root is on the wire, the route id is per source, and nothing off the wire depends on a value no peer can check. The operator's HIGHs are the parts of running the protocol that the protocol never mentions: **no key-management procedure at all** — no provenance, no rotation, no compromise runbook, no destruction rule — for a document whose own threat model calls relay-key compromise high and not mitigated; **no way to build a cover route**, because section 6.3 wanted different DRS inputs, section 7.2 made the domain key the sole selection entropy, and section 8 forbids randomness in selection; **no instrumentation**, with six drop outcomes named across four sections and none carrying a counter name, a label set, a severity or an alert condition, and two of them absent from the error enum; **no drain, upgrade or rollback procedure**, which the wire version cannot supply because 0x0105 covers five revisions that differ in rules and not in bytes; **no recovery procedure** for losing the relay's high-water store or the source's counter store, or for the directory changing under a live route; and **no bound** on the route-nonce used-set, the counter store, the destination's duplicate set or the in-flight envelope count. **A new section, Operational Requirements, collects all of it**: the values with their defaults and ranges, the cover route's construction, the key lifecycle for all three kinds of key material, the bounds and their loss procedures, the drop reasons with their normative names and metric identifiers, the upgrade and rollback procedure, and the capacity numbers. **The wire version does NOT move**: v1.4.7 changes rules, prose and the error enum, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |

| 1.4.8 | 2026-11-21 | **Round 13 — the relay and the destination, and the audit of round 12's own closures: 23 findings, 2 CRITICAL / 4 HIGH / 15 MEDIUM / 2 LOW, all closed here.** **Both CRITICALs are the same species: a rule the document states in one place and does not perform in the other.** **The transport-vector check was in the format section and not in the procedure** — section 2.7.3 requires the relay to hash the instruction block's transport fields and compare them with its own record's transport_vector_root, which is the check that discharges assumption A2 and stops a relay forwarding over a transport the route commitment never bound, and section 3.2's sixteen steps did not perform it. The check is now in step 12, with the hashing pinned. **The relay's length floors contradicted the exit's own minimum**: the floor table said the payload blob's plaintext must be at least 518 bytes, but the exit's blob is the destination layer, whose minimum is 148, so every conforming exit hop dropped every conforming envelope. The table now has two rows. **The HIGHs are the relay's and the destination's missing decisions**: the relay had no hop-index range check (the variant existed, no step raised it, and step 14's exit test had no defined outcome for an out-of-range index), the relay's two AEAD opens had no AAD stated (an implementation could have opened with an empty AAD, which is what the shipped code does), the destination's duplicate set had no eviction rule and no entry format, and the destination never enforced the 65536-byte payload maximum although it is the only party that knows the payload's length. **The MEDIUMs answer what the relay forwards**: bytes, not re-serialized fields, and the relay must not check next_gateway against the next hop's record because that record is encrypted for the next hop. Also: the relay's gateway id is one of the ids it serves as, its mark store is durable, its eviction removes all of a route's marks, the replay cache ages by the witness against the route's mark rather than by a wall clock, and the destination must not reject on an out-of-range hop_count because the destination layer's AAD does not bind it. **The audit of round 12's closures found four defects in material written one round earlier**: a cover-route KDF label that section 4.1's exhaustive family table did not contain, the same label's length stated as 31 bytes when it is 28, a Burst cover-policy variant given a detection threshold that section 6.3 says does not exist, and capacity figures that understated the relay's worst case at 21 MiB rather than 2.75 MiB. **The wire version does NOT move**: v1.4.8 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.4.9 | 2026-11-22 | **Round 14 — the fresh-eyes lens: 19 findings, 1 CRITICAL / 11 HIGH / 5 MEDIUM / 2 LOW, all closed here.** **The CRITICAL was a claim that was false on the document's own terms**: section 10.2 told an implementer that the header's route_nonce was an **audit hook**, while section 2.1 states that three of the route id's preimage fields are never published, so **only the source** can recompute the route id and no auditor can. The two sections used the same word and reached incompatible conclusions, and section 10.2's version would have had an implementer build a key-management and policy surface for a check no third party can perform. Section 10.2 now says the route_nonce is **not** an audit hook. **The HIGHs were the document asserting properties its own body had already disowned, in six places**: the Threat Model's coverage table said cover traffic mitigates traffic analysis (it does not, and section 6.3 says so in terms), the claim that cover traffic hides the presence of real traffic was withdrawn, **jitter** was removed from every place that claimed it (including Implementation Phase task 3.4), the Summary's volume-analysis claim became a per-domain **rate** with no timing or volume equality, the Alternatives' "privacy properties no existing system offers" was replaced by the accurate combination claim, and the **global passive observer** was added to the Threat Model's exclusion list. **Three more HIGHs were the same defect wearing different clothes**: COVER_RATIO's specified range of 0 to 100000 did not fit the **u16** that carries it, so half the range was unrepresentable and an implementer would have clamped silently (the range is now 0 to 65535, in section 6.2, in the Operational Requirements table and in section 2.5's field comment); section 7.2's **MUST** that domain_key be the source's sole entropy input to route selection was unsatisfiable, since this RFC does not specify the DRS input set (A13) and RFC-0856's selection is not required to accept a domain key (it is now a SHOULD); and the cover-route construction had **no terminating case**, because it relied on a domain_key swap the selection may not consume, so its difference assertion could never succeed and its prescribed remedy produced the same list again (the cover route MUST now have a different hop_count, a difference guaranteed by construction). **The MEDIUMs and LOWs**: the drop taxonomy's three lists are reconciled and each is declared normative for a different question, the oversize drop is split into its source-side and relay-side forms, section 6.3's stale cover-route statement points at the Operational Requirements, the replay cache's two incompatible eviction rules are reduced to **one** and ORR_REPLAY_WINDOW is counted in **messages** rather than in time, the cover traffic is stated to be **off by default** (both knobs default to 0), section 2.7.3's topic sentence says "this hop" as the payload does, G6 is marked a **design target** rather than a conformance requirement, and the cover overhead target names **one** quantity with the conversion given once. **The structural closure is a new normative section, What This Protocol Does Not Do**: six of this round's findings were the same shape, and the cause was that there was nowhere to point to. The new section is the **single authoritative statement** of what ORR does not provide and **governs over any summary, goal or threat table elsewhere in the document**. **The wire version does NOT move**: v1.4.9 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.5.0 | 2026-11-22 | **Round 15 — the conformance-test lens, and the audit of round 14's own closures: 18 findings (2 CRITICAL / 4 HIGH / 11 MEDIUM / 1 LOW), plus 3 more from the audit, all closed here.** **Both CRITICALs gave an implementer two incompatible rules.** **The cover-rate formula omitted its own unit's scale**: section 6.2's `cover_rate = max(MIN_COVER_RATE, real_traffic_rate * COVER_RATIO)` never divides by 10000, while the same section defines COVER_RATIO in **basis points** with 10000 = 1.0x, so a domain configuring 15000 emits 15000 times the real rate and a test written from the formula asserts the wrong value for every configured ratio. The formula now divides by 10000, and the rounding is stated as floor. **The destination's duplicate-pair insertion was defined twice, incompatibly**: the prose said the pair is inserted after the destination's steps 1 to 5 have passed, that is, only immediately before the payload is delivered, but the duplicate check is step 6 and sits between them, so an implementation that inserted after step 5 found the pair already in the set at step 6 and rejected every envelope it accepted. The insertion is now step 7 of its own and section 10.1 states the same position. **The HIGHs are a missing registry and two false statements about the document itself.** **There was no registry of reason names**: v1.4.7's prose promised a normative list below, the table below had seven rows, the ten-name list it referred to lived in section Compatibility's changelog, `decryption_failure` was absent from the table, `descriptor_failure` was in neither list, and the InvalidHopIndex drop had no name at all. There is now one registry of **thirteen** reason names, each with its actor, its section 2.4 variant and its metric identifier, and a stated rule for how a name is formed. **OrrError has eighteen variants, not nineteen**, as the document said in two places. **MAX_PLAINTEXT was "never negative"** while Vector 13 publishes -1562 for Discord at H = 8 and gives a negative value a defined meaning, so the value may be negative and the sentence now says so. **Section 4.1 said every derivation uses a label as both the salt and the leading bytes of the info string**, while six of the derivations it tabulates are prefixed hashes with neither, so an implementer following the prose would have run the route id, the route commitment, the hop leaf and the replay key through HKDF-BLAKE3 and derived different route ids, roots and MAC preimages. Section 4.1 now distinguishes the family's two kinds of member and names all six prefixed hashes. **The MEDIUMs and LOWs**: the largest constructible envelope is 65254 bytes, not the arithmetic 68816 (section 2.7.7 caps the payload at MAX_PLAINTEXT, whose largest value at H = 8 is Matrix's 61974), and the CPU target now uses the constructible figure; the epoch's duration is "not specified by this RFC" in sections 2.1 and 9 and "at least 1 hour" in the Operational Requirements table, so the two sections now point at the table and the table's untestable MUST became a SHOULD; section 3.4's single replay-state row conflated the high-water store (65536 routes, at most 524288 pairs) with the replay cache (65536 entries) and is split; the destination receives four header values plus the descriptor, not three things; DescriptorFailure's `check` values are enumerated as the step number, its doc comment covers steps 1 to 5, and section 3.2 says which variant each rejection raises; the length-floor drops now raise MalformedEnvelope and the Error Handling table has a row for a truncated envelope; section 10.1's citation of a nonexistent "destination step 0" now names the preamble; and Vector 13's "two rows in this table are negative" is one cell. **The audit of round 14's own closures found three more defects in material written one round earlier**: round 14 claimed the global passive observer had been added to the Threat Model's exclusion list and it had not (the list's first entry still conflated a passive observer with an adversary controlling the relays); round 14 claimed section 6.3's stale cover-route statement had been corrected and it had not (v1.4.9 corrected the Operational Requirements' quotation and left the sentence); and the withdrawal of the cover-traffic claims missed two places, the Security Considerations' Size analysis row and its Volume analysis row. The audit also found that the Determinism Requirements still said the replay cache's eviction reads a clock, because round 14 changed the eviction rule in section 10.2 without updating the determinism section. **The wire version does NOT move**: v1.5.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.6.0 | 2026-11-22 | **Round 16 — the single-source-of-truth lens, the attacker lens, and the audit of round 15: 16 findings (1 CRITICAL / 3 HIGH / 10 MEDIUM / 2 LOW), plus 4 more from the audit, all closed here.** **The CRITICAL was a closure of round 15's own that was false on the document's terms**: v1.5.0 published "the largest constructible envelope is 65254 bytes" and said the arithmetic maximum of 68816 bytes "is not constructible", while section 2.7.7 says that when every hop on a route is unbounded the protocol maximum of 65536 bytes applies, so the 68816-byte envelope **is** constructible. There are **two** maxima, one per kind of route, and the document now states both. **The HIGHs**: section 4.1's family table restated the route id's preimage and got it **wrong** — four of the preimage's eight fields, in the wrong order — so an implementer building from the table derived different route ids, keys, nonces and MAC keys, and every envelope was dropped at the peer's hop MAC; the table now gives the label and points at the section that defines the bytes, and carries the rule that a preimage is normative where it is defined and nowhere else. The cover route's construction required a **different `hop_count`**, which guaranteed the difference but made every cover envelope a multiple of 370 bytes away from every real envelope and handed the observer a length oracle; the cover route now has the **same `hop_count`** and is a **separate route instance** with a fresh `route_nonce`. And `min_trust_score` was pinned to a 0-to-1000 scale that does not exist — RFC-0860's composite is `raw_score * stake_multiplier / 1000` and composites to 1188 in RFC-0860's own worked example — so the entire permitted range filtered nothing; it is now in RFC-0860's composite points. **The MEDIUMs and LOWs**: the hop MAC covers five of the header's eight fields and the document said two were uncovered; rewriting the `route_nonce` is a no-op rather than a denial-of-service vector; the relay's hop-count bound violation was bound to the source-side `InvalidRouteCount` and to the reason name `malformed_envelope`, so one name covered two conditions, and it now raises `InvalidHopIndex` with the reason name `invalid_hop_index`; the carrier-exclusion threshold had two inequalities that disagreed at equality, and there is now one rule with one inequality (a ceiling **at or below** `DOT_OVERHEAD + ONION_OVERHEAD(H)` cannot carry an H-hop onion with any payload and MUST be excluded); section 4.1's ephemeral row did not say that the destination's ephemeral uses 0xFFFF in place of the hop index, and an implementer deriving from the registry would have failed every message at the destination's AEAD; the cover-overhead target had two numbers and now has one — at most 30 percent of the total, i.e. `COVER_RATIO` at most 4285 basis points; the Class A mapping called the route commitment a consensus-verifiable proof while section 2.6 says it is verified by no one; the Adversary Analysis pointed at revision 1.4.4 and its five answers were re-checked; section 5.2 and section 5.2.1 disagreed about `domain_id`'s provenance and section 5.2 was corrected; and section 2.1 now says what `entry_gateway` and `exit_gateway` are — the route's endpoint ids, which are not the hop records' `relay_gateway` fields. **The audit of round 15's own closures found four more defects in material written one round earlier**: the section 4.1 closure's restated preimage was wrong; the envelope-maximum closure was false; the registry was right in structure and incomplete in coverage; and the determinism closure did not reach the Operational Requirements section, which still quoted the pre-closure sentence about the replay cache reading a clock. The audit also found that round 14's withdrawal of the cover-traffic claims had still missed the FAQ. **The wire version does NOT move**: v1.6.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.7.0 | 2026-11-22 | **Round 17 — the wire-byte and crypto-binding audit: 7 findings (1 HIGH / 3 MEDIUM / 3 LOW), plus 5 more from the audit of round 16, all closed here.** **The bytes are clean, and the round says so.** Every offset in the header table sums, the header is 172 bytes, the hop record 354, the instruction block 96 and its encrypted form 128, the destination layer 148, and the assembly formula 320 plus 370 times H plus the payload reproduces for every permitted H. About sixty published vector values were recomputed independently — all three hop MACs, the blobs, the instruction ciphertexts, the destination layer, the outer header, the Merkle roots and paths, the route ids, the message ids, the replay keys, the commitment and all nine MAX_PLAINTEXT cells — and every one reproduces exactly. There is no key-and-nonce reuse, and every preimage is unambiguous. **The HIGH was a consequence stated wrongly in the section a security reviewer reads first**: the Security Considerations' header-tampering row said that rewriting an uncovered header field makes the AEAD fail, so the envelope is dropped — true for none of the three fields, since rewriting the route_nonce is a no-op, rewriting the dest_ephemeral_public fails at the destination's AEAD after the whole route is traversed, and rewriting the protocol_version is caught by the version gate. The row contradicted section 10.1 and the Compatibility entry, both of which round 16 had already corrected. **The MEDIUMs**: the protocol_version is bound by no key, no MAC and no AAD, so the version gate is a cleartext gate that an active attacker can trip with two bytes and no key material, and the downgrade it exists to prevent is not protected either — section 2.7.6 now says a peer MUST NOT treat the version field as an authenticated statement; section 3.1's step 2k, which defines the preimage, still named one field as outside the MAC's coverage where section 10.1 names three; and section 3.4's work bound said the source performs at most MAX_HOPS plus one AEAD encryptions, where section 3.1's steps give two times the hop count plus one — 17 at the maximum route, not 9 — and MAX_HOPS was defined nowhere. **The LOWs**: section 3.2's length-floor row gave a 670-byte read floor under a column headed Minimum length, where the smallest conforming envelope is 1060 bytes; the Compatibility entry cited a header analysis that section 3.4 does not contain; and the destination's ephemeral is separated from the hop ephemerals by a reserved value rather than a label, so section 4.1 now carries the rule that hop_count MUST NOT exceed 65534 while that separation is by value. **The audit of round 16's own closures found five more defects in material written one round earlier**: three places still said the route commitment is a function which any node can recompute and audit, after section 2.6 had established that no node but the source can recompute it; section 4.1's family table still restated the destination ephemeral's info string, the very restatement round 16's rule forbids; section 6.1's cover-envelope comment still warned about a length oracle after v1.6.0 had made the cover envelope the same length as a real one; the Operational Requirements still described section 7.2's domain_key rule as a MUST after round 14 had made it a SHOULD; and the cover domain key's preimage was restated in section 4.1. **The wire version does NOT move**: v1.7.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.8.0 | 2026-11-22 | **Round 18 — the quotation sweep: 17 findings (0 CRITICAL / 6 HIGH / 7 MEDIUM / 4 LOW), plus 4 more from the audit of round 17, all closed here.** **The HIGHs were four statements the document's own body contradicted, and one that contradicted the document's own registry.** **Section 2.3 said a relay learns the previous hop's gateway id from the cleartext hop record, and section 2.7.2 says the opposite** (this correction was **recorded but not applied** — see the round-20 record, which applied it in v1.10.0) — the record of hop i+1 travels inside hop i's payload blob, so a relay sees its own record and, after peeling, the next hop's record, and no other. The false claim was carried in six cells of section 2.3's knowledge table, and section 2.3's knowledge-isolation invariant was resting on a premise the format does not support; the invariant holds for a different reason, and the section now says which. **Section 10.1 said a rewritten route_nonce means the envelope is dropped by the AEAD, while section 10.1's own table twenty lines above said the rewrite is a no-op** — round 17 had already corrected the same claim in Security Considerations, a section that cites 10.1 as its authority. **Section Error Handling asserted that three variants were not in section 2.4's enum at all and that the enum must be extended with them**, but v1.4.7 had added all three, and the bullet also mis-cited the descriptor-failure range as steps 1 to 4 where the enum and the registry say steps 1 to 5; what is outstanding is the implementation, not the specification. **Section Dependencies said RFC-0860 is listed above with the Requires block, and it was in neither block.** **Section 4.1's two-kinds-of-member discriminator did not classify the table it describes** — the two rows whose salt column reads label truncated to 32 B are family derivations, and the AEAD AAD prefix row is not a derivation at all, so the family has four kinds and the discriminator now classifies every row. **And section Capacity planning attributed a measurement basis to section Performance Targets that section Performance Targets does not state**: the per-hop CPU target's 1024-payload-byte basis now sits in the row that states the target. **The MEDIUMs and LOWs**: two places cited section 2.7.1, the outer header, for the destination layer and for the exit's knowledge of the destination's gateway id; item 6 of What This Protocol Does Not Do enumerated three unpublished preimage fields where section 2.1 relied on it for five; section 10.1's heading said the other uncovered field in a document whose own table lists three; the review record's ONION-R4-5 closure quoted the salt-column marker wrongly; the Threat coverage table's verification column was labelled as of v1.4.4; and section Compatibility's two migration subsections still asserted the version-pinning MUST that no longer holds. **The audit of round 17 found four more defects in material written one round earlier**: section 10.1 still said the version gate is what protects it after section 2.7.6 said nothing protects it, and its account of the three uncovered fields is now a table with one row per field; section Capacity planning bounded the high-water store at 65536 route-hop pairs where section 3.4 bounds it at 65536 routes, and called 2752512 bytes 2.75 MiB when it is 2.625 MiB — the same wrong figure appeared in section 10.2 and in the round-10 review record; and RFC-0850 section 8.5 lists **four** carriers with no finite ceiling — Webhook, NativeP2P, QUIC and TCP — where RFC-0858 said two, which matters because a route over NativeP2P or TCP is as unbounded as one over Webhook or QUIC. **The wire version does NOT move**: v1.8.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.9.0 | 2026-11-22 | **Round 19 — the dependent-RFC sweep: 24 findings (2 CRITICAL / 9 HIGH / 9 MEDIUM / 4 LOW), plus 11 more from the audit of round 19's own closures, all 35 closed here.** **The two CRITICALs were both prescriptions in other RFCs that an implementer would have followed, and both would have produced a broken system.** **RFC-0853 §10 prescribed the key derivation RFC-0858 forbids** — the accepted substrate gave the recipe as HKDF-BLAKE3 over the **v1** labels with no message_id in the info string, where RFC-0858 §4.1 pins the **v2** labels and puts the message_id in every info string, so an implementer of the substrate would have derived different session keys, nonces and MAC keys and every hop would have failed to open. **And RFC-0850 §8.7.3's onion stream frame was structurally incompatible with the ORR wire format** — it carried only an encrypted layer plus a cleartext hop_index, with no 172-byte outer header and no 354-byte hop record, so a relay built to it could not read the route_id, the hop_count or the protocol_version, and could not verify the hop MAC, and its per-route bidirectional stream is wrong for a protocol whose hops are all different peers. **The HIGHs included a false security claim in the accepted substrate**: RFC-0853 §10 claimed forward secrecy, which ORR does not have — the hop agreement is ephemeral-static — and the claim is withdrawn. RFC-0853 §1.1's HKDF-BLAKE3 was RFC 5869's HKDF over HMAC-BLAKE3, the construction RFC-0858 says MUST NOT be substituted, and it is now the extract-and-expand construction. Two pairs of names collide across the stack — RFC-0856 §4.2's and RFC-0858 §2.1's route_id, and RFC-0850 §7.3's and RFC-0858 §2.6's RouteCommitment — and both are now marked as different objects. RFC-0858's Proof-of-Relay Integration named a carrier-envelope slot that RFC-0850 does not define, and the section now names the slot that exists (the GDP advertisement) and says plainly that the RelayForwardProof itself has no slot until RFC-0850 defines one. RFC-0856 §11.1's knowledge list hid a route length that is a cleartext header field, and RFC-0860's privacy table credited ORR's cover traffic as a traffic-analysis mitigation that ORR disclaims in three places. **The MEDIUMs and LOWs**: RFC-0858 said RFC-0850's envelope has a length field when the length is the transport frame's frame_len; its execution-class table classified a cover-traffic timing that does not exist and justified a Class B by configurable timeouts; it attributed all four Unlimited carriers to RFC-0850 §8.5 when NativeP2P and TCP live in the platform table; it cited NodeEnvelope::verify_version twice when RFC-0871 defines no such symbol; and it described RFC-0852 and RFC-0857 as onion-capable when neither specifies an onion mechanism. The architecture document's ORR section was a pre-v1.3 snapshot claiming forward secrecy and cover traffic as ORR's privacy properties, and the research snapshot asserted the two properties ORR disowns. **One defect the sweep found in RFC-0858 itself**: §9 required a route rotation to re-publish the route commitment, and §2.6 says the commitment travels nowhere and no peer recomputes it. **Five documents outside RFC-0858 are amended, each with a version bump and a history row**: RFC-0853 to 1.2.0, RFC-0850 to 1.4.0, RFC-0856 to 1.1.0, RFC-0860 to 1.2.0 and RFC-0855 to 1.1.0. **No envelope field, byte count, size, platform identifier or protocol version changed in any of them.** **The audit of round 19's own closures found eleven more defects in material written in the same round**: the round record said four amended documents where it amended five; RFC-0853's amended text named two keys (`instructions_key` and `payload_key`) that RFC-0858 does not have, where the protocol has one AEAD key and two nonces per hop, so an implementer would have derived three keys and every hop would have failed to open; RFC-0850's withdrawal of the per-route onion stream left a stale sentence behind that still described it, and left a stray code fence that rendered 1,070 lines as a code block; RFC-0856's amended sentence ended with a stray `tic).`; RFC-0860's task table carried the amendment note in a dependency cell and a blank line that split the table; RFC-0858's own Dependencies section still described RFC-0852 and RFC-0857 as onion-capable; RFC-0858's §6.2 still offered burst matching as a mechanism its own mapping table denies; the architecture document's line and file counts were wrong twice over; and the neighbour amendments' history rows cited RFC-0858 v1.8.0 where the round's result is v1.9.0. **The wire version does NOT move**: v1.9.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.10.0 | 2026-11-22 | **Round 20 — the closure-verification lens: 15 findings (0 CRITICAL / 5 HIGH / 5 MEDIUM / 5 LOW), all closed here.** **Every one is a round-19 closure written in one section and left standing elsewhere**, and two are newly wrong rather than merely incomplete. **Section 2.3 said a relay learns the previous hop's gateway id from the cleartext hop record, and section 2.7.2's hop record has no previous-hop field** — a relay at hop `i` receives `record[i]` and, after peeling, `record[i+1]`, and never sees `record[i-1]`. That sentence was **false in v1.8.0 and v1.9.0**: round 18 recorded the correction in its round record but **never applied it to the text**, so section 2.3 was byte-identical across three revisions, and round 19's amendments to RFC-0853, RFC-0856 and the architecture document then stated its opposite. Section 2.3 is corrected in this revision, and its two companion tables — section 3.2's per-hop knowledge table and section Roles and Authorities — carried the same false cells and are corrected with it. **Section What This Protocol Does Not Do item 8 still asserted the Proof-of-Relay slot that section Proof-of-Relay Integration now denies**, in a section that declares itself governing. **Section 4.1's conformance obligation still said RFC-0853's divergence was open and that "RFC-0858 does not amend RFC-0853 itself"**, contradicted by round 19's own amendment of RFC-0853 to v1.2.0. **RFC-0850's withdrawal of the per-route onion stream left the stream in four other places**, including a Phase 5 implementation task that prescribed the withdrawn protocol. Two closures were newly wrong: the Proof-of-Relay closure named a replacement slot RFC-0850 does not define, and the architecture document's replacement struct presented the hop record in wire order under the name `OnionHop`, dropping the "MUST NOT be serialised field-by-field" warning the same round was written to preserve. Section 2.7.7's carrier analysis now covers RFC-0850's platform table as well as its section 8.5: Twitter (~206 bytes) and Bluesky (~221 bytes) are below the 1342-byte threshold at every permitted hop count and are excluded from onion routes on the same grounds as BLE, UDP's 65535-byte ceiling leaves Matrix the largest finite byte ceiling so the published MAX_PLAINTEXT figures are unchanged, and a ceiling stated in characters is not a byte ceiling. The architecture document's line counts, which were stale twice over, are replaced by RFC versions. **The wire version does NOT move**: v1.10.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.11.0 | 2026-11-22 | **Round 21 — the propagation lens and a fresh-eyes correctness pass: 11 findings (2 HIGH / 5 MEDIUM / 4 LOW), all closed here.** **Round 20's fifteen closures all held** — the first round in twenty-one whose closures were all verified as applied — and the fresh-eyes pass then found **two HIGHs in the reason-name registry**. The rule that forms a reason name said a reason name **is** the section 2.4 variant's name in snake_case, and that "a name that is not the snake_case of a variant is not a reason name" — but `replay`, `mac_failure`, `decryption_failure`, `unsupported_version`, `counter_rewind` and `version_unsupported_source` are not the snake_case of any variant, so read literally the rule invalidated **six of the registry's own thirteen normative names** and an implementer had to choose between the table and the rule. The rule is now stated correctly: the registry governs, the snake_case derivation is the usual case, and the six exceptions are enumerated with their variants. And `HighWaterStateLost` carries a MUST to be exposed as a distinct signal while the exhaustive registry had no name for it — the registry now has **fourteen** names and the fourteenth is `high_water_state_lost`. Three further MEDIUMs: section 6.2 said "Gateways generate cover traffic" where the source does; section 2.7.4 said the destination receives "exactly four header values" where it receives the whole 172-byte header and uses five, `hop_count` among them; and section 3.2 step 4 said "the protocol bounds" without naming the range or the variant, while the registry and Error Handling both cite that step as where the hop_count bound is enforced. Four LOWs: Vector 4's "156-byte descriptor", the operational table's citation for the in-flight bound, and the registry's Actor column calling `unsupported_version` relay-only when the destination counts it too — which also falsified the registry's own actor count. The propagation lens found three more of round 20's own failure mode: the new carrier-coverage correction named three carriers excluded at every hop count when **five** are (LoRa at 256 and IRC at 512 are also below the 1342-byte threshold at H = 2), one citation still attributed all four Unlimited carriers to RFC-0850's section 8.5 which lists two, and four references named a neighbour's version the same round had moved on. **A positive result**: the pass re-implemented BLAKE3, section 4.1's extract-and-expand HKDF-BLAKE3, X25519 and ChaCha20-Poly1305 from this RFC's text alone and re-derived **all thirteen vectors byte-exactly** — every published value reproduced. The wire format and the vector suite are sound. **The wire version does NOT move**: v1.11.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.12.0 | 2026-11-22 | **Round 22 — the registry and operational-text lens: 12 findings (1 HIGH / 9 MEDIUM / 2 LOW), all closed here.** **Round 21's eleven closures all held.** The **HIGH** was that **four of section 3.2's drops had neither a reason name nor an `OrrError` variant**: the hop record's `relay_gateway` naming none of the relay's configured gateway ids, the **instruction block's** AEAD failing to open, the instruction block's 16 padding or 26 reserved bytes being non-zero, and the transport vector not hashing to the `transport_vector_root` in the relay's **own** hop record. The registry forbids inventing a name, so an implementer had **no compliant way** to count these four drops. Four variants and four names are added, section 3.2 names them at the steps that raise them, and the Error Handling table has a row for each — the instruction block's AEAD failure is a **distinct** condition from the payload blob's `decryption_failure`, distinguished by their AAD's purpose byte (`0x01` against `0x00`), and the transport vector's mismatch is distinct from `commitment_failure`, which compares the hop leaf against the **header's** root. The **MEDIUMs**: a fifth un-named drop (the transport vector's, now `TransportVectorMismatch`); the registry name `version_unsupported_source`, which **no rule raises**, **deleted**; the `replay` row's actor (the destination counts it too, under section 10.1's duplicate checks) and its citations; section 4.1's family table, whose obligation claimed an exhaustiveness it did not have — **five unlabelled BLAKE3-256 constructions** sit outside it — now scoped to the **labelled** derivations; the Adversary Analysis's 5-Question pointer, stale at revision 1.6.0 and now 1.12.0; the replay window's eviction predicate, which differed by **one** between section 10.2 and the Operational Requirements and is now exact (`m >= e + ORR_REPLAY_WINDOW`); `high_water_state_lost`'s metric identifier, which counted a **security event** as a discarded envelope and now has its own counter, `orr_high_water_state_lost_total`; and the **`freshness_witness`'s unaccounted leakage** — the source's per-route counter is in the cleartext and leaks a route's message **ordering**, which the keyed `message_id` does not, and no leakage account named it (section 2.3's public list, the Traffic Analysis row, assumption A10 and the Does-Not-Do list now do). The **LOWs** were two truncated sentences and the registry's own actor tally, now derived from the table. The registry has **seventeen** names and `OrrError` has **twenty-two** variants. **The wire version does NOT move**: v1.12.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.13.0 | 2026-11-22 | **Round 23 — the dry check: every round-22 closure verified and every registry citation checked against the section it names: 2 findings (1 HIGH / 1 MEDIUM), all closed here.** **Round 22's twelve closures all held** — the second consecutive round whose closures all verified — and every derived claim recomputes correctly (eighteen reason names, twenty-three enum variants, seven exception rows, the actor tally, and every dropping step of section 3.2 naming its variant and its reason name at the step). The **HIGH** was that **section 3.2 step 14 — the payload blob's AEAD open — named no variant and no reason name**: the step stated the open and went straight to the length checks, so the procedure carried no instruction for the protocol's most likely rejection, while the registry **cited step 14** as the home of `decryption_failure` and the Error Handling table had the row. The registry pointed at a step that did not contain the failure it claimed to locate. The **MEDIUM** was that the **destination's own AEAD open had no name at all**: the document describes **three** AEAD opens — the payload blob's purpose byte `0x00`, the instruction block's `0x01` and the destination layer's `0x02` — and named the failure of **one**. The destination's numbered steps all presuppose an open descriptor, and the `DecryptionFailed` row's actor is the relay. A new variant `DestinationDecryptionFailed { route_id }` and a new reason name `destination_decryption_failure` are added, the destination's procedure names them, and the registry now has **eighteen** names and `OrrError` has **twenty-three** variants. **The lesson: a registry's Where column is a claim about another section, and it must be checked against that section's text.** Round 22 checked that every name had a row; round 23 checked that every row's citation resolved, and two citations pointed at steps that do not contain what the registry says they contain. A drop that is **not written as a drop** is invisible to a search for unnamed drops. **The wire version does NOT move**: v1.13.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.14.0 | 2026-11-22 | **Round 24 — the citations, one level deeper: every registry in the document, and the Error Handling table audited against the registry and against section 2.4: 2 findings (1 MEDIUM / 1 LOW), all closed here.** **Round 23's two closures both held**, and every derived claim recomputes correctly (eighteen reason names, twenty-three enum variants, seven exception rows, the actor tally, and every section 3.2 step citation resolving). **The wider sweep found no other defect**: every `section 3.2 step N` citation resolves, every registry row's Where cell resolves and names the variant and reason name the row claims, every cross-RFC section reference is correctly attributed to a neighbour, all fourteen `ocrypt:onion:v2:*` labels are in section 4.1's family table and every table entry is used, and the carrier and wire-format arithmetic is exact - the 1342- and 3562-byte thresholds, the five excluded carriers, the 61974-byte MAX_PLAINTEXT, UDP's 65535 against Matrix's 65536, the 172-byte header, the 354-byte hop record, the 96 + 16 + 16 instruction field and the 320 + 370 times H envelope overhead. The **MEDIUM** was that the Error Handling table's **first row** - the relay's own hop index not below the header's `hop_count` - named `InvalidHopIndex` but **not** the reason name `invalid_hop_index`, which section 2.4 assigns to it explicitly, while the table's **other** `InvalidHopIndex` row (the header's `hop_count` out of range) does carry it. The table had two rows for one variant and the two rows disagreed, and the registry's `invalid_hop_index` row cites both conditions. The **LOW** was that the registry's `oversize` row's actor was "relay" while the Error Handling table has a **source-side** `oversize` row, and the registry's own citation - section 2.7.7 - is where that source-side rule lives. The actor is now "relay and source", the row's Notes say which is which, and the actor tally is recomputed: ten relay-only, two relay-and-destination, one relay-and-source, one all-three, two source-only and two destination-only. **The lesson extends round 23's**: round 22 built the registry, round 23 found that a registry row's citation could point at nothing, and round 24 found that a table can disagree with the registry about a row it shares with it. The check is the same in both rounds - take every normative row and ask what the other normative sections say about it. **The wire version does NOT move**: v1.14.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.15.0 | 2026-11-22 | **Round 25 — the code lens: every claim the RFC makes about the shipped code, checked against the tree: 8 findings (1 HIGH / 5 MEDIUM / 2 LOW), all closed here.** **All thirteen live code defects the RFC enumerates are live**, and the majority of the RFC's forty code claims were checked and **hold** - the RFC's characterisation of the substrate is sound. The **HIGH** was in the **test vectors**, not the code: **Vector 2c's published instruction block is 95 bytes, not 96**, because one `d2` byte pair is missing from its `domain_id`, so every field after it is shifted - the block parses as `priority = 0x0503`, `censorship_score = 0` and 25 reserved bytes, against the RFC's own prose "D2 x 32 / priority 5 / bandwidth 3 / censorship 3" and the normative layout of section 2.7.3. An implementer transcribing the published value would have built a 95-byte instruction block, and Vector 8's 96-byte block, which does match the code exactly, would not have reproduced beside it. The suite's headline claim that every published value reproduces from the text was false for it. The **MEDIUMs** were that the RFC's list of **what the code's error enum lacks** named **five** variants where **thirteen** are missing, seven rounds out of date; that the RFC's account of the shipped hop MAC wrongly said it does not cover the payload blob, when it does and what is missing is the blob's 4-byte length prefix; that the RFC put the non-constant-time MAC comparison in `construct_onion`, which performs no comparison at all, rather than in the relay-side `peel_layer`; and that the RFC pointed at the **dead, forbidden** `ocrypt/onion.rs` as the home of the RFC-canonical `ocrypt:onion:v2:*` derivation, which exists nowhere in the tree and has to be written. The **LOWs** were the AEAD's contradictory execution class - section 4.1 says Class B, the RFC-0008 Execution Class Mapping table says Class A - and section 4.1's claim that section Implementation Phases reconciles the code's class annotations, which mentions no execution class at all while the code's own ORR_EXECUTION_CLASS_TABLE has **two** entries that contradict this RFC. **The lesson**: a section that states a fact about something outside itself is not re-checked when the other thing changes, and this RFC's own review rounds are what changed it. **The wire version does NOT move**: v1.15.0 changes rules and prose, not the format, so protocol_version stays 0x0105. The corrected value is a **test vector**, not a wire field. Status remains **Draft**. |
| 1.16.0 | 2026-11-22 | **Round 26 — the vectors re-derived: every published value recomputed from the text alone: 1 finding (1 MEDIUM), all closed here.** **Every published value reproduces.** The whole chain was re-derived from the document's own text - BLAKE3, the section 4.1 extract-and-expand construction, ChaCha20-Poly1305 and X25519 - and every value matches: the three transport vector roots, the three hop leaves, the Merkle root, all three inclusion paths and the root recomputed from each, both halves of Vector 1, the keyed message id, the ephemeral publics and all three shared secrets, all three session keys with their six nonces and three MAC keys, the destination key and nonce, the keyed hop MAC, both replay keys, the diversity digest in both widths, the relay and transport hashes, the route commitment, the three instruction blocks decrypted from the published ciphertexts, the destination descriptor decrypted, both XOR assertions in the corrected construction and both in the legacy one, and all nine cells of Vector 13's carrier table. Two positive results worth recording: the **legacy** construction's negative half holds - the legacy payload and instruction ciphertexts XOR to the same value as the destination layer and the instructions plaintext, because the shared key and nonce make the keystream cancel, which is the defect v1.2.0 removes - and the **corrected** construction's two XORs **differ**, which is the same fact from the other side. The **MEDIUM** was about the RFC's **honesty**, not its protocol: section Test Vectors claimed that every value below reproduces from the text, and rounds 21 and 22 both recorded that claim as a **positive result**, yet it was **false for one vector for at least three revisions** while the claim was asserted as verified. Round 26 also **proved** round 25's correction is the right one rather than a guess - hop 1's published `encrypted_next_hop` decrypts to exactly the corrected 96-byte value, and the old 95-byte value does not decrypt to anything. **The lesson**: a claim that a suite was verified is itself a claim about the suite, and it goes stale exactly like any other. **The wire version does NOT move**: v1.16.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.17.0 | 2026-11-22 | **Round 27 — the historical-record lens: the version numbering, the round numbering, the per-round counts, and every statement the document makes about its own history: 7 findings (1 HIGH / 4 MEDIUM / 2 LOW), all closed here.** **The HIGH was that the Version History table carried two `1.15.0` rows that contradict each other** — an earlier draft of round 25's entry, saying "3 findings (1 MEDIUM / 2 LOW)" and written before the HIGH was merged in, left standing beside the completed entry saying "8 findings (1 HIGH / 4 MEDIUM / 2 LOW)"; the stale row understated the round by five findings and hid its worst one, and a reader of the version history would have read it. **The MEDIUMs**: the table was **not ascending**, because rounds 19 and 20 appended their rows at the bottom instead of inserting them, so `1.9.0` and `1.10.0` sat after `1.16.0`, while the mission asserted as a closed gap that the version history is ascending and complete; the record claimed **fifteen** `ocrypt:onion:v2:*` labels in section 4.1's family table where the table has **fourteen** (the fifteenth string a scan finds is the family wildcard itself); the mission's four round counts were stale by one round; and the document's rounds were counted **two ways**, the 2026-05-27 series and the 2026-11-20-onward series sharing the word round, so the section now states which series the table records. **The LOWs**: round 14's narrative gave two counts for the same set of prior rounds in one sentence, and the four "the wire format is confirmed sound for the twenty-seventh time" ordinals were literally false for the rounds that found wire defects. **What the sweep found sound**: the Adversary Review table is ascending with no gap, every per-round finding count agrees with the same round's Version History row and with the mission's table for every round from 5 to 27, every cited review artifact exists on disk, and the enum's twenty-three variants, the registry's eighteen names and the Error Handling table's 26 rows match every count the record asserts about them. **The wire version does NOT move**: v1.17.0 changes the document's own record, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.18.0 | 2026-11-22 | **Round 28 — the dependent-record lens: the neighbours' own statements about ORR, re-checked after eight revisions of the subject: 3 findings (3 MEDIUM), all closed here.** Round 19 amended five neighbour RFCs against RFC-0858 v1.9.0; eight revisions later three of their statements had gone stale, and every one had gone stale **because this RFC changed**. **RFC-0853 §10** said "RFC-0858 §4.1's family table is exhaustive", flatly — but v1.12.0 scoped that obligation to the **labelled** derivations, because five **unlabelled** `BLAKE3-256` constructions sit outside the table, so an **Accepted** substrate asserted an exhaustiveness the subject had withdrawn. **RFC-0853 §10 and RFC-0856 §11.1** both said they stated RFC-0858 §2.3's partition **exactly**, but v1.12.0 added a **third public fact** — the source's per-route message ordering, leaked by the cleartext `freshness_witness` — and neither listed it; RFC-0853's de-anonymization threat row did not account for it either. **The architecture document's** module table and diagram pinned RFC-0858 at v1.10.0, seven revisions behind, and RFC-0850, RFC-0853 and RFC-0856 each one behind, none moved when this loop's own amendments moved them; the document's file and line counts were checked and hold. **RFC-0853 is amended to v1.4.0 and RFC-0856 to v1.3.0.** **The wire version does NOT move**: v1.18.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.19.0 | 2026-11-22 | **Round 29 — the record's arithmetic: every per-round total checked against its own severity breakdown and against the round's own artifact: 5 findings (3 HIGH / 2 MEDIUM), all closed here.** The review record's own numbers did not add up. **Round 6's total was 43 where the truth is 45**: the crypto lens's artifact opens with "Counts: 0 CRITICAL, 5 HIGH, 9 MEDIUM, 9 LOW", which is 23 findings, not the 21 the record claimed, and the record's own combined breakdown, 2 CRITICAL / 9 HIGH / 16 MEDIUM / 18 LOW, is 45 — so the record contradicted both itself and the artifact, and had done since v1.4.1, twenty-three revisions. **Round 12's total was 36 where its artifact's own summary reads "34 findings: 1C/12H/19M/2L"** — the breakdown was right and the total wrong, wrong since v1.4.7. **The third HIGH was structural**: the narrative carried a duplicated, empty heading, `### Round 25 — the code lens`, appearing twice consecutively, and the narrative's rounds were not in order at all — 3 to 18 ascending, then 26, 27, 28, 25, 25, 24, 23, 22, 21, 20, 19 — because each new round's narrative was inserted where the author happened to be editing; the narrative now reads in round order. **The MEDIUM was round 25's breakdown**, which summed to 7 while its total said 8: the artifact's eight findings are F1 HIGH, F2 to F6 MEDIUM and F7, F8 LOW, so the breakdown is 1 HIGH / 5 MEDIUM / 2 LOW. Every per-round total in the record is now consistent with its own breakdown, with the lens sub-counts, and with the round's artifact. **The wire version does NOT move**: v1.19.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.20.0 | 2026-11-22 | **Round 30 — the mechanical check: the record's arithmetic, ordering and uniqueness turned into a linter, and the linter's first finding: 1 finding (1 HIGH), all closed here.** Round 29's lesson was that the defect class it had just closed was reintroduced by the round before it, and the only answer to that is to stop relying on a careful read. **`scripts/lint-orr-review-record.py` now checks the record**: the Version History's ascendingness, uniqueness and frontmatter agreement; the rounds table's ascendingness; the narrative's ordering, its duplicate headings and its empty headings; every per-round total against its own severity breakdown; and the three places the record states each round, the rounds table, the Version History and the mission, against each other. It has no baseline, because every finding it can report is a defect an edit introduced, and it is wired into the lint workflow as a **gating** step. **The linter's first finding was a HIGH that reading could not have caught**: the rounds table's row for **round 7** stated the **wire lens's ten findings** as the round's total and omitted the crypto lens's twenty entirely, so the row read "10 findings — wire 10 (0C/2H/4M/4L)" where the round had **30** findings, 1 CRITICAL / 10 HIGH / 12 MEDIUM / 7 LOW; the round's own narrative, the `1.4.2` Version History row and the mission's round table all said 30, and only the rounds table disagreed. The row was internally consistent, which is why no reader found it: the error was visible only by comparing the row with the other three statements of the same round. **The wire version does NOT move**: v1.20.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.21.0 | 2026-11-22 | **Round 31 — the mission's own rules: every requirement the RFC gained in rounds 20 to 30, and every count the mission states: 4 findings (2 HIGH / 2 MEDIUM), all closed here.** The mission is the document an implementer works from, and it is the other half of the specification's surface. The **first HIGH** was that the mission stated the reason-name registry's **exhaustive set** as **seventeen names** and **listed them**, omitting `destination_decryption_failure`, which round 23 added — while the same mission says **eighteen** elsewhere, so the mission carried two contradictory statements of an exhaustive set and the one written as a list was the wrong one; an implementer working from it would have exposed **no** reason name for the destination layer's AEAD open, one of the protocol's three AEAD opens. The **second HIGH** was that the mission still listed **`version_unsupported_source`** among the registry's names, the name RFC-0858 v1.12.0 **deleted** because no rule raises it — so the mission was telling an implementer to expose a reason name that must never appear on a dashboard. The **MEDIUMs**: the mission said "the KDF family table is exhaustive", the claim v1.12.0 scoped to the labelled derivations, which is round 28's finding in RFC-0853 verbatim in a document round 28 did not read; and the mission stated the registry's count in **five places with four different values** and the enum's count in **two places with two values**, with nothing saying which was current. The mission now states the registry's **eighteen** names, the enum's **twenty-three** variants, the family table's **fourteen** labels, the Error Handling table's **twenty-six** rows and the vector suite's **thirteen** vectors **in one place**, marked as governing, with the earlier counts marked as history. **The wire version does NOT move**: v1.21.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.22.0 | 2026-11-22 | **Round 32 — the archived record: the two archived ORR missions, and the statements they still make about this protocol: 8 findings (2 HIGH / 4 MEDIUM / 2 LOW), all closed here.** The loop had audited the RFC's own record, the neighbours' records, the mission's rules and the code. What remained was the **archived** record of the work that built the code, and it is where the most damaging falsehoods had been left. **The HIGHs were two claims asserting security properties this protocol does not have.** Mission 0858's acceptance criteria still read "**Forward secrecy via ephemeral X25519 keys per session**" — a property this protocol does not have: the hop agreement is **ephemeral-static**, so a relay's static key compromise exposes that relay's **past and future** hop layers (§3.3, §What This Protocol Does Not Do item 1). The identical claim was withdrawn from RFC-0853 in v1.2.0. And the same criterion still names the **`v1` KDF domains** that §4.1 **forbids by name**, with an info string that has **no `message_id`**. Its Implementation Notes still say "Each relay knows ONLY: previous hop, next hop, local relay instructions", which is false in **both** directions: a relay does **not** learn the previous hop's gateway id (the correction round 20 made) and it **does** observe the source's per-route message ordering through the cleartext `freshness_witness` (the public fact round 22 added). The **MEDIUMs and LOWs**: the cover traffic claimed "indistinguishable from real traffic", a replay protection described as DOT's envelope authenticated data, and "`OrrError` enum with **all** error variants" ticked when the shipped enum carries ten of twenty-three; and mission 0858a's note "**Route rotation prevents long-term traffic analysis**", a security claim this protocol does not make. **Both missions are amended** with a correction block that leaves the original text as the record and states what is no longer true, with citations. **The wire version does NOT move**: v1.22.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |
| 1.23.0 | 2026-11-22 | **Round 33 — the developer-facing record: the networking implementation guide, and the cost model this RFC states about itself: 3 findings (1 HIGH / 2 MEDIUM), all closed here.** The **HIGH** was inside this RFC: **the Cost Model in §Economic Analysis contradicted the protocol's own normative defaults**. It printed `onion_relay_cost = base_relay_cost * hop_count * (1 + cover_traffic_ratio)` and said "`cover_traffic_ratio` is the percentage of decoy traffic (**default 20%**)" — while §6.2, §Operational Requirements and §Summary all state that both cover knobs **default to 0** and that a default deployment emits **no** cover traffic at all. Three things were wrong in one sentence: the **name** was not the protocol's (`COVER_RATIO` is), the **unit** was wrong (the protocol's ratio is in basis points, not percent), and the **default** was wrong in the way that matters — it **switches cover traffic on**. The cost model now names the protocol's own constant, in its own unit, with its own default. The **MEDIUMs** were in `docs/07-developers/networking-implementation-guide.md`: its ORR module tree named **`construction.rs` and `peeling.rs`**, files that exist in neither the tree nor this RFC's §Key Files to Modify, omitted `onion.rs`, `session.rs` and `types.rs`, and put `OnionHop` in `route.rs` where it lives in `types.rs`; and its config example set `cover_traffic_ratio: 0.20`, propagating the cost model's wrong default into an operational configuration. **The wire version does NOT move**: v1.23.0 changes rules and prose, not the format, so protocol_version stays 0x0105. Status remains **Draft**. |

## Related RFCs

- RFC-0850 (Networking): DOT — deterministic envelope format, transport abstraction
- RFC-0851 (Networking): GDP — gateway discovery for relay selection
- RFC-0852 (Networking): DGP — gossip propagation (a future integration point; RFC-0852 specifies no onion mechanism)
- RFC-0853 (Networking): OCrypt — cryptographic primitives (X25519, HKDF-BLAKE3, ChaCha20-Poly1305)
- RFC-0854 (Networking): DPS — ZK proof integration for relay verification
- RFC-0856 (Networking): DRS — deterministic route selection for onion construction
- RFC-0857 (Networking): DOM — overlay mempool (a future integration point; RFC-0857 specifies no onion mechanism)
- RFC-0860 (Networking): PoRelay — cryptographic relay proof generation

## Related Use Cases

- [Privacy-Preserving Query Routing](docs/use-cases/privacy-preserving-query-routing.md)
- [Decentralized Mission Execution](docs/use-cases/decentralized-mission-execution.md)
- [Agent Marketplace](docs/use-cases/agent-marketplace.md)
- [Verifiable AI Agents DeFi](docs/use-cases/verifiable-ai-agents-defi.md)
