---
title: "RFC-0853: Overlay Cryptography (OCrypt)"
status: Accepted
version: 1.7.0
created: 2026-05-25
updated: 2026-12-18
authors:
  - CipherOcto Core Team
related:
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0852 (Networking): Deterministic Gossip Protocol
  - RFC-0102 (Numeric): Wallet Cryptography
  - RFC-0009 (Process): Identity Management
---

# RFC-0853: Overlay Cryptography (OCrypt)

## Status

Accepted — Ratified v1.7.0 (2026-12-18)

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

Overlay Cryptography (OCrypt) defines the cryptographic model for CipherOcto overlay networking.

OCrypt provides:

- Sovereign overlay identity (platform-independent)
- Deterministic cryptographic envelopes
- Transport-independent encryption
- Mission-scoped trust domains
- Forward secrecy via ephemeral session keys
- Replay-safe signatures
- Onion-capable relay encryption
- Multi-hop confidentiality
- Deterministic canonical cryptographic boundaries

The core invariant: **External platforms MUST NEVER be trusted for confidentiality, authenticity, ordering, or integrity.** All trust exists ONLY inside the CipherOcto cryptographic layer.

## Dependencies

**Requires:**

- RFC-0850 (Networking): DOT — envelope format
- RFC-0851 (Networking): GDP — gateway discovery
- RFC-0102 (Numeric): Wallet Cryptography — key formats
- RFC-0009 (Process): Identity Management — identity model

**Optional:**

- RFC-0852 (Networking): DGP — gossip propagation (required only for key revocation propagation)
- RFC-0854 (Networking): DPS — proof substrate

## Design Goals

| Goal                           | Target                          | Metric                      |
| ------------------------------ | ------------------------------- | --------------------------- |
| G1: Sovereign Identity         | Platform-independent identity   | Zero platform dependency    |
| G2: Deterministic Verification | Consensus-safe validation       | 100% identical verification |
| G3: Forward Secrecy            | Session compromise isolation    | Past traffic protected      |
| G4: Transport Independence     | Carrier-agnostic encryption     | Works across all carriers   |
| G5: Replay Resistance          | Cryptographic replay prevention | Zero replay acceptance      |
| G6: Mission Isolation          | Scoped cryptographic overlays   | Zero cross-mission leakage  |
| G7: Multi-Hop Privacy          | Onion-capable routing           | Relay knowledge isolation   |
| G8: Cryptographic Agility      | Upgradeable algorithms          | Algorithm migration support |

## Motivation

### CAN WE? — Feasibility Research

The CipherOcto overlay requires cryptography that:

1. Works across hostile, observable, mutable, censorable, replayable transports
2. Remains deterministic at the consensus boundary
3. Supports mission-scoped trust domains
4. Enables forward secrecy for relay sessions
5. Supports onion routing for privacy

Modern cryptographic primitives (Ed25519, X25519, ChaCha20-Poly1305, BLAKE3) are well-suited for these requirements.

### WHY? — Why This Matters

Without OCrypt:

- Platform operators can read mission data
- Replay attacks succeed trivially
- No forward secrecy — one key compromise exposes all traffic
- No mission isolation — all traffic is linkable
- No onion routing — all communication is observable

## Specification

### System Architecture

```mermaid
graph TD
    A[Identity Layer] --> B[Session Layer]
    B --> C[Envelope Encryption]
    C --> D[Mission Crypto]
    D --> E[Onion Extension]
    A -->|extends| F[RFC-0850 GatewayIdentity]
    B -->|X25519 + HKDF| C
    D -->|mission-scoped keys| C
    E -->|per-hop keys| B
```

### 1. Cryptographic Primitives

| Function     | Algorithm                    | Notes                                 |
| ------------ | ---------------------------- | ------------------------------------- |
| Hashing      | BLAKE3-256                   | Fast, parallelizable, deterministic   |
| Signatures   | Ed25519                      | 64-byte signatures, fast verification |
| Key Exchange | X25519                       | Ephemeral key agreement               |
| AEAD         | ChaCha20-Poly1305            | Authenticated encryption              |
| KDF          | HKDF-BLAKE3                  | Key derivation (see §1.1)             |
| Merkle Trees | BLAKE3                       | State commitments                     |
| Randomness   | Deterministic CSPRNG profile | Consensus-safe randomness             |

### 1.1 HKDF-BLAKE3 Definition

HKDF-BLAKE3 = BLAKE3's **extract-and-expand** construction, keyed by BLAKE3's keyed hash mode.
Parameters:

- **IKM** = input key material
- **Salt** = context string (domain separation)
- **Info** = purpose tag (algorithm-specific)
- **Output length** = requested bytes

**This is NOT RFC 5869's HKDF, and the substitution is forbidden (corrected in v1.2.0).** v1.1.0
of this RFC defined `HKDF-BLAKE3` as "HKDF (RFC 5869) using HMAC-BLAKE3 as the underlying
PRF", where HMAC-BLAKE3 uses BLAKE3's keyed hash mode. **That construction does not provide
RFC 5869's security argument**, and RFC-0858 §4.1 forbids substituting it: it pins
`HKDF-BLAKE3(salt, ikm, info, length)` as the **BLAKE3 extract-and-expand** primitive, with
the salt truncated to 32 bytes, the info used exactly as given, and the output taken from the
concatenated expand blocks. An implementation that uses the RFC-5869 construction here derives
**different** keys from every other implementation of this RFC and of RFC-0858, and every
onion layer fails to open. The definition above is now the extract-and-expand construction,
and it is the one RFC-0858 §4.1 and this RFC's §1.1 share.

**Future Agility:**

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
struct CryptoSuiteId {
    hash_id: u16,
    signature_id: u16,
    kex_id: u16,
    aead_id: u16,
    kdf_id: u16,
}
```

### 2. Cryptographic Domains

| Domain   | Lifetime       | Use Case                                            |
| -------- | -------------- | --------------------------------------------------- |
| Identity | Long-lived     | Gateway identity, validator identity, governance    |
| Session  | Ephemeral      | Relay encryption, forward secrecy                   |
| Mission  | Mission-scoped | Temporary overlays, AI swarms, compartmentalization |

### 3. Sovereign Identity Model

```rust
struct OverlayIdentity {
    peer_id: [u8; 32],
    public_key: [u8; 32],
    identity_epoch: u64,
    capabilities_root: [u8; 32],
    signature: [u8; 64],
}
```

Identity MUST remain independent from Telegram accounts, Discord usernames, Matrix IDs, IP addresses, DNS names, device identifiers.

**Platform Binding (optional):**

```rust
struct PlatformBinding {
    platform_type: u16,
    external_identifier_hash: [u8; 32],
    proof_signature: [u8; 64],
}
```

Bindings MUST NEVER become consensus authority.

**Relationship to GatewayIdentity (RFC-0850):**

OverlayIdentity is the cryptographic identity layer. GatewayIdentity (RFC-0850 §3.2) is the network-layer identity. A gateway has both: GatewayIdentity for routing, OverlayIdentity for cryptographic operations. The `peer_id` in OverlayIdentity corresponds to `gateway_id` in GatewayIdentity. GatewayIdentity handles routing and discovery; OverlayIdentity handles signing, encryption, and attestation.

### 4. Deterministic Envelope Encryption

**Canonical encryption boundary:** plaintext canonicalization MUST occur BEFORE encryption.

```rust
struct EncryptedEnvelope {
    envelope_hash: [u8; 32],
    sender_ephemeral_key: [u8; 32],
    nonce: [u8; 12],
    ciphertext: Vec<u8>,
    auth_tag: [u8; 16],
}
```

**AAD (Associated Authenticated Data) Format:**

AAD MUST include all context-binding fields to prevent context-swapping attacks:

```text
aad = envelope_id || sender_ephemeral_public || mission_id || logical_timestamp || sequence
```

Where:

- `envelope_id` — binds ciphertext to specific envelope (prevents cross-envelope replay)
- `sender_ephemeral_public` — binds to sender (prevents sender impersonation)
- `mission_id` — binds to mission scope (prevents cross-mission injection)
- `logical_timestamp` — provides ordering context (prevents reordering attacks)
- `sequence` — enables replay detection without decryption (prevents replay attacks)

**Deterministic validation:** Encryption MAY be probabilistic. Validation MUST remain deterministic. Consensus verifies: canonical plaintext hash, signature validity, envelope structure, replay invariants — NOT ciphertext byte equality.

### 5. Session Key Establishment

```text
X25519 → HKDF-BLAKE3 → ChaCha20-Poly1305
```

All relay sessions SHOULD use ephemeral keys. Compromise of long-term identity keys MUST NOT expose past traffic.

**Session scope:** Peer, Gateway, Mission, Route, Broadcast Domain.

**Mutual Authentication:** Session establishment MUST include authentication to prevent MITM attacks. After X25519 key exchange, both parties MUST sign the shared transcript (ephemeral_public_a || ephemeral_public_b || session_key) with their long-term identity keys. Verification of the remote party's signature proves control of the claimed identity. Without mutual authentication, relay impersonation is possible.

### 6. Mission Cryptography

```rust
struct MissionKeyHierarchy {
    mission_root_key: [u8; 32],
    transport_keys_root: [u8; 32],
    relay_keys_root: [u8; 32],
    execution_keys_root: [u8; 32],
}
```

Mission overlays SHOULD support: member rotation, emergency rekey, partition recovery, compromised-node eviction.

Compromise of one mission MUST NOT compromise other missions, overlay identity, or unrelated sessions.

### 7. Replay Protection

Every encrypted envelope MUST include `(envelope_id, sequence, logical_timestamp)` inside authenticated data.

**Replay Cache Specification:**

- **Structure:** `BTreeMap<([u8; 32], u64), u64>` — `(envelope_id, sequence) → logical_timestamp` for deterministic iteration (Class A requirement)
- **Scope:** Per-mission (each mission has its own replay cache)
- **Window:** 1 hour OR 10,000 entries, whichever reached first
- **Eviction policy:** Purge entries outside the window first. If still at capacity, evict by smallest `(logical_timestamp, envelope_id)` — BTreeMap natural ordering provides deterministic eviction
- **Exhaustion behavior:** When cache is full and no entries can be evicted, reject new envelopes until space is available. Log a warning.
- **Key rotation interaction:** Rotation does NOT reset the replay window. Old entries remain valid until they naturally expire.

### 8. Signature Model

Signatures MUST cover: canonical payload, metadata, route commitment, mission scope, replay identifiers.

All signatures operate over canonical serialized bytes ONLY (per RFC-0126).

### 9. Gateway Attestation

```rust
struct GatewayAttestation {
    gateway_id: [u8; 32],
    attestation_type: u16,
    payload_root: [u8; 32],
    timestamp: u64,
    signature: [u8; 64],
}
```

### 10. Onion Relay Extension

```text
Payload → encrypt for relay N → encrypt for relay N-1 → ... → encrypt for relay entry
```

Each relay knows ONLY: **its own hop record** (which carries its own **position** in the
route), the **next** hop's record and gateway id, its own local instructions, and the
**source's per-route message counter** — the `freshness_witness`, which is a cleartext field
of the outer header. NOT: the origin's identity, the destination's identity (except at
the **exit**, which learns the destination's gateway id because it must forward to it), the
full route, or the mission topology. **Three** further facts are **public** and are not
secrets: the **route length**, which every relay and every passive observer reads from the
cleartext `hop_count` in the outer header; the **previous hop's transport peer address** —
which is **not** the previous hop's gateway id, since that travels inside the previous hop's
payload blob and this relay never sees it (RFC-0858 §2.3, §2.7.2); and the **source's
per-route message ordering** — the `freshness_witness` leaks the **order and the spacing** of
that route's messages, which is a real traffic-analysis signal (RFC-0858 §2.3's public list,
§Security Considerations → Traffic Analysis, and assumption A10, all corrected in RFC-0858
v1.12.0; **corrected in v1.4.0**: this RFC said **two** further facts were public and did not
name the third).

**Onion Layer Construction:**

The `OnionHop` struct defined in RFC-0858 §2.2 is the **logical** view of the onion layer.
Its **field widths** are normative; its **declaration order is not** — the wire order is the
one in RFC-0858 §2.7.2, which is the only place the order is defined, and the struct MUST NOT
be serialised field-by-field. OCrypt provides the cryptographic primitives (key derivation, encryption) that ORR uses to construct and process `OnionHop` structures.

**Layer encryption order (inside-out)** (RFC-0858 §3.1):

1. Encrypt the **destination layer** — the 132-byte descriptor plus the payload — under
   `dest_key`, with the destination's AAD → the innermost layer
2. For each hop, from the exit back to the entry: encrypt that hop's **next-hop instruction
   block** (96 bytes) under the hop's `session_key` with the hop's `nonce_instructions`, and
   encrypt the accumulated blob under the same `session_key` with the hop's
   `nonce_payload`
3. The result is the onion's **outer header** plus the ordered hop records and payload blobs

**Relay session key and nonce derivation** (RFC-0858 §4.1 — the labels are `v2` and the
`message_id` is in the info string; the `v1` recipe that used to stand here was superseded):

```text
shared_secret = X25519(ephemeral_secret, relay_public_key)
session_key    = HKDF-BLAKE3(salt="ocrypt:onion:v2:session",
                             ikm=shared_secret,
                             info="ocrypt:onion:v2:session" || hop_index(u16 BE) ||
                                  route_id || message_id, length=32)
nonce_payload  = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:payload",
                             ikm=session_key,
                             info="ocrypt:onion:v2:nonce:payload" || hop_index(u16 BE) ||
                                  route_id || message_id, length=12)
nonce_instructions = HKDF-BLAKE3(salt="ocrypt:onion:v2:nonce:instructions",
                                 ikm=session_key,
                                 info="ocrypt:onion:v2:nonce:instructions" || hop_index(u16 BE) ||
                                      route_id || message_id, length=12)
```

The source MUST reject a `shared_secret` that is all zero (small-order point check). The
hop's AEAD key, its two nonces and its MAC key are all derived from `session_key`; the MAC
key is **separated** from the AEAD key and MUST NOT equal it (RFC-0858 §3.1 step 3).

**This block covers the per-hop derivations only.** The destination-layer derivations —
`dest_key` (`ocrypt:onion:v2:destination`), the destination nonce
(`ocrypt:onion:v2:nonce:destination`), the ephemeral private key
(`ocrypt:onion:v2:ephemeral`, with `0xFFFF` (u16 BE) for the destination hop) and the
destination's AAD (`ocrypt:onion:v2:aad` ‖ `0xFFFF` (u16 BE) ‖ `route_id` ‖ `message_id` ‖
`purpose`) — are derived as **RFC-0858 §4.1 specifies**, and that section is normative for
them. An implementation MUST NOT invent a derivation for `dest_key` or for the destination's
AAD: RFC-0858 §4.1's family table is **exhaustive over RFC-0858's own _labelled_
derivations** — every labelled derivation in RFC-0858 uses a label from that table and no
other — and no ORR derivation may be run through the extract-and-expand primitive unless its
label is in that table. The obligation is scoped to RFC-0858's own derivations and does not
forbid labelled derivations in other modules that use the §1.1 primitive: RFC-0979 Q1's
census measured thirteen such labels outside the table, none of them an ORR derivation, and
no row is required for any of them. (**Corrected in v1.4.0**: this RFC said the table "is
exhaustive", flatly. RFC-0858 v1.12.0 scoped the obligation to the labelled derivations,
because five **unlabelled** `BLAKE3-256` constructions sit **outside** the table — the
`transport_vector_root` (RFC-0858 §2.7.2), the Merkle tree's internal node (§2.6), and the
`relay_hash`, `transport_hash` and `diversity_hash` (§2.6). They are single digests with
**no label, no salt and no info string**, they are not members of the family, and nothing in
this RFC's derivations is one of them. **Scope settled in v1.7.0**: the table governs
RFC-0858's own labelled derivations and is not a tree-wide registry, matching RFC-0858
v1.113.0.)

**Forward secrecy: this protocol has NONE against a relay's key compromise (corrected in
v1.2.0).** The hop agreement is **ephemeral-static**: the source contributes a fresh
ephemeral per message and the relay contributes its **static** long-term key, so a relay's
static key compromise exposes that relay's **past and future** hop layers (RFC-0858 §3.3).
v1.1.0 of this RFC stated that "each layer uses a fresh ephemeral X25519 key" and that a
relay's compromise "does NOT expose ... past sessions"; that was **false of ORR**, which has
no forward secrecy, and it is withdrawn. The remedy is RFC-0858's item F9 (an
ephemeral–ephemeral hop agreement). **The forward-secrecy property that OCrypt's own
primitives can provide is unchanged by this correction** — it is the _protocol_ that does not
use it.

Routing specification in RFC-0858 (Onion Relay Routing). OCrypt defines the cryptographic primitives; ORR defines the routing protocol.

### 11. Deterministic Randomness

Consensus cryptography MUST use deterministic randomness derivation:

```text
output = HKDF-BLAKE3(ikm=seed, salt=context, info=epoch_bytes.to_be_bytes(), length=output_len)
```

Where:

- `seed` = input key material (IKM)
- `context` = domain separation string (salt)
- `epoch_bytes` = 8-byte big-endian epoch value (info)
- `output_len` = requested number of output bytes

Forbidden sources for consensus: OS entropy timing, hardware RNG variance, platform randomness APIs, nondeterministic nonce generation.

### 12. Key Rotation and Revocation

Identity keys MAY rotate. Rotation MUST produce signed successor linkage.

Session keys SHOULD rotate aggressively, especially for high-value missions and validator traffic.

**Key Revocation:** If a key is compromised:

1. **Immediate:** Publish a signed revocation message containing `(compromised_key_id, revocation_epoch, successor_key_id, signature_by_successor)`
2. **Grace period:** 24 hours for peers to observe revocation via GDP (RFC-0851)
3. **After grace period:** All signatures by compromised key are rejected
4. **No CRL equivalent:** Revocation is distributed via gossip (RFC-0852) — no centralized revocation list
5. **Retroactive invalidation:** Signatures made BEFORE revocation epoch remain valid (to avoid chain reorganization)

### 13. Consensus Boundary

**Consensus MUST NOT depend on:** ciphertext bytes, encryption randomness, carrier metadata, platform timestamps, packet fragmentation.

**Consensus MAY depend on:** canonical plaintext hashes, deterministic serialization, verified signatures, Merkle commitments, route commitments.

**RFC-0008 Execution Class Mapping:**

| OCrypt Operation                 | Execution Class                   | Rationale                               |
| -------------------------------- | --------------------------------- | --------------------------------------- |
| BLAKE3-256 hash                  | Class A (Protocol Deterministic)  | Consensus-critical state root           |
| Ed25519 signature verify         | Class A                           | Consensus-critical authentication       |
| Ed25519 signature sign           | Class B (Deterministic Off-Chain) | Deterministic but not consensus-ordered |
| X25519 key exchange              | Class B                           | Session establishment, not consensus    |
| ChaCha20-Poly1305 encrypt        | Class C (Probabilistic)           | Nonce may use OS randomness             |
| ChaCha20-Poly1305 decrypt        | Class B                           | Deterministic given key+nonce           |
| HKDF-BLAKE3 key derivation       | Class A                           | Deterministic derivation                |
| Merkle tree construction         | Class A                           | Consensus-critical commitments          |
| Nonce generation (consensus)     | Class A                           | Deterministic derivation required       |
| Nonce generation (non-consensus) | Class C                           | OS randomness acceptable                |

**Consensus Boundary Enforcement:**

```rust
/// Error types that enforce the consensus boundary
enum CryptoError {
    /// Attempted non-deterministic operation in consensus-critical path
    ConsensusBoundaryViolation { operation: &'static str, context: &'static str },
    /// Nonce reuse detected (catastrophic for ChaCha20-Poly1305)
    NonceReuse { nonce: [u8; 12], first_use_epoch: u64, second_use_epoch: u64 },
    /// Invalid nonce derivation
    InvalidNonce { reason: &'static str },
    /// Key derivation failure
    KeyDerivationFailure { stage: &'static str },
    /// Signature verification failed
    InvalidSignature,
    /// Proof verification failed
    InvalidProof,
    /// Replay detected
    ReplayDetected { envelope_id: [u8; 32] },
    /// Algorithm not supported
    UnsupportedAlgorithm { suite_id: CryptoSuiteId },
}
```

**Structural enforcement:** Consensus-critical code paths MUST NOT call functions that source OS randomness or wall-clock time. Implementations SHOULD use type-system separation (e.g., `ConsensusContext` vs `SessionContext`) to enforce this at compile time.

### 14. Error Handling

```rust
/// Error types that enforce the consensus boundary
enum CryptoError {
    /// Attempted non-deterministic operation in consensus-critical path
    ConsensusBoundaryViolation { operation: &'static str, context: &'static str },
    /// Nonce reuse detected (catastrophic for ChaCha20-Poly1305)
    NonceReuse { nonce: [u8; 12], first_use_epoch: u64, second_use_epoch: u64 },
    /// Invalid nonce derivation
    InvalidNonce { reason: &'static str },
    /// Key derivation failure
    KeyDerivationFailure { stage: &'static str },
    /// Signature verification failed
    InvalidSignature,
    /// Proof verification failed
    InvalidProof,
    /// Replay detected
    ReplayDetected { envelope_id: [u8; 32] },
    /// Algorithm not supported
    UnsupportedAlgorithm { suite_id: CryptoSuiteId },
}
```

## Performance Targets

| Metric                    | Target    |
| ------------------------- | --------- |
| Ed25519 sign              | <1ms      |
| Ed25519 verify            | <5ms      |
| X25519 key exchange       | <1ms      |
| ChaCha20-Poly1305 encrypt | <1µs/byte |
| BLAKE3 hash               | <1µs/KB   |
| Session establishment     | <10ms     |

## Security Considerations

| Threat              | Impact   | Mitigation                                                                                                                                                                                                                                                                                                            |
| ------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| MITM                | Critical | Signed key exchange                                                                                                                                                                                                                                                                                                   |
| Replay              | High     | Replay cache                                                                                                                                                                                                                                                                                                          |
| Route correlation   | High     | **The knowledge partition, not the routing**: RFC-0858's no single relay holds both the source and the destination (RFC-0858 §2.3). **Route correlation is NOT resisted**: an observer who sees every envelope sees the route's entry and its exit (RFC-0858 §What This Protocol Does Not Do item 4)                  |
| Metadata harvesting | Medium   | Metadata minimization. **Cover traffic is NOT a control here**: it is off by default, it is a rate with no timing model and no volume equality, and it does not resist traffic analysis (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3)                                                                 |
| Gateway compromise  | High     | Forward secrecy **for this RFC's own session layer** (ephemeral per-session keys, §3). **Not** for RFC-0858's onion path, where the hop agreement is **ephemeral-static**, so a relay's static key compromise exposes that relay's past and future hop layers (RFC-0858 §3.3, §What This Protocol Does Not Do item 1) |
| Carrier censorship  | Medium   | Multi-transport propagation                                                                                                                                                                                                                                                                                           |
| Payload mutation    | Critical | Canonical signatures                                                                                                                                                                                                                                                                                                  |

## Implementation Phases

### Phase 1: Core Crypto (Months 1-3)

- BLAKE3-256, Ed25519, X25519 integration
- EncryptedEnvelope with ChaCha20-Poly1305
- Session key establishment (X25519 → HKDF → AEAD)
- Replay protection

### Phase 2: Mission Cryptography (Months 3-5)

- MissionKeyHierarchy
- Mission rekeying
- Compartmentalization enforcement
- Platform binding verification

### Phase 3: Attestation and Agility (Months 5-8)

- GatewayAttestation
- CryptoSuiteId algorithm negotiation
- Key rotation with successor linkage
- Deterministic randomness derivation

### Phase 4: Onion and Privacy (Months 8-12)

- Onion layer construction (RFC-0858 integration)
- Cover traffic generation — **RFC-0858's**, and only as a **rate**: it is off by default, has no timing model and no volume equality, and does not resist traffic analysis (RFC-0858 §6.2, §6.3)
- Stealth mission support
- Post-quantum readiness (Dilithium, Kyber)

## Adversarial Review

| Threat                         | Impact   | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Verification                                         |
| ------------------------------ | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| Key compromise (long-term)     | Critical | Forward secrecy via ephemeral session keys                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Compromise simulation test                           |
| Replay attack                  | High     | `(envelope_id, sequence, logical_timestamp)` in authenticated data                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Replay cache exhaustion test                         |
| Metadata leakage               | Medium   | Metadata minimization. **Cover traffic is NOT a control here**: it is off by default and does not resist traffic analysis (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3)                                                                                                                                                                                                                                                                                                                                 | Metadata minimization tests                          |
| Forward secrecy violation      | Critical | Ephemeral X25519 per session, key rotation with successor linkage                                                                                                                                                                                                                                                                                                                                                                                                                                                       | Past-session decryption attempt after key compromise |
| Consensus isolation breach     | Critical | Canonical plaintext hash verification, ciphertext excluded from consensus state                                                                                                                                                                                                                                                                                                                                                                                                                                         | Fuzz test with mutated ciphertext                    |
| Sybil via identity forgery     | High     | Ed25519 signature verification at every gateway, peer_id derivation from public key                                                                                                                                                                                                                                                                                                                                                                                                                                     | Forged identity rejection test                       |
| Onion routing de-anonymization | High     | Layered encryption and RFC-0858 §2.3's knowledge partition. **Not** cover traffic (off by default; does not resist traffic analysis), and **not** forward secrecy (the hop agreement is ephemeral-static — a relay's static key compromise exposes its past and future layers, RFC-0858 §3.3). **Nor** the per-route message ordering: RFC-0858's `freshness_witness` is cleartext, so an observer learns the order and spacing of a route's messages (RFC-0858 §2.3, §Security Considerations → Traffic Analysis, A10) | Correlation attack simulation                        |
| Mission cross-contamination    | High     | Mission-scoped key hierarchy, compartmentalized derivation                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Cross-mission key leak test                          |
| Platform metadata injection    | Medium   | Transport isolation rule — platform IDs never in authenticated data                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Injection attack test                                |

## Test Vectors

### Test Vector 1: Identity Derivation

```text
Input:
  public_key = [0x42; 32]  (Ed25519 public key)
  identity_epoch = 0

Derivation:
  peer_id = BLAKE3-256(public_key || identity_epoch || "ocrypt:identity:v1")

Expected:
  peer_id = BLAKE3-256([0x42; 32] || [0x00; 8] || "ocrypt:identity:v1")
```

### Test Vector 2: Session Handshake

```text
Alice:
  ephemeral_secret_a = [0xA1; 32]
  ephemeral_public_a = X25519_base(ephemeral_secret_a)

Bob:
  ephemeral_secret_b = [0xB1; 32]
  ephemeral_public_b = X25519_base(ephemeral_secret_b)

Shared secret:
  shared = X25519(ephemeral_secret_a, ephemeral_public_b)
        == X25519(ephemeral_secret_b, ephemeral_public_a)

Key derivation:
  session_key = HKDF-BLAKE3(
    ikm = shared,
    salt = "ocrypt:session:v1",
    info = ephemeral_public_a || ephemeral_public_b,
    length = 32
  )

Encryption:
  nonce = HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", aad || epoch)[0..12]
  // WARNING: Nonce MUST be unique per (session_key, message). Reuse is catastrophic.
  // For consensus-critical paths: deterministic derivation from (session_key, aad, epoch)
  // For non-consensus paths: OS randomness is acceptable
  ciphertext = ChaCha20-Poly1305-Seal(session_key, nonce, plaintext, aad)
```

### Test Vector 3: Envelope Encryption

```text
Input:
  plaintext = "DOT/1/hello world"
  sender_ephemeral_secret = [0xC1; 32]
  recipient_public_key = [0xD1; 32]
  envelope_id = BLAKE3-256("test_envelope")

Derivation:
  sender_ephemeral_public = X25519_base(sender_ephemeral_secret)
  shared_secret = X25519(sender_ephemeral_secret, recipient_public_key)
  session_key = HKDF-BLAKE3(shared_secret, "ocrypt:envelope:v1", envelope_id, 32)
  nonce = HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", envelope_id, 12)
  mission_id = [0x01; 32]
  logical_timestamp = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]
  aad = envelope_id || sender_ephemeral_public || mission_id || logical_timestamp || sequence
  ciphertext = ChaCha20-Poly1305-Seal(session_key, nonce, plaintext, aad)

Expected EncryptedEnvelope:
  envelope_hash = BLAKE3-256(plaintext)
  sender_ephemeral_key = sender_ephemeral_public
  nonce = [derived]
  ciphertext = [derived]
  auth_tag = [last 16 bytes of ChaCha20-Poly1305 output]
```

### Test Vector 4: Mission Key Hierarchy

```text
Input:
  mission_id = [0x01; 32]
  mission_root_seed = [0xF1; 32]
  // Note: In practice, mission_root_seed is derived from:
  //   mission_root_seed = HKDF-BLAKE3(coordinator_identity_key, "ocrypt:mission:seed:v1", mission_id)
  // or from a DKG ceremony for decentralized mission creation

Derivation:
  mission_root_key = HKDF-BLAKE3(mission_root_seed, "ocrypt:mission:root:v1", mission_id, 32)
  transport_keys_root = HKDF-BLAKE3(mission_root_key, "ocrypt:mission:transport:v1", mission_id, 32)
  relay_keys_root = HKDF-BLAKE3(mission_root_key, "ocrypt:mission:relay:v1", mission_id, 32)
  execution_keys_root = HKDF-BLAKE3(mission_root_key, "ocrypt:mission:execution:v1", mission_id, 32)
```

## Economic Analysis

### Token Integration

| Activity                    | Token  | Rationale                                                |
| --------------------------- | ------ | -------------------------------------------------------- |
| Relay crypto overhead       | OCTO-B | Bandwidth consumed by encrypted envelope relay           |
| Gateway crypto operations   | OCTO-N | Ed25519 sign/verify, X25519 key exchange compute cost    |
| Key management coordination | OCTO-O | Mission key hierarchy derivation, rotation orchestration |
| Identity registration       | OCTO-N | Gateway identity staking for Sybil resistance            |
| Onion relay participation   | OCTO-B | Multi-hop relay bandwidth premium                        |

### Crypto Cost Model

```text
crypto_cost_per_envelope = sign_cost + verify_cost + encrypt_cost + kex_cost
```

| Operation                 | Relative Cost | Token  |
| ------------------------- | ------------- | ------ |
| Ed25519 sign              | 1x            | OCTO-N |
| Ed25519 verify            | 0.2x          | OCTO-N |
| X25519 key exchange       | 0.5x          | OCTO-N |
| ChaCha20-Poly1305 encrypt | 0.01x         | OCTO-B |
| BLAKE3 hash               | 0.001x        | OCTO-B |

### Stake Requirements

Global identity registration requires minimum stake to prevent Sybil attacks:

```text
identity_stake = base_stake * (1 + capability_count * 0.1)
```

## Compatibility

### RFC-0843 Integration

OCrypt extends RFC-0843's libp2p security model:

- RFC-0843 uses libp2p's Noise Protocol for transport encryption
- OCrypt adds overlay-level encryption independent of transport
- OCrypt adds mission-scoped key compartmentalization
- OCrypt adds onion relay encryption for privacy

### Forward Compatibility

- `CryptoSuiteId` enables algorithm migration without protocol changes
- Post-quantum algorithms (Dilithium, Kyber) can be added as new suite IDs
- Key rotation with successor linkage enables graceful algorithm transitions

### Interoperability

| Protocol                       | Integration Point                         |
| ------------------------------ | ----------------------------------------- |
| Noise Protocol                 | libp2p transport security (RFC-0843)      |
| MLS (Messaging Layer Security) | Group key management for mission overlays |
| libp2p security                | Native P2P transport encryption           |
| Matrix Olm/Megolm              | Matrix room encryption bridging           |
| Nostr NIP-04/44                | Nostr relay encryption bridging           |

## Alternatives Considered

| Approach                       | Pros                                  | Cons                                              | Decision                            |
| ------------------------------ | ------------------------------------- | ------------------------------------------------- | ----------------------------------- |
| Noise Protocol only            | Proven, libp2p native                 | No mission compartmentalization, no onion routing | Supplemented by OCrypt              |
| MLS (Messaging Layer Security) | Group key management, forward secrecy | Complex, not designed for overlay routing         | Partial adoption for mission groups |
| Custom crypto                  | Full control                          | Risky, untested, slow development                 | Rejected — use proven primitives    |
| Signal Protocol                | Double ratchet, forward secrecy       | Synchronous model, no overlay routing fit         | Rejected — wrong abstraction        |
| NaCl/libsodium                 | Simple, proven                        | No algorithm agility, limited KDF options         | Rejected — insufficient flexibility |

**Decision:** OCrypt uses proven primitives (Ed25519, X25519, ChaCha20-Poly1305, BLAKE3) composed into an overlay-specific cryptographic model.

## Rationale

### Why BLAKE3 over SHA-256?

- BLAKE3 is ~14x faster than SHA-256 on modern CPUs
- BLAKE3 supports native parallelism (tree hashing)
- BLAKE3 output is 256 bits — same security level as SHA-256
- BLAKE3 is deterministic (unlike SHA-256 which is also deterministic, but BLAKE3's parallelism enables faster Merkle tree computation)
- Used by: Zcash, WireGuard (BLAKE2s variant)

### Why Ed25519?

- 64-byte signatures (compact for overlay envelopes)
- Fast verification (~3x faster than ECDSA P-256)
- Deterministic signing (RFC 6979) — no nonce reuse risks
- Widely supported: libsodium, ring, ed25519-dalek
- Used by: Matrix, Nostr, Tor, Signal

### Why ChaCha20-Poly1305?

- AEAD (authenticated encryption with associated data)
- Fast on devices without AES hardware acceleration
- Constant-time implementation (no timing side channels)
- 96-bit nonce + 128-bit auth tag — sufficient security margin
- Used by: TLS 1.3, WireGuard, Signal, Matrix

### Why isolate cryptographic trust from platforms?

Platforms are Byzantine-capable transport carriers. If cryptography depended on platform trust:

1. A compromised platform could forge envelopes
2. Platform metadata could leak into consensus
3. Replay protection would require platform cooperation
4. Mission isolation would depend on platform access control

OCrypt ensures that **all cryptographic trust is sovereign** — independent of any platform.

## Key Files to Modify

| File                                            | Change                    |
| ----------------------------------------------- | ------------------------- |
| `crates/octo-network/src/ocrypt/mod.rs`         | OCrypt module root        |
| `crates/octo-network/src/ocrypt/envelope.rs`    | EncryptedEnvelope         |
| `crates/octo-network/src/ocrypt/session.rs`     | Session key establishment |
| `crates/octo-network/src/ocrypt/identity.rs`    | OverlayIdentity           |
| `crates/octo-network/src/ocrypt/mission.rs`     | MissionKeyHierarchy       |
| `crates/octo-network/src/ocrypt/attestation.rs` | GatewayAttestation        |
| `crates/octo-network/src/ocrypt/onion.rs`       | Onion layer construction  |
| `crates/octo-network/src/ocrypt/randomness.rs`  | Deterministic CSPRNG      |

## Future Work

- F1: Post-quantum cryptography migration (Dilithium, Kyber, BLAKE3/SHA3 hybrid)
- F2: Hardware security module (HSM) integration for gateway keys
- F3: Threshold cryptography for distributed key management
- F4: Zero-knowledge identity proofs (prove identity attributes without revealing keys)
- F5: Cross-chain identity bridging for multi-network participation
- F6: Encrypted group messaging for mission-scoped communication
- F7: Key rotation automation with minimal downtime
- F8: Formal verification of cryptographic protocol correctness

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.1.0   | 2026-05-27 | Round 1 adversarial review fixes — 20 issues (1C, 5H, 5M, 3L)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.2.0   | 2026-11-22 | **Amendment — §10's Onion Relay Extension is corrected against RFC-0858 as it stood when this revision was made.** The layer construction order now names the destination layer and the per-hop instruction and payload encryptions; the session-key and nonce derivation now uses the **`v2`** labels and includes the **`message_id`** in the info string, where v1.1.0 carried a **`v1`** recipe that omitted it and would have derived incompatible keys; the relay-knowledge sentence no longer claims a relay knows the **previous** hop's gateway id, which RFC-0858 §2.7.2 denies; and the **forward-secrecy claim is withdrawn** — the hop agreement is ephemeral-**static**, so a relay's static key compromise exposes that relay's past and future hop layers (RFC-0858 §3.3, §What This Protocol Does Not Do item 1, and RFC-0858's item F9 for the remedy). **No OCrypt primitive changed**: this amendment corrects §10's _description_ of RFC-0858, and OCrypt's own API and labels are untouched                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| —       | 2026-07-20 | **Promoted to Accepted.** 7-day review + 2 maintainer approvals (@mmacedoeu + @cipherocto); no blocking objections. Status header + YAML frontmatter `status` field updated; file moved via `git mv` from `rfcs/draft/networking/` to `rfcs/accepted/networking/` (R100 rename). Pre-acceptance completeness fixes applied (see prior 1.2.0 / 1.2.1 revisions).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.3.0   | 2026-11-22 | **Amendment — §10's derivation block now says what it covers and what it does not.** The block derived `shared_secret`, `session_key`, `nonce_payload` and `nonce_instructions`, but step 1 named `dest_key` and "the destination's AAD" and never derived either — and an implementer reading an **accepted** substrate would have had a `dest_key` with no derivation and an AAD with no definition. The block now states that it covers the **per-hop derivations only**, and names the destination-layer derivations — `dest_key`, the destination nonce, the ephemeral private key with its `0xFFFF` destination rule, and the destination's AAD — as **RFC-0858 §4.1's**, which is normative for them. **No envelope field, byte count, size, platform identifier or protocol version changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 1.4.0   | 2026-11-22 | **Amendment — §10's statements about RFC-0858 are corrected against RFC-0858 as it stood when this revision was made.** Two claims had gone stale. **The exhaustiveness claim**: §10 said "RFC-0858 §4.1's family table is exhaustive", but RFC-0858 v1.12.0 scoped that obligation to the **labelled** derivations — five **unlabelled** `BLAKE3-256` constructions (the `transport_vector_root`, the Merkle tree's internal node, and the `relay_hash`, `transport_hash` and `diversity_hash`) sit outside the table and are single digests with no label, no salt and no info string — so the claim is now scoped, and the scope is stated. **The public-facts list**: §10 said "Two further facts are public" and named the route length and the previous hop's transport peer address; RFC-0858 v1.12.0 added a **third** — the source's per-route message ordering, because the `freshness_witness` is a cleartext outer-header field — so the list is completed, the relay-knowledge list is completed with it, and the **Onion routing de-anonymization** row of this RFC's threat table now accounts for it. **No derivation, label, key, nonce, byte count or wire format changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.5.0   | 2026-11-22 | **Amendment — the `§Related Use Cases` links now resolve.** They pointed at `../../docs/use-cases/…`, which from `rfcs/<status>/<category>/` resolves to `rfcs/docs/use-cases/…` — a directory that does not exist — so **every** use-case link in this document was broken. The prefix is now `../../../docs/use-cases/…`, and every link resolves. **No rule, field, byte, version or wire format changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.6.0   | 2026-11-22 | **Amendment — the three rows of the security table are corrected against RFC-0858 as it stood when this revision was made, and the earlier amendment of this document's own §Adversarial Review table is carried through to the table that was missed.** The **HIGH was a row that credited cover traffic with a mitigation it does not provide**: "Metadata harvesting \| Medium \| Cover traffic", while this document's own §Adversarial Review table — amended in v1.4.0 — says "**Cover traffic is NOT a control here**: it is off by default and does not resist traffic analysis (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3)". The row now says that. The **first MEDIUM was a row that credited onion routing with route-correlation resistance**: "Route correlation \| High \| Onion routing (RFC-0858)", while RFC-0858's own does-not-do list says "**No protection against a global passive observer**" — an observer who sees every envelope sees the route's entry and its exit (item 4). The row now names the knowledge partition that ORR does provide and says what it does not. The **second MEDIUM was an unqualified forward-secrecy row**: "Gateway compromise \| High \| Forward secrecy", which is true of this RFC's own session layer and false of RFC-0858's onion path, where the hop agreement is **ephemeral-static** (§3.3, item 1); the row now says which is which. The **LOW was a task in this RFC's own scope that belongs to another RFC**: Phase 4 listed "Cover traffic generation" unqualified, and cover traffic is RFC-0858 §6.2's source-side rate, which does not resist traffic analysis; the task now says so. **A closure is not closed until every place that repeated the old claim has been found**, and here two places had not been: this table and this document's Phase 4. **No primitive, label, key, nonce, byte count, size, platform identifier or wire format changed** — this is a documentation correction. |
| 1.6.1   | 2026-11-25 | **Amendment — the Version History is put back in order, and three stale version-pinned cross-references are unpinned.** The table read 1.0.0 through 1.4.0 and then 1.6.0 before 1.5.0, so the row a reader reached last was not the newest revision; the rows are re-ordered by version and the record itself is unchanged. The 1.2.0, 1.4.0 and 1.6.0 revisions' "RFC-0858 as it now stands (vX)" are replaced by "RFC-0858 as it stood when this revision was made": each pin named a revision this document has long since passed, and a version pin does not belong in a cross-reference in a changelog. **The statements those rows corrected were re-verified against RFC-0858 in the ORR review's round 82 and still hold** — the session-key and nonce derivations still carry the `message_id` in their info strings (§4.1), the exhaustiveness obligation is still scoped to the labelled derivations with the five unlabelled `BLAKE3-256` constructions named (§4.1), the source's per-route message ordering is still the third public fact (§2.3), and the cover-traffic, route-correlation and forward-secrecy rows still name the knowledge partition ORR actually provides (§What This Protocol Does Not Do items 1, 3 and 4). **No derivation, label, key, nonce, byte count or wire format changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.6.2   | 2026-11-26 | **Ratification — the amendments RFC-0858's adversarial review loop made to this RFC are ratified.** The ratified revisions are **v1.2.0** (the Onion Relay Extension in §10 corrected against RFC-0858 as it stood), **v1.3.0** (§10's derivation block says what it covers and what it does not), **v1.4.0** (§10's statements about RFC-0858 corrected), **v1.5.0** (the §Related Use Cases links resolved), **v1.6.0** (the three rows of the security table corrected against RFC-0858 as it stood) and **v1.6.1** (the Version History put back in order, and three stale version-pinned cross-references unpinned). **Ratified by @mmacedoeu on 2026-11-26**, on the same day RFC-0858 was Accepted. **Nothing changes in this revision**: no rule, field, size or wire format                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.7.0   | 2026-12-18 | **Amendment — §10's exhaustiveness clause is scoped to RFC-0858's own labelled derivations.** The obligation now reads as RFC-0858 v1.113.0 states it: every labelled derivation in RFC-0858 uses a label from its §4.1 table, and no ORR derivation may be run through the §1.1 primitive unless its label is in that table. Labelled derivations in other modules are outside it — RFC-0979 Q1's census measured thirteen extract-and-expand labels outside the table, none an ORR derivation — and the clause no longer reads as a tree-wide registry. No derivation, label or vector changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

## Related RFCs

- RFC-0850 (Networking): DOT — envelope format
- RFC-0851 (Networking): GDP — gateway discovery
- RFC-0852 (Networking): DGP — gossip propagation (optional, for key revocation)
- RFC-0854 (Networking): DPS — proof substrate
- RFC-0858 (Networking): ORR — onion routing
- RFC-0860 (Networking): PoRelay — relay proofs
- RFC-0102 (Numeric): Wallet Cryptography
- RFC-0009 (Process): Identity Management

## Related Use Cases

- [Privacy-Preserving Query Routing](../../../docs/use-cases/privacy-preserving-query-routing.md)
- [Decentralized Mission Execution](../../../docs/use-cases/decentralized-mission-execution.md)
