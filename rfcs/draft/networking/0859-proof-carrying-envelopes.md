---
title: "RFC-0859: Proof-Carrying Envelopes (PCE)"
status: Draft
version: 2.1.3
created: 2026-05-25
updated: 2026-12-24
authors:
  - CipherOcto Core Team
related:
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0630 (Proof Systems): Proof-of-Inference Consensus
  - RFC-0650 (Proof Systems): Proof Aggregation Protocol
  - RFC-0631 (Proof Systems): Proof-of-Dataset Integrity
---

# RFC-0859: Proof-Carrying Envelopes (PCE)

## Status

Draft (v2.1.3)

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

Proof-Carrying Envelopes (PCE) extend the Deterministic Overlay Transport (DOT) envelope format to attach zero-knowledge proofs to overlay messages. PCE enables verifiable computation to propagate across the CipherOcto overlay network alongside regular coordination traffic.

PCE provides:

- Verifiable AI inference attestation across overlay hops
- Mission correctness proofs attached to coordination messages
- Validator proofs distributed through DOT transport
- Cross-platform proof propagation via any DOT carrier
- Recursive proof aggregation over envelope sequences
- Deterministic proof verification at consensus boundary

PCE transforms DOT envelopes from opaque message carriers into **cryptographically verifiable computation attestations**. A Proof-Carrying Envelope proves that a specific computation was performed correctly without revealing the computation's internals.

## Dependencies

**Requires:**

- RFC-0850 (Networking): Deterministic Overlay Transport — envelope format
- RFC-0853 (Networking): Overlay Cryptography — cryptographic primitives
- RFC-0854 (Networking): Deterministic Proof Substrate — proof system abstraction

**Optional:**

- RFC-0630 (Proof Systems): Proof-of-Inference Consensus — AI inference proofs
- RFC-0650 (Proof Systems): Proof Aggregation Protocol — recursive aggregation
- RFC-0631 (Proof Systems): Proof-of-Dataset Integrity — dataset proofs
- RFC-0855 (Networking): Mission Overlay Networks — mission-scoped proofs
- RFC-0857 (Networking): Deterministic Overlay Mempool — proof-carrying intent submission
- RFC-0860 (Networking): Proof-of-Relay — relay attestation

## Design Goals

| Goal                           | Target                                   | Metric                                                                                                                                                                                                                                                                         |
| ------------------------------ | ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| G1: Proof Attachment           | Any DOT envelope can carry a proof       | 100% envelope compatibility (bare DOT envelopes unchanged)                                                                                                                                                                                                                     |
| G2: Deterministic Verification | Identical verify result across all nodes | 100% consensus consistency (no clock, hardware or latency input)                                                                                                                                                                                                               |
| G3: Proof System Agnostic      | Support 3+ proof backends                | 8 allocated `ProofSystemId` values; no backend wired in this crate                                                                                                                                                                                                             |
| G4: Verification Latency       | <100ms per proof                         | Measured on commodity hardware; informational, never a consensus rule                                                                                                                                                                                                          |
| G5: Payload Efficiency         | Fixed PCE framing overhead               | 455 bytes (no parent) or 487 bytes (with parent), excluding `proof_blob`                                                                                                                                                                                                       |
| G6: Recursive Aggregation      | Aggregate N proofs into 1                | Backend verification of an aggregated proof is O(1) in the inner proof count once a backend exists; structural verification recomputes the Merkle root over the carried commitments in O(proof_count); recursive prover/verifier backend required, not wired                   |
| G7: Privacy Preservation       | Witness hidden; metadata exposed         | Raw public inputs and the witness are not exposed; the embedded DOT envelope, `proof_system_id`, `execution_model`, `proof_commitment`, `public_input_root`, `parent_proof_commitment`, `proof_blob` and `proof_signature` are exposed; proof bytes and metadata are cleartext |

## Motivation

### CAN WE? — Feasibility Research

The fundamental question: **Can we attach zero-knowledge proofs to overlay envelopes and verify them deterministically across heterogeneous gateways?**

Research confirms feasibility:

- The ZKP market is projected to grow from $1.28B (2024) to $7.59B (2033) at 22.1% CAGR (see `docs/research/ZKP_Research_Report.md`)
- zk-STARKs provide transparency (no trusted setup), quantum resistance, and O(N × poly-log N) prover complexity
- Cairo enables ZKML for verifiable AI inference (see `docs/research/cairo-ai-research-report.md`)
- Multiple production proof frameworks exist: RISC Zero, SP1, Winterfell, StarkWare STWO (see `docs/genesis-implementation-guide.md`)
- RFC-0650 defines proof aggregation via recursive STARK
- RFC-0630 defines proof-of-inference consensus for AI execution

The CipherOcto architecture is naturally aligned with ZK:

| CipherOcto Property     | ZK Compatibility                               |
| ----------------------- | ---------------------------------------------- |
| Deterministic execution | Excellent — witness generation is reproducible |
| Merkle-heavy state      | Native — hash-centric design                   |
| Replay detection        | Delegated — RFC-0850 §11.2 replay cache        |
| Hash-oriented pipelines | Native — BLAKE3 everywhere                     |
| Parallel proving        | Excellent — independent envelope proofs        |
| Mission overlays        | Excellent — scoped proof domains               |

### WHY? — Why This Matters

Without PCE:

- AI inference results are unverifiable — agents can lie about computation
- Mission execution is opaque — no proof of correct task completion
- Relay behavior is unauditable — gateways can claim false participation
- Distributed execution lacks trust — no cryptographic attestation
- Privacy requires full trust — cannot verify without revealing

PCE enables **cryptographically attested overlay civilizations** where every computation, relay, and execution can be independently verified.

### Relationship to Existing RFCs

| RFC      | Relationship                                                                                           |
| -------- | ------------------------------------------------------------------------------------------------------ |
| RFC-0630 | PCE transports proof-of-inference attestations over DOT                                                |
| RFC-0650 | PCE uses aggregation protocol for recursive proof composition                                          |
| RFC-0631 | PCE transports dataset integrity proofs                                                                |
| RFC-0854 | PCE uses DPS as the proof system abstraction layer; the PCE envelope type is defined once (§2)         |
| RFC-0850 | PCE wraps the DOT envelope and keeps its 282-byte wire form and Ed25519 signature unchanged            |
| RFC-0853 | PCE uses Ed25519 signatures per RFC-0853; it does not encrypt proof fields (proof bytes are cleartext) |

## Roles and Authorities

### Role/Authority Coverage Table

| Role                   | Identifier                                | Authority Scope                                                                                                 | Lifecycle                                                                                                     | Source/Ref          |
| ---------------------- | ----------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------- |
| Proof producer         | Prover operator (off-chain)               | write its own `proof_blob` and `proof_commitment`                                                               | stateless per proof; proof generation is Class B (deterministic witness) or Class C (OS randomness), per §5.3 | §2, §5.3            |
| PCE signer             | `envelope.source_peer` Ed25519 key        | sign the PCE signing preimage for envelopes it originates; mission authorization is an out-of-band caller check | identity state per RFC-0009                                                                                   | §2.3, §5.2          |
| Relay / carrier        | DOT gateway (RFC-0850)                    | none; MAY forward a PCE as opaque bytes without verifying                                                       | stateless forwarding                                                                                          | §2.2, Compatibility |
| Verifying node         | `verify_pce` caller                       | none; read-only validation                                                                                      | stateless validation function with no persistent state                                                        | §5.2                |
| Verifier-key registrar | `VerifierRegistry` entry per proof system | write (`register`) a verification key and its expiry                                                            | epoch-bounded entry (`registered_at`, `expires_at`); the caller evicts before verification                    | §5.2, §10           |
| Mission policy author  | `MissionProofPolicy`                      | write mission-scoped proof constraints                                                                          | managed by RFC-0855 mission state                                                                             | §8                  |
| Proof-type registrar   | `ProofTypeRegistry` entry                 | write (`register`) an intent-attachment verifier function                                                       | in-process registration                                                                                       | §6.2                |
| Aggregation operator   | `aggregate_proofs` caller                 | none; requests aggregation of verified inner envelopes                                                          | stateless request; refused until a backend is wired                                                           | §7                  |

### Authorities

1. **PCE signing** — only the key whose public bytes equal `envelope.source_peer` holds signing authority for that PCE's `proof_signature`. The verifying algorithm is resolved by the verifier from its own registry and never read from the PCE (§2.3). `verify_pce` proves possession of that key only; whether the key is authorized for the mission is an out-of-band admission-layer check via RFC-0009 identity and mission membership (§5.2).
2. **Verification-key provisioning** — a `VerifierRegistry` entry is the only source of a `verification_key` for a `proof_system_id`; a missing entry yields `NoVerifierWired` (§5.2).
3. **Mission policy** — a `MissionProofPolicy` is published by the mission (RFC-0855) and evaluates the network id, mission id, allowed proof systems, required proof types (in v2.1.0, at the admission hook), aggregation requirement and maximum proof age (§8.1).
4. **Intent-attachment verification** — a `ProofTypeRegistry` entry registers the `VerifyFn` used for an `IntentProofAttachment`; the default registry is empty and fails closed (§6.2).
5. **Aggregation** — a caller may request aggregation, but `aggregate_proofs` refuses at the unwired recursive-proving step and never fabricates an aggregated blob (§7.2). An `AggregatedProof` carries no signature; v2.1.0 defines its canonical DCS encoding (§7.1.1) and admission path (§7.4), neither shipped. An admitting caller MUST verify the enclosing signed PCE with `verify_pce` (which for a `Recursive` PCE decodes the aggregate and calls `verify_aggregate`) and MUST enforce the §7.4 checks; it MAY additionally call `verify_aggregated` on the decoded aggregate (§7.1, §7.3, §7.4).

### Role transitions

The PCE verification and attachment paths are stateless functions; only the `VerifierRegistry` entry has a lifecycle (registered → expired/evicted) and it is deterministic given `current_epoch` (§5.2, §10). Verification does not inspect `expires_at`: the caller MUST call `evict_expired(current_epoch)` before `verify_pce` and pass the post-eviction registry (§5.2, §5.4).

### Out-of-scope roles

Proof-system backend implementers, stake custody, slashing adjudication and consensus participation are outside PCE; they belong to the proof substrate (RFC-0854), the network governance layers and the mission overlay. PCE refuses invalid proofs and never executes slashes.

## Specification

### 1. System Architecture

```mermaid
flowchart TB
    subgraph Producer["Proof Producer"]
        COMP[Computation]
        PROVE[Prover]
        COMP --> PROVE
    end

    subgraph PCE["Proof-Carrying Envelope"]
        ENV[DOT DeterministicEnvelope]
        PSE[proof_system_id]
        PC[proof_commitment]
        PIR[public_input_root]
        PB[proof_blob]
        EM[execution_model]
        PAR[parent_proof_commitment]
        SIG[proof_signature]
    end

    subgraph Transport["DOT Transport"]
        GW[Gateway]
        CAR[Carrier Platform]
    end

    subgraph Verifier["Proof Verifier"]
        SIGV[Signature Check]
        POL[Mission Policy]
        ROOT[Public Input Root]
        VPS[Verifier Registry Lookup]
        VER[Backend Verification]
        CON[Consensus Integration - planned]
    end

    PROVE --> PB
    PROVE --> PC
    PROVE --> PIR
    ENV --> PCE
    PSE --> SIG
    PC --> SIG
    PIR --> SIG
    PB --> PC
    EM --> SIG
    PAR --> SIG
    PCE --> GW
    GW --> CAR
    CAR --> SIGV
    SIGV --> POL
    POL --> ROOT
    ROOT --> VPS
    VPS --> VER
    VER --> CON
```

### 2. Proof-Carrying Envelope Structure

The canonical Rust definition is `ProofCarryingEnvelope` in
`crates/octo-network/src/dot/pce/envelope.rs`; `dps::envelope` re-exports it so
there is one type, one wire layout, one signing preimage and one set of rules.

```rust
/// A DOT envelope with an attached zero-knowledge proof (RFC-0859 §2).
#[derive(Debug, Clone)]
pub struct ProofCarryingEnvelope {
    /// The underlying DOT envelope (RFC-0850)
    pub envelope: DeterministicEnvelope,
    /// Identifier for the proof system used (§3.1)
    pub proof_system_id: u16,
    /// BLAKE3-256 of the proof blob for integrity verification
    pub proof_commitment: [u8; 32],
    /// Merkle root of `[binding_leaf] || public_inputs` (§2.1)
    pub public_input_root: [u8; 32],
    /// The serialized proof bytes (opaque to transport, verified by backend)
    pub proof_blob: Vec<u8>,
    /// Execution model used (§3.2)
    pub execution_model: u16,
    /// Parent proof commitment for recursive aggregation; only valid for `Recursive`
    pub parent_proof_commitment: Option<[u8; 32]>,
    /// Ed25519 signature over `signing_bytes` by `envelope.source_peer` (§2.3)
    pub proof_signature: [u8; 64],
}
```

`PartialEq` and `Eq` are implemented manually in
`dot/pce/envelope.rs` because `DeterministicEnvelope` does not derive them;
the derive list above is the one the source carries.

#### 2.1 Hashing and Merkle Derivation

- `proof_commitment = BLAKE3-256(proof_blob)`.
- `binding_leaf = BLAKE3-256(domain || envelope.to_wire_bytes() ||
proof_system_id_be16 || execution_model_be16 || parent_tag ||
parent_or_zeros32)` where `domain = "cipherocto/pce/binding/v2"`,
  `envelope.to_wire_bytes()` is the 282-byte RFC-0850 wire form (including the
  DOT signature), and `parent_tag = 0x00` with 32 zero bytes when
  `parent_proof_commitment` is `None` and `parent_tag = 0x01` with the 32-byte
  parent when `Some` (so `None` and `Some([0; 32])` differ). Hashing the full
  wire form commits every RFC-0850 field — including `network_id`,
  `mission_id`, `envelope_id`, `source_peer`, `origin_gateway`,
  `logical_timestamp`, `ttl_hops`, `payload_hash`, `route_trace_root`, `flags`
  and `signature` — so changing any envelope field, including `network_id`,
  changes the leaf. Because a sender can recompute the leaf, root and signature
  for a different `network_id`, binding a proof to the receiving network is
  enforced by `MissionProofPolicy::network_id` in `verify_pce` (§5.2 step 3,
  §8.1), not by the root alone. The binding leaf is part of the signed root,
  **not** of the proof's public inputs: the backend verifier at §5.2 step 5
  receives the verification key, the `PceStatement` (system id, execution model
  and `public_inputs`) and `proof_blob`. A sender holding
  `envelope.source_peer` can therefore change any envelope field, recompute
  `binding_leaf`, `public_input_root` and `proof_signature`, and reuse the same
  `proof_blob` over unchanged `public_inputs`. Cryptographically binding a
  proof to an envelope requires the proof system itself to commit the binding
  leaf in its public inputs; that construction is not specified here and is
  forward-engineering guidance (§Compatibility).
- `public_input_root = Merkle([binding_leaf] || public_inputs)` under the
  domain tag `"cipherocto/pce/public-inputs/v1"`.
- **Merkle construction** (implemented in `crates/octo-network/src/dot/pce/verify.rs`;
  it is not the `common::merkle` function): this is the RFC 6962 Merkle Tree
  Hash split rule over domain-tagged 32-byte leaves:
  - `leaf_hash(domain, leaf) = BLAKE3(0x00 || domain || leaf)`;
  - internal node `BLAKE3(0x01 || left || right)`;
  - for `n > 1` leaves, split at `k` = the largest power of two strictly less
    than `n`: `MTH = internal(MTH(leaves[..k]), MTH(leaves[k..]))`;
  - an odd trailing leaf is a subtree of its own and is NEVER duplicated
    (`[b, x, y]` and `[b, x, y, y]` therefore have different roots);
  - an empty leaf list yields 32 zero bytes. Because a zero root is refused by
    validation (§5.2), at least one leaf (the binding leaf) is always present.
- The aggregation root uses the same RFC 6962 construction with the domain tag
  `"cipherocto/pce/aggregation/v1"` (§7.2), so a public-input root and an
  aggregation root over the same 32-byte values are unrelated.

#### 2.2 Canonical DCS Wire Layout

The PCE is encoded with RFC-0126 DCS as a struct whose field ids are 1 through
8 in declared order:

| Field ID | Type                      | Encoding                                                           |
| -------- | ------------------------- | ------------------------------------------------------------------ |
| 1        | embedded DOT envelope     | DCS bytes of the 282-byte `DeterministicEnvelope::to_wire_bytes()` |
| 2        | `proof_system_id`         | `u16` big-endian                                                   |
| 3        | `proof_commitment`        | 32 raw bytes                                                       |
| 4        | `public_input_root`       | 32 raw bytes                                                       |
| 5        | `proof_blob`              | RFC-0127 DCS `Blob` (4-byte big-endian length + bytes)             |
| 6        | `execution_model`         | `u16` big-endian                                                   |
| 7        | `parent_proof_commitment` | DCS `Option`: `0x00` for `None`, `0x01` then 32 bytes for `Some`   |
| 8        | `proof_signature`         | 64 raw bytes                                                       |

- `MAX_PROOF_BLOB_SIZE = 16_777_216` (16 MiB). `proof_blob` and
  `aggregated_blob` MUST NOT exceed it. A reference STWO proof of the
  `capability_zk` circuit is 6,289,495 bytes (`docs/architecture/zk-stwo-cairo-executable-recipe.md`
  §7), so the v2.0.4 1 MiB bound cannot carry a real STWO proof. The field is
  encoded as an RFC-0127 `Blob`, not as a `dcs_serialize_bytes` field: Blob
  shares the `[u32_be length][data]` wire shape but has a 4 GB ceiling instead
  of the 1 MiB `DCS_MAX_LENGTH` limit, and RFC-0127 makes
  `serialize_blob` the typed entry point for a Blob field. The PCE constant
  is the stricter 16 MiB bound. Both encoder and decoder MUST enforce
  `length <= MAX_PROOF_BLOB_SIZE` and MUST reject a larger length before
  allocating the payload.
- `MAX_PUBLIC_INPUTS = 1024`. A PCE verification call MUST refuse a
  `public_inputs` list longer than this bound with
  `PceError::MalformedProof("public_inputs exceed MAX_PUBLIC_INPUTS")` before
  computing the Merkle root (§5.2 step 4). An intent attachment carries the
  same bound (§6.3).
- The fixed framing overhead excluding `proof_blob` is **455 bytes** when the
  parent is absent and **487 bytes** when present (the parent adds 32 bytes in
  field 7). The total record length is `455 + len(proof_blob)` or
  `487 + len(proof_blob)`.
- The decoder is schema-driven: it expects field ids 1 through 8 in order and
  rejects an out-of-order or unknown field id, trailing bytes, an option tag
  other than `0x00`/`0x01`, an embedded envelope whose length is not 282, an
  unknown `proof_system_id`, an unknown `execution_model`, and an oversized
  blob. It does not run validation; callers MUST call `validate()`.
- **Shipped status.** The shipped `dot/pce` code still uses
  `MAX_PROOF_BLOB_SIZE = 1_048_576` and `dcs_serialize_bytes` for field 5, and
  it defines no `MAX_PUBLIC_INPUTS` bound. Raising the blob bound and switching
  field 5 to the RFC-0127 Blob serializer are normative requirements of
  v2.1.0 carried by the implementation mission, not claims about the shipped
  code.

#### 2.3 Signature Coverage

`proof_signature` is an Ed25519 signature by the key whose public bytes equal
`envelope.source_peer`, over the following domain-separated, exactly-serialized
preimage (no hashing of the preimage):

```text
"cipherocto/pce/signing/v1" ||
envelope.to_wire_bytes() (282 bytes, including the DOT signature) ||
proof_system_id (u16, big-endian) ||
proof_commitment (32 bytes) ||
public_input_root (32 bytes) ||
execution_model (u16, big-endian) ||
parent_tag (0x00 or 0x01) ||
parent_or_zeros32 (32 bytes)
```

- The full inner envelope (all RFC-0850 fields, its `mission_id`,
  `route_trace_root`, `flags`, `ttl_hops`, `version` and its own Ed25519
  signature) is covered.
- `proof_blob` is covered through `proof_commitment`.
- `proof_signature` itself is not part of the preimage.
- The DOT envelope's `signature` field remains the RFC-0850 envelope signature;
  the PCE signature is never stored in `envelope.signature`.
- `verify_pce` does NOT independently verify `envelope.signature`; it covers
  those 64 bytes in the PCE preimage but leaves the RFC-0850 signature check to
  the DOT layer. A receiver that relies on the embedded envelope's own
  signature MUST verify it under RFC-0850 in addition to calling `verify_pce`
  (see Implicit Assumptions Audit).
- The verifier resolves the Ed25519 algorithm from its own registry (not from
  the PCE) and checks the signature with `octo_algo_ed25519::verify_dispatch`
  against `envelope.source_peer`; any failure is `PceError::InvalidSignature`.

#### 2.4 Construction Algorithm

```text
1. Compute the proof using the appropriate prover backend (Class B with a deterministic DQA witness or Class C with OS randomness, per §5.3; never Class A)
2. Serialize the proof blob in the proof system's canonical proof encoding (for STWO, the JSON `CairoProofForRustVerifier` of §5.6; the blob is opaque to PCE and is hashed by `proof_commitment`)
3. Compute proof_commitment = BLAKE3-256(proof_blob)
4. Construct the PCE with `ProofCarryingEnvelope::new` (rejects empty or
   oversized blobs; sets public_input_root = 0 and proof_signature = 0)
5. Compute binding_leaf (§2.1) and set
   public_input_root = Merkle([binding_leaf] || public_inputs)
6. For `Recursive`, set parent_proof_commitment to the parent's
   proof_commitment (only `Recursive` may carry a parent; it MUST be non-zero)
7. Sign signing_bytes (§2.3) with `envelope.source_peer`'s Ed25519 key and set
   proof_signature
8. Encode with the §2.2 DCS layout
```

### 3. Proof System Registry

#### 3.1 Supported Proof Systems

```rust
/// Identifies the proof system backend (RFC-0859 §3.1).
#[repr(u16)]
pub enum ProofSystemId {
    /// StarkWare STWO — STARK prover, no trusted setup, SIMD-optimized
    STWO = 0x0001,
    /// RISC Zero — zkVM, RISC-V execution traces
    RiscZero = 0x0002,
    /// SP1 — zkVM, RISC-V, recursive proving
    SP1 = 0x0003,
    /// Winterfell — STARK prover by Meta, AIR-based
    Winterfell = 0x0004,
    /// Halo2 — SNARK, no trusted setup, IPA-based
    Halo2 = 0x0005,
    /// Groth16 — SNARK, smallest proofs, requires trusted setup
    Groth16 = 0x0006,
    /// PLONK — Universal SNARK, no per-circuit trusted setup
    PLONK = 0x0007,
    /// Cairo — StarkWare's native execution model
    Cairo = 0x0008,
    // 0x0009-0xFFFF: Reserved for future proof systems
}
```

`ProofSystemId::from_u16` returns `None` for an unallocated value, which the
pipeline reports as `PceError::UnsupportedSystem`.

#### 3.2 Execution Models

```rust
/// The computation model used for proof generation (RFC-0859 §3.2).
#[repr(u16)]
pub enum ProofCircuitModel {
    /// AIR constraints (STARK-native)
    AIR = 0x0001,
    /// R1CS (rank-1 constraint system, SNARK-native)
    R1CS = 0x0002,
    /// PLONKish (customizable gate constraints)
    PLONKISH = 0x0003,
    /// zkVM (virtual machine execution trace)
    ZkVm = 0x0004,
    /// Recursive composition of inner proofs
    Recursive = 0x0005,
    // 0x0006-0xFFFF: Reserved for future circuit models
}
```

#### 3.3 Proof System Capabilities

**Specified in v2.1.0; not shipped.** `ProofSystemCapabilities` is a
consensus-relevant static capability table. It is the source of the
`execution_model` and `supports_recursion` checks in §5.2 step 3 and is not
optional input: two implementations that disagree on a row produce different
refusal results. The struct carries only consensus-relevant properties;
sizes, verify latencies and circuit-size limits are deployment measurements
and do not live in it.

```rust
/// Normative capability record for one allocated `ProofSystemId`
/// (RFC-0859 §3.3). Returned by `capabilities(system_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProofSystemCapabilities {
    pub system_id: ProofSystemId,
    pub execution_model: ProofCircuitModel,
    pub requires_trusted_setup: bool,
    pub supports_recursion: bool,
    pub quantum_resistant: bool,
}
```

| System     | `ProofSystemId` | `execution_model` | `requires_trusted_setup` | `supports_recursion` | `quantum_resistant` |
| ---------- | --------------- | ----------------- | ------------------------ | -------------------- | ------------------- |
| STWO       | 0x0001          | AIR (0x0001)      | No                       | Yes                  | Yes                 |
| RISC Zero  | 0x0002          | ZkVm (0x0004)     | No                       | Yes                  | Yes                 |
| SP1        | 0x0003          | ZkVm (0x0004)     | No                       | Yes                  | Yes                 |
| Winterfell | 0x0004          | AIR (0x0001)      | No                       | Yes                  | Yes                 |
| Halo2      | 0x0005          | PLONKISH (0x0003) | No                       | Yes                  | No                  |
| Groth16    | 0x0006          | R1CS (0x0002)     | Yes                      | No                   | No                  |
| PLONK      | 0x0007          | PLONKISH (0x0003) | No                       | Yes                  | No                  |
| Cairo      | 0x0008          | AIR (0x0001)      | No                       | Yes                  | Yes                 |

- `capabilities(system_id)` returns `None` for an unallocated id; `verify_pce`
  never reaches the table for an unallocated id because §5.2 step 1 refuses it
  with `UnsupportedSystem` first.
- `execution_model` is the system's native circuit model. `Recursive` (0x0005)
  is an execution **mode** over a system whose `supports_recursion` is true, not
  a value of this column: a PCE with `execution_model == Recursive` may name
  any system with `supports_recursion = Yes`, and its native model is not
  compared. The recursive circuit is pinned by the verification key (§5.6).
- The shipped tree has no `ProofSystemCapabilities` type and no capability
  table; the implementation mission adds them in
  `crates/octo-network/src/dot/pce/proof_type.rs` (or a `capabilities.rs`
  module) and calls them from §5.2 step 3.
- No proof-system backend lives in DPS or PCE: the real STWO verifier is at
  `crates/zk-vendor/stwo-sys`, and `verify_pce` refuses at its verifier step
  until a backend is wired (§5.6).

### 4. Proof Types

#### 4.1 Supported Proof Types

```rust
/// The semantic type of proof attached to an envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ProofType {
    /// AI inference execution proof (RFC-0630)
    InferenceProof = 0x0001,
    /// Dataset integrity proof (RFC-0631)
    DatasetIntegrityProof = 0x0002,
    /// Mission execution correctness proof
    MissionExecutionProof = 0x0003,
    /// Relay behavior proof
    RelayProof = 0x0004,
    /// Validator attestation proof
    ValidatorAttestation = 0x0005,
    /// Aggregated recursive proof (RFC-0650)
    AggregatedProof = 0x0006,
    /// Membership proof
    MembershipProof = 0x0007,
    /// State transition proof
    StateTransitionProof = 0x0008,
    // 0x0009-0xFFFE: Reserved for future proof types
    // 0xFFFF: Custom proof type (use ProofTypeValue::Custom)
}

/// Proof type with support for custom types beyond the standard range.
pub enum ProofTypeValue {
    /// Standard proof type from the enum
    Standard(ProofType),
    /// Custom proof type with application-defined identifier
    Custom(u16),
}
```

The PCE v2 wire record (§2.2) carries **no** `proof_type` field. A proof's
type is carried by the DOM `IntentProofAttachment` that transports the PCE
(§6.2, §6.3), and proof-type routing is enforced against that attachment by
the admission hook (§9.1) and `MissionProofPolicy::check_proof_type` (§8.1).
`verify_pce` itself receives no proof type and does not evaluate
`required_proof_types`.

#### 4.2 Proof Type Metadata (Specified in v2.1.0; not shipped)

`ProofMetadata` is a **derived view**, not a wire record: every field is read
from signed records the pipeline already holds, so no field is inert and no
new wire bytes are added. It is constructed by the admission hook after the
attachment and PCE have been decoded, and is not serialized anywhere.

```rust
/// Derived metadata for a verified proof (RFC-0859 §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofMetadata {
    /// Claimed proof type from the signed `IntentProofAttachment`
    pub proof_type: u16,
    /// Proof system from the PCE wire record
    pub proof_system: u16,
    /// Circuit model from the PCE wire record
    pub execution_model: u16,
    /// Mission from the embedded DOT envelope
    pub mission_id: [u8; 32],
    /// Logical timestamp from the embedded DOT envelope
    pub logical_timestamp: u64,
}
```

- `proof_type` comes from `attachment.proof_type`; `proof_system` and
  `execution_model` come from the PCE; `mission_id` and `logical_timestamp`
  come from `pce.envelope`.
  `ProofMetadata::from_parts(attachment, pce, expected_intent_id)` compares
  `attachment.intent_id` to the caller's `expected_intent_id` and refuses a
  mismatch with `PceError::IntentMismatch { expected, actual }` (the §6.2
  order), so the view cannot pair an attachment with an unrelated intent; the
  caller supplies the same expected id it passes to `validate_for_intent` and
  the admission hook (§9.1 step 5). The third parameter is required
  because neither `ProofCarryingEnvelope` nor the attachment carries the
  receiver's expected intent id.
- The v2.0.4 planned fields `generation_timestamp`, `computation_hash`,
  `dataset_hash` and `mission_id: Option<[u8; 32]>` are dropped: the PCE and
  attachment wire records carry none of them, and a derived view with fields
  that are always absent would be inert. A storage or indexing consumer that
  needs them reads them from the application's `public_inputs`, not from
  `ProofMetadata`.
- `proof_type` is a **sender-claimed routing label**, not a proof-system
  verdict: it is authenticated only as part of the signed DOM intent payload
  (§9.1) and the intent-type mapping (§6.2). It does not cryptographically
  prove that the computation belongs to a semantic class. The soundness of a
  proof comes from statement binding to the circuit pinned by the registered
  verification key (§5.6); with the shipped one-key-per-system
  `VerifierRegistry` (§10), a deployment runs one registered circuit per proof
  system. Selecting among multiple circuits per system by `proof_type` is
  Future Work F12.

### 5. Verification Pipeline

#### 5.1 Deterministic Verification

Verification MUST be deterministic at the consensus boundary. The return
convention is:

- `Ok(VerificationResult::Valid)` or `Ok(VerificationResult::Invalid)` only when
  a wired verifier backend reaches a cryptographic verdict.
- Every structural, signature, policy, input-root or unwired-verifier refusal is
  an `Err(PceError)`.

```rust
/// Cryptographic verdict from a wired verifier (RFC-0859 §5.1).
/// Structural refusals are carried by `PceError`.
#[repr(u8)]
pub enum VerificationResult {
    /// Proof is valid — verification succeeded
    Valid = 0x00,
    /// Proof is invalid — verification failed
    Invalid = 0x01,
}
```

There are no `UnsupportedSystem`, `MalformedProof` or `InputMismatch`
`VerificationResult` variants; those conditions are `PceError` values.

#### 5.2 Verification Algorithm

```text
function verify_pce(pce, public_inputs, policy, current_timestamp,
                    sender_algorithm, registry):
    // 1. Structural validation (ProofCarryingEnvelope::validate), in order:
    //    1a. proof_system_id known          -> Err(UnsupportedSystem(id))
    //    1b. execution_model known          -> Err(MalformedProof(...))
    //    1c. proof_blob.length <= MAX_PROOF_BLOB_SIZE (16 MiB) -> Err(ProofBlobTooLarge{actual,limit})
    //    1d. proof_blob non-empty           -> Err(MalformedProof("empty proof_blob"))
    //    1e. public_input_root != 0         -> Err(MalformedProof(...))
    //    1f. BLAKE3(proof_blob) == commitment -> Err(CommitmentMismatch)
    //    1g. Recursive iff parent Some(non-zero) -> Err(MalformedProof(...))
    validate(pce)

    // 2. PCE signature (§2.3)
    if not Ed25519_verify(sender_algorithm, pce.envelope.source_peer,
                          pce.signing_bytes(), pce.proof_signature):
        return Err(InvalidSignature)

    // 3. Mission policy (§8.1) and capability compatibility (§3.3)
    if pce.envelope.mission_id != policy.mission_id:
        return Err(MissionMismatch)
    if pce.envelope.network_id != policy.network_id:
        return Err(PolicyRejected)
    if pce.proof_system_id not in policy.allowed_proof_systems:
        return Err(PolicyRejected)
    caps = capabilities(pce.proof_system_id)
    if pce.execution_model == Recursive:
        if not caps.supports_recursion:
            return Err(PolicyRejected)
    else if caps.execution_model != pce.execution_model:
        return Err(PolicyRejected)
    if policy.require_aggregation and pce.execution_model != Recursive:
        return Err(PolicyRejected)
    if current_timestamp < pce.envelope.logical_timestamp:
        return Err(PolicyRejected)
    if current_timestamp - pce.envelope.logical_timestamp > policy.max_proof_age:
        return Err(PolicyRejected)

    // 4. Public input root (§2.1)
    if public_inputs.len() > MAX_PUBLIC_INPUTS:
        return Err(MalformedProof("public_inputs exceed MAX_PUBLIC_INPUTS"))
    if Merkle([pce.binding_leaf()] || public_inputs) != pce.public_input_root:
        return Err(InputMismatch)

    // 5. Verifier lookup and backend verification (§5.6)
    entry = registry.lookup(pce.proof_system_id)
    if entry is None or entry.backend is None:
        return Err(NoVerifierWired(pce.proof_system_id))
    // The verification key is entry.verification_key and the backend is
    // entry.backend. For a Recursive PCE, proof_blob is the canonical
    // AggregatedProof encoding (§7.1.1): decode it (the codec wraps every
    // decode or verify_structure failure as Err(MalformedProof), §7.1.1),
    // require aggregation_system ==
    // proof_system_id (else Err(StatementMismatch)), and call
    // verify_aggregate. For every other execution model, call verify_proof
    // with the canonical statement (system id, execution model and
    // public_inputs); the backend compares the proof's committed statement
    // to `statement` before returning Valid (§5.6). `binding_leaf` is
    // checked by step 4 but is not a proof input (§2.1).
    if pce.execution_model == Recursive:
        agg = AggregatedProof::from_canonical_dcs_bytes(pce.proof_blob)
        if agg.aggregation_system != pce.proof_system_id:
            return Err(StatementMismatch("aggregation_system"))
        return entry.backend.verify_aggregate(entry.verification_key, &agg)
    statement = PceStatement {
        proof_system_id: pce.proof_system_id,
        execution_model: pce.execution_model,
        public_inputs: public_inputs,
    }
    return entry.backend.verify_proof(entry.verification_key, statement, pce.proof_blob)
```

**Shipped status.** `verify_pce` in
`crates/octo-network/src/dot/pce/verify.rs` implements steps 1–4 and the
registry lookup, and returns `PceError::NoVerifierWired` at step 5 because no
backend is wired. It never returns a `VerificationResult` value today. The
`VerifierRegistry` is keyed by `proof_system_id` and is the single source of
the `verification_key`; the backend trait and `entry.backend` field are
specified in v2.1.0 (§5.6) and are not shipped. The v2.1.0 capability checks in
step 3 and the `MAX_PUBLIC_INPUTS` check in step 4 are not shipped either
(§2.2, §3.3).

**Preconditions on the caller.** Step 2 proves possession of the Ed25519 key
named by `envelope.source_peer`; it does NOT authorize that key for the
mission, which MUST be checked by the admission layer through RFC-0009
identity and mission membership. Network binding is enforced by step 3: the
caller supplies a policy whose `network_id` equals the receiving network, so a
PCE minted for another network (even with a recomputed root and a valid
signature) is refused with `PolicyRejected` once the mission id matches (a
mission mismatch is reported first as `MissionMismatch`). The backend proof is
verified over the `PceStatement` built from `public_inputs` (plus the system id
and execution model) for a non-`Recursive` PCE, or over the decoded aggregate
for a `Recursive` PCE; `binding_leaf` is authenticated by the signed root, not
by the proof (§2.1, §5.2 step 5, §5.6). Step 5 reads the registry exactly as
passed: `verify_pce` does not consult `expires_at`, so the caller MUST call
`VerifierRegistry::evict_expired(current_epoch)` before calling. `current_epoch`
is the shared admission epoch: every verifying node MUST use the same
`current_epoch` for an admission decision, so the post-eviction registry —
derived from that shared epoch — is the consensus input (§5.4, §10).
`verify_pce` is stateless and performs no replay detection; the RFC-0850 §11.2
replay cache keyed by `envelope_id` is the admission-layer replay check, and
`max_proof_age` is only a freshness bound.

#### 5.3 RFC-0008 Execution Class Mapping

| Operation                                    | Class   | Rationale                                                                  |
| -------------------------------------------- | ------- | -------------------------------------------------------------------------- |
| Proof generation (deterministic DQA witness) | Class B | Deterministic witness, off-chain (RFC-0854 §2)                             |
| Proof generation (OS random)                 | Class C | Non-deterministic randomness (RFC-0854 §2)                                 |
| Proof serialization (RFC-0126 DCS)           | Class A | Canonical byte encoding (aligned with RFC-0854)                            |
| PCE envelope serialization (RFC-0126 DCS)    | Class A | Canonical byte encoding (§2.2)                                             |
| Proof commitment computation (BLAKE3-256)    | Class A | Deterministic hash of proof blob                                           |
| Public input root computation (Merkle)       | Class A | Deterministic Merkle root (§2.1)                                           |
| Proof verification                           | Class A | Deterministic verification algorithm                                       |
| Aggregated proof verification                | Class A | Deterministic: structural root check O(`proof_count`), backend check O(1)  |
| Proof system selection (backend selection)   | Class B | Mission-configured, deterministic lookup, not consensus-ordered (RFC-0854) |
| Recursive aggregation (proving)              | Class B | Deterministic given child proofs (RFC-0854)                                |
| Signature verification                       | Class A | Ed25519 deterministic verification                                         |

**Critical invariant:** Proof generation with a deterministic DQA witness is
Class B and proving that consumes OS randomness is Class C; generation is never
Class A. Proof verification is Class A (deterministic). Consensus depends ONLY
on verification results, never on generation details.

#### 5.4 Canonical Proof Boundary (CRITICAL)

This is the hard determinism boundary for PCE. Violation is a consensus-critical bug.

**Consensus NEVER depends on:**

- Prover runtime or implementation (different provers may use different algorithms)
- Hardware acceleration used for proving (GPU, FPGA, ASIC, CPU)
- Proving time or wall-clock duration (proof generation is Class B with a deterministic witness or Class C with OS randomness per §5.3, never consensus Class A)
- Measured verification latency or node hardware speed
- Memory layout during proof generation (heap vs stack, allocator behavior)
- Parallel execution order during proving (thread scheduling, work-stealing)
- Witness generation order (intermediate computation order)
- Proof blob byte equality (the same logical proof may serialize differently)

**For `verify_pce`, consensus MAY depend ONLY on:**

- `public_inputs` — the claimed inputs to computation (Merkle-committed with the binding leaf in §2.1)
- `pce` — the decoded `ProofCarryingEnvelope` record: its `envelope` (all RFC-0850 fields, including `mission_id`, `logical_timestamp`, `network_id`, `source_peer`, `payload_hash`, `route_trace_root`, `flags`, `ttl_hops` and `signature`), `proof_commitment`, `public_input_root`, `execution_model`, `parent_proof_commitment` and `proof_signature`; every field is covered by the binding leaf, the signing preimage or the checks of §2 and §5.2 (including the §5.2 step 2 signature check)
- `proof_system_id` — the proof system identifier from the envelope
- `verification_key` — the key resolved from the verifier registry for that system
- `backend` — the `PceBackend` implementation registered in `verifier_registry_state` for that system (§5.6); its deterministic algorithm is the `canonical_verifier`
- `statement` — `PceStatement { proof_system_id, execution_model, public_inputs }`, derived from `pce` and `public_inputs` (§5.6)
- `current_epoch` — the shared admission epoch passed to `evict_expired(current_epoch)` to produce `verifier_registry_state`; verifying nodes MUST use the same `current_epoch` for an admission decision (the same class of requirement as `current_timestamp`), and `verify_pce` does not take the epoch itself (§5.2, §10)
- `verifier_registry_state` — the `VerifierRegistry` after `evict_expired(current_epoch)` for that shared epoch, including each entry's `backend`; `verify_pce` reads that state as-is (§5.2, §10)
- `canonical_verifier` — the proof system's deterministic verification algorithm
- `proof_bytes` — the serialized proof blob (as committed in `proof_commitment`)
- `mission_policy` — the network id, mission id, allowed systems, aggregation requirement and logical-time age bound; its `required_proof_types` field (§8.1) is not read by `verify_pce` and is evaluated only by the admission hook's `check_proof_type`
- `current_timestamp` — the caller-supplied logical timestamp used by the policy age and future-time check (§8.1); verifying nodes MUST use the same logical time for an admission decision
- `sender_algorithm` — the RFC-0009 algorithm identifier the verifier resolves from its own registry for `envelope.source_peer` (§2.3); the PCE carries no algorithm field
- `verification_result` — the deterministic result (`Valid` / `Invalid`)
- the PCE signature check over the §2.3 preimage

**Upon admission, consensus MAY additionally depend ONLY on the §9.1 hook inputs:** the `OverlayIntent` (all fields: `intent_id`, `intent_type`, `mission_id`, `sender_id`, `sequence`, `logical_timestamp`, `expiration`, `payload_root`, `economic_weight`, `execution_class` and `signature`), the attachment `payload` bytes, `attachment.proof_type` (the claimed routing label carried by the `IntentProofAttachment`, part of the signed DOM intent payload), `required_proof_types` (via `policy.check_proof_type`), `replay_cache`, `sequence_tracker`, `pending_count`, `config`, `envelope_replay_cache` and the out-of-band sender authorization of §9.1 step 16. These are the existing DOM admission inputs and the deterministic check list of §9.1; they are not extra `verify_pce` inputs. A consensus caller that admits through §9.1 MUST use exactly these inputs.

**Enforcement status.** Within this crate, `verify_pce` and `verify_aggregated`
are the only non-test pipeline functions that return a `VerificationResult`: `verify_pce` handles
a single PCE and `verify_aggregated` handles an `AggregatedProof` (§7.3). Both
refuse at their verifier step with `PceError::NoVerifierWired` because no
backend is wired in the shipped code, and no consensus integration point calls
either yet. v2.1.0 specifies the backend boundary (§5.6) and the DOM admission
hook (§9.1); neither is shipped. A caller that admits or acts on a PCE MUST
call `verify_pce`; a caller that admits or acts on an aggregated proof MUST
verify its enclosing signed PCE with `verify_pce` and enforce the §7.4 checks
(decode the aggregate and MAY additionally run `verify_aggregated`, §7.4 step
5). The rule that consensus depends only on the
inputs above is a requirement on the integrator and is not enforced by a caller
outside `#[cfg(test)]` in this tree.

**Violation of this boundary is a consensus-critical bug.**

#### 5.5 Parallel Verification

Proofs on independent envelopes MAY be verified in parallel. Verification of a
single proof MUST be sequential and deterministic.

```text
par_for pce in envelope_batch:
    result[pce] = verify_pce(pce, ...)

// Results are deterministic regardless of parallel execution order
// because each verification is independent
```

#### 5.6 Verifier Backend Boundary

**Specified in v2.1.0; not shipped.** This is the boundary between the PCE
pipeline and a named proof-system verifier. It defines one trait in core and a
per-system adapter crate implements it (extension over enumeration: adding a
backend does not add a central enum arm in `verify_pce`).

```rust
/// Canonical verification statement handed to a backend (RFC-0859 §5.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PceStatement {
    pub proof_system_id: u16,
    pub execution_model: u16,
    pub public_inputs: Vec<[u8; 32]>,
}

/// A proof-system backend (RFC-0859 §5.6).
///
/// Implementors are Layer D/E extension crates; `octo-network` never depends
/// on a concrete backend. `Debug + Send + Sync` are required because the
/// registry entry is an `Arc<dyn PceBackend>`.
pub trait PceBackend: std::fmt::Debug + Send + Sync {
    /// Verify a non-`Recursive` `proof_blob` against `verification_key` and
    /// `statement`. A backend that receives `statement.execution_model ==
    /// Recursive` here MUST return `Err(PceError::StatementMismatch(...))`
    /// and never `Valid`; `verify_pce` routes Recursive PCEs to
    /// `verify_aggregate` (§5.2 step 5).
    fn verify_proof(
        &self,
        verification_key: &[u8],
        statement: &PceStatement,
        proof_blob: &[u8],
    ) -> Result<VerificationResult, PceError>;

    /// Verify an `AggregatedProof` (§7.4) against `verification_key`. This is
    /// the only verification entry point for a `Recursive` PCE (§5.2 step 5).
    /// It MUST NOT return `Valid` unless the recursive proof was made for the
    /// circuit pinned by `verification_key` and `aggregate.aggregated_blob`
    /// verifies under it; verdicts follow the same parse -> binding -> verify
    /// order and error mapping as `verify_proof`. A backend that supports no
    /// recursive circuit returns `Err(PceError::NoVerifierWired(system))`,
    /// which is the default.
    fn verify_aggregate(
        &self,
        _verification_key: &[u8],
        aggregate: &AggregatedProof,
    ) -> Result<VerificationResult, PceError> {
        Err(PceError::NoVerifierWired(aggregate.aggregation_system))
    }
}
```

- `VerifierEntry` (§10) gains `pub backend: Option<Arc<dyn PceBackend>>`. A
  `None` backend is indistinguishable from a missing entry at §5.2 step 5:
  both are `Err(PceError::NoVerifierWired(proof_system_id))`.
- **Statement encoding.** The bytes a backend's FFI receives are
  `PCE_STATEMENT_DOMAIN || dcs_struct(fields 1–3)`, where
  `PCE_STATEMENT_DOMAIN = "cipherocto/pce/statement/v1"` and the fields are:
  field 1 `proof_system_id` (`u16` big-endian), field 2 `execution_model`
  (`u16` big-endian), field 3 `public_inputs` (`DVEC<32-byte>`:
  `u32_be(count)` then each 32-byte leaf in order). `PceStatement` is a
  caller-to-backend encoding, not a consensus-hashed record.
- **Binding obligation.** A backend MUST NOT return `Ok(VerificationResult::Valid)`
  unless it has checked, against the proof's own committed public data, that:
  1. the proof was made for the circuit/program pinned by
     `verification_key` (full program identity, not only a wrapper header);
  2. the proof's committed public memory commits exactly
     `statement.public_inputs` in order, with no missing or extra value;
  3. the proof's declared circuit model and proof system match
     `statement.execution_model` and `statement.proof_system_id`.
     A mismatch is `Err(PceError::StatementMismatch(...))` on the first
     mismatching check, in the order program identity → public inputs → system
     and model. A system whose proof encoding carries no separate declared
     system/model field (such as STWO; see the named-system bullets below)
     satisfies item 3 by checking that `statement` names the system and
     execution model the adapter implements; that check still runs last, after
     items 1 and 2. A backend
     MUST NOT trust a proof's self-described statement; the
     `verify_cairo` upstream check validates that a proof is internally
     consistent for _whatever_ claim it carries, so comparing that claim to
     `statement` is the backend's job.
- **Recursive routing.** For `pce.execution_model == Recursive`, `verify_pce`
  step 5 decodes the canonical `AggregatedProof` and calls
  `entry.backend.verify_aggregate(entry.verification_key, &agg)`;
  `verify_proof` is never called for a `Recursive` statement. A `Recursive` PCE
  has no `PceStatement`-based binding check: its binding is the enclosing signed
  PCE (proof commitment and root, §2.1, §2.3) plus
  `aggregate.aggregation_system == pce.proof_system_id`. `verify_aggregated`
  (§7.3) is the same backend call on a decoded aggregate.
- **Verdict mapping and order.** The backend processes a call in this order:
  1. parse `verification_key` and `proof_blob`; a malformed key or blob is
     `Err(PceError::MalformedProof(...))` (a malformed VK may also be
     `Err(PceError::MalformedProof("malformed verification_key"))` — it is a
     refusal, never a verdict);
  2. run the binding checks, returning `Err(PceError::StatementMismatch(...))`
     on mismatch;
  3. run the proof system's deterministic cryptographic verification: success
     returns `Ok(VerificationResult::Valid)`, cryptographic rejection returns
     `Ok(VerificationResult::Invalid)`.
     No other path returns `Valid`. The order is normative because two
     implementations must report the same refusal for the same input.
- **Determinism and isolation.** A backend MUST be deterministic (no clock,
  hardware measurement, randomness, network or filesystem input in the
  verdict) and MUST NOT return `Valid` from a catch-all error path. A backend
  that calls a foreign library MUST catch unwinding panics at that boundary and
  map a panic to `Ok(VerificationResult::Invalid)`; a panic must never unwind
  across an FFI boundary, and the foreign library MUST NOT be built with
  `panic = "abort"` for a path that can panic on attacker-supplied bytes.
- **Named system — STWO (0x0001).** The STWO adapter lives outside
  `octo-network` (the real verifier is `crates/zk-vendor/stwo-sys`,
  `cairo_air::verifier::verify_cairo::<Blake2sMerkleChannel>`). It MUST:
  - decode `proof_blob` as the UTF-8 JSON serialization of
    `CairoProofForRustVerifier<Blake2sMerkleHasher>` produced by `stwo_prove`;
    a parse failure is `Err(MalformedProof("invalid STWO proof JSON"))`;
  - decode `verification_key` as the DCS struct of §5.6.1; a malformed VK is
    `Err(MalformedProof("malformed STWO verification key"))`;
  - run the binding checks in the normative order of the binding obligation:
    first program identity — compare `proof.preprocessed_trace_variant` to the
    VK variant and compare the full
    `proof.claim.public_data.public_memory.program` values, in order, to the
    VK program values, requiring equal length (this is wider than the six-word
    wrapper-header constant `NOT_RETURNING_HEADER_SIZE = 6` recorded in
    `docs/architecture/zk-stwo-cairo-executable-recipe.md` §9; the PCE adapter
    compares the full program values); then public
    inputs — compare `proof.claim.public_data.public_memory.output` to the
    statement, requiring `output.len() == statement.public_inputs.len()` and,
    for each index `i`, `output[i].1` equal to the `[u32; 8]` word decoded
    from `statement.public_inputs[i]` (each consecutive 4-byte big-endian
    group is one limb, limb 0 first); then system and model — accept only
    `statement.proof_system_id == 0x0001` and
    `statement.execution_model == AIR (0x0001)`, otherwise
    `Err(StatementMismatch)`. A circuit used with PCE therefore MUST place its
    application public inputs in the public memory output section; the
    capability_zk circuit's current single return value (`trace_root`) does
    not satisfy this and is a circuit ABI change, not a harness change
    (`docs/architecture/zk-stwo-cairo-executable-recipe.md` §8b). A
    `Recursive` PCE is never passed to `verify_proof` because `verify_pce`
    routes it to `verify_aggregate` (§5.2 step 5);
  - call `verify_cairo::<Blake2sMerkleChannel>` on the parsed proof only after
    the binding checks, mapping success to `Valid` and a verification error or
    caught panic to `Invalid`;
  - STWO's `verify_aggregate` keeps the trait default
    `Err(PceError::NoVerifierWired(0x0001))`: `supports_recursion = Yes`
    (§3.3) is a property of the STWO system, not a shipped recursive
    verifier; a deployment that admits `Recursive` STWO PCEs must supply a
    backend whose `verify_aggregate` returns a verdict.
  - **FFI requirement.** The PCE statement binding cannot be done in the
    stable-rust workspace crate because parsing `CairoProofForRustVerifier`
    requires the nightly STWO crates. The STWO cdylib MUST therefore expose a
    PCE entry point that receives `(proof_blob, statement_bytes,
verification_key_bytes)` and performs parse, binding and
    `verify_cairo` inside the cdylib, returning a deterministic code:
    `0 = Valid`, `1 = MalformedProof`, `2 = Invalid`, `3 = StatementMismatch`,
    `4 = internal/panic` (mapped to `Invalid` by the adapter). The existing
    `stwo_verify(proof, public)` entry point does not perform statement
    binding — it `let _public = ...` and ignores its `public` bytes — and
    `zk-verifier`'s `canonicalize_public` encoding is a different statement
    format; neither is the PCE boundary. A new entry point and ABI bump are
    required, and the existing `zk_verifier` capability path is not changed by
    this RFC.

##### 5.6.1 STWO Verification Key Encoding

The STWO `verification_key: Vec<u8>` is a DCS struct with field ids 1–3 in
order:

| Field ID | Type            | Encoding                                                                                    |
| -------- | --------------- | ------------------------------------------------------------------------------------------- |
| 1        | `version`       | `u16` big-endian; MUST be `0x0001`                                                          |
| 2        | `trace_variant` | `u16` big-endian: `0 = Canonical`, `1 = CanonicalWithoutPedersen`, `2 = CanonicalSmall`     |
| 3        | `program`       | `DVEC<32-byte>`: `u32_be(count)` then each program memory value as 8 big-endian `u32` limbs |

- The field-3 words are the `[u32; 8]` program memory values in order, each
  limb encoded big-endian. `count` MUST be non-zero and MUST equal
  `proof.claim.public_data.public_memory.program.len()`.
- The VK is the circuit identity. It is distributed by the VK management
  amendment (RFC-0854p-a); this RFC does not define its distribution.
- **Shipped status.** The shipped `crates/zk-vendor/stwo-sys::stwo_verify`
  ignores the `public` argument, does not compare program/output memory to an
  expected statement, crosses the FFI boundary without `catch_unwind`, and
  the shipped `dot/pce` `VerifierEntry` has no `backend` field and no
  `PceBackend` trait. None of the §5.6 obligation is enforced by shipped code;
  the implementation mission adds it.

### 6. Proof Attachment Protocol

#### 6.1 Attaching Proofs to Envelopes

Any DOT envelope MAY have a proof attached by producing a PCE (§2.4). The
attachment process is the construction algorithm of §2.4; the canonical DCS
encoding is §2.2.

#### 6.2 Intent Proof Attachment (shipped)

The intent-attachment layer is separate from the PCE pipeline. Its shipped
types in `crates/octo-network/src/dot/pce/attachment.rs` are:

```rust
pub struct IntentProofAttachment {
    pub intent_id: [u8; 32],
    pub proof_type: u16,
    pub proof_commitment: [u8; 32],
    pub proof_blob: Vec<u8>,
    pub public_inputs: Vec<[u8; 32]>,
}

pub type VerifyFn = fn(&[u8], &[[u8; 32]]) -> Result<(), PceError>;
```

- `proof_commitment = BLAKE3-256("cipherocto/pce/attachment/v1" || intent_id ||
proof_type_be16 || proof_blob)` is an unkeyed integrity checksum over the
  attachment's public fields. It detects accidental or corrupt edits to
  `intent_id`, `proof_type` and `proof_blob` (a changed field without a
  recomputed commitment fails `verify_commitment` and `validate` returns
  `CommitmentMismatch`), but it does NOT authenticate them: anyone can build a
  new attachment for a different `intent_id` or `proof_type` with a matching
  recomputed commitment. It does not cover `public_inputs`; integrity of
  `public_inputs` comes from the registered `VerifyFn` proof check.
- `IntentProofAttachment::validate(registry)` performs the structural checks,
  in order: an unregistered `proof_type` with
  `PceError::UnsupportedProofType(proof_type)`; a blob larger than
  `MAX_PROOF_BLOB_SIZE` with `ProofBlobTooLarge`; a commitment mismatch (over
  `intent_id`, `proof_type` and `proof_blob`) with `CommitmentMismatch`; and an
  empty blob or empty `public_inputs` with `MalformedProof`.
- `IntentProofAttachment::validate_for_intent(expected_intent_id, intent_type,
registry)` checks that the attachment's **claimed** `intent_id` equals the
  caller's `expected_intent_id` and that its claimed `proof_type` matches the
  type expected for `intent_type`; it fails closed, in order:
  `intent_id != expected_intent_id` with
  `PceError::IntentMismatch { expected, actual }`; an unrecognized `intent_type`
  or a `proof_type` different from the type `intent_type` expects with
  `MalformedProof` (`validate_proof_type_for_intent`, mapping below); then
  `validate(registry)`. The comparison rejects an attachment whose claimed intent
  differs from the target intent. It is NOT authentication: anyone can rebuild
  an attachment with `intent_id = expected_intent_id` and a recomputed unkeyed
  commitment, and `VerifyFn` receives neither `intent_id` nor `proof_type`, so a
  registered verifier cannot bind the proof to the intent either.
- `IntentProofAttachment::verify(expected_intent_id, intent_type, registry)`
  runs `validate_for_intent` with the caller's expected intent id and intent
  type, then calls the registered `VerifyFn`; the registered function decides
  the outcome. There is no verification path that skips these checks.
- `ProofTypeRegistry::default()` registers nothing and fails closed.
- Shipped intent-type → proof-type mapping (`expected_proof_type`):

| Intent type        | Value  | Expected `ProofType`                                                                   |
| ------------------ | ------ | -------------------------------------------------------------------------------------- |
| Transaction        | 0x0001 | InferenceProof (0x0001)                                                                |
| MissionCommand     | 0x0002 | MissionExecutionProof (0x0003)                                                         |
| AIExecution        | 0x0003 | InferenceProof (0x0001)                                                                |
| ConsensusVote      | 0x0004 | ValidatorAttestation (0x0005)                                                          |
| ProofSubmission    | 0x0005 | AggregatedProof (0x0006) (shipped); any allocated `ProofType` (0x0001–0x0008) (v2.1.0) |
| ResourceLease      | 0x0006 | StateTransitionProof (0x0008)                                                          |
| GovernanceProposal | 0x0007 | MembershipProof (0x0007)                                                               |
| RelayCommitment    | 0x0008 | RelayProof (0x0004)                                                                    |
| Any other value    | other  | refused: `MalformedProof`                                                              |

Intent binding therefore requires an authenticated carrier and/or a proof system
whose public inputs commit `intent_id`; neither is shipped (§9). The unkeyed
commitment alone cannot stop a recomputed transplant, and the
`validate_for_intent` comparison only rejects an attachment whose claimed
`intent_id` or `proof_type` is not the target intent's; a rebuilt attachment
claiming the target id passes.

**v2.1.0 change — `ProofSubmission` accepts any allocated proof type.** The
shipped mapping row for `ProofSubmission` (0x0005) is `AggregatedProof`
(0x0006) and `attachment.rs::expected_proof_type(0x0005)` returns
`AggregatedProof`. v2.1.0 replaces that row: for intent type 0x0005,
`validate_proof_type_for_intent` MUST accept any allocated standard `ProofType`
value in `0x0001..=0x0008` and MUST refuse every other value with
`PceError::MalformedProof`; every other intent type keeps the single expected
proof type in the table above. The shipped function has not been changed yet;
the implementation mission updates it and its tests. `ProofTypeValue::Custom`
is not accepted for any intent type because it has no allocated semantics or
capability row (§3.3).

**v2.1.0 structural check — `validate_structure()` (not shipped).** The
admission hook (§9.1 step 7) needs the attachment's structural checks without a
`ProofTypeRegistry`. `IntentProofAttachment::validate_structure(&self) ->
Result<(), PceError>` is the registry-free subset of `validate` and runs, in
order: `proof_blob.len() > MAX_PROOF_BLOB_SIZE` -> `ProofBlobTooLarge { actual,
limit }`; commitment mismatch -> `CommitmentMismatch`; empty `proof_blob` ->
`MalformedProof("empty proof_blob")`; empty `public_inputs` ->
`MalformedProof("empty public_inputs")`; `public_inputs.len() >
MAX_PUBLIC_INPUTS` -> `MalformedProof("public_inputs exceed
MAX_PUBLIC_INPUTS")`. On acceptance `validate(registry)` is
`validate_structure()` preceded by the unregistered-`proof_type` check
(`UnsupportedProofType`), so the shipped registry path keeps its refusal order.
`validate_structure()` does not check `proof_type` registration or the
intent-type mapping. The hook checks the intent-type mapping in step 6; step 8
(`policy.check_proof_type`) compares `proof_type` against
`required_proof_types` and does not consult a `ProofTypeRegistry`. No step of
§9.1 requires a `ProofTypeRegistry` entry.

**Authentication in DOM admission.** The attachment's unkeyed commitment is
still not authentication on its own, but in the DOM admission path (§9.1) the
attachment is the DGP payload and `intent.payload_root = BLAKE3-256(payload)`
is covered by the intent signature (`OverlayIntent::to_signing_bytes`), so the
signed intent authenticates `intent_id`, `proof_type` and the embedded PCE.
The unkeyed commitment remains a structural integrity checksum.

#### 6.3 Intent Attachment Canonical Encoding (Specified in v2.1.0; not shipped)

The DOM admission carrier (§9.1) needs a byte-exact encoding of
`IntentProofAttachment`. It is a DCS struct with field ids 1–5 in declared
order:

| Field ID | Field              | Encoding                                                                                       |
| -------- | ------------------ | ---------------------------------------------------------------------------------------------- |
| 1        | `intent_id`        | 32 raw bytes                                                                                   |
| 2        | `proof_type`       | `u16` big-endian                                                                               |
| 3        | `proof_commitment` | 32 raw bytes                                                                                   |
| 4        | `proof_blob`       | RFC-0127 DCS `Blob`: `[u32_be length][bytes]`                                                  |
| 5        | `public_inputs`    | `DVEC<32-byte>`: `u32_be(count)` then each 32-byte leaf in order, `count <= MAX_PUBLIC_INPUTS` |

- `IntentProofAttachment::to_canonical_dcs_bytes()` rejects an oversized
  `proof_blob` (`ProofBlobTooLarge`) or more than `MAX_PUBLIC_INPUTS` public
  inputs (`MalformedProof`), then emits fields 1–5 in order. It does not
  require the unkeyed commitment to match; `validate` checks it.
- `IntentProofAttachment::from_canonical_dcs_bytes(bytes)` expects field ids
  1–5 in order and rejects an unknown or out-of-order field id, trailing
  bytes, a truncated or over-long fixed field (fields 1 and 3 are 32 raw bytes
  with no length prefix, so the encoded length must leave room for `4 + 32`
  bytes for each), a `proof_blob` length above `MAX_PROOF_BLOB_SIZE`, and a
  `public_inputs` count above `MAX_PUBLIC_INPUTS`. Decoding does not run
  `validate`; callers MUST call it (or `validate_structure`, §6.2).
- When the attachment transports a PCE (§9.1), `proof_blob` is the canonical
  PCE encoding of §2.2 and `public_inputs` is the `public_inputs` list passed
  to `verify_pce`; `proof_type` is the routing label of §4.2. Because
  `attachment.proof_blob` is itself bounded by `MAX_PROOF_BLOB_SIZE`, the
  enclosed PCE encoding MUST satisfy `len <= MAX_PROOF_BLOB_SIZE`. Since the
  PCE encoding is `framing + inner proof_blob.len()`, its own `proof_blob`
  MUST satisfy `len <= MAX_PROOF_BLOB_SIZE - framing`, i.e. `16_776_761`
  bytes for a parentless PCE (455-byte framing) or `16_776_729` bytes for a
  `Recursive` PCE carrying a parent (487-byte framing, §2.2). A PCE with a
  larger inner blob cannot be carried by an attachment; it can still travel as
  a PCE message. The §9.1 hook enforces this automatically: step 7 bounds the
  outer `attachment.proof_blob` and step 9 decodes a PCE whose `validate()`
  bounds the inner blob, so a PCE whose framing plus inner blob exceeds
  `MAX_PROOF_BLOB_SIZE` fails one of the two.
- The shipped `IntentProofAttachment` has no `to_canonical_dcs_bytes` or
  `from_canonical_dcs_bytes`; the implementation mission adds them and a
  concrete round-trip vector.

#### 6.4 Detachment, Replacement and Downgrade

- **Detachment is not permitted.** `proof_signature` covers the proof fields
  (§2.3), so removing or changing any proof field invalidates it. A bare DOT
  envelope without proof fields is a distinct DOT message, not a detached PCE;
  there is no detached-proof representation.
- **Replacement** changes at least `proof_commitment`, `proof_system_id`,
  `execution_model`, `public_input_root`, `parent_proof_commitment` or
  `proof_blob`, which changes the §2.3 preimage. Any replacement MUST be
  re-signed by `envelope.source_peer` and re-verified through `verify_pce`.
  Replacing `proof_blob` without updating `proof_commitment` fails the
  commitment check.
- **Downgrade.** A replacement that lowers security assumptions (for example a
  STARK replaced by a SNARK, losing quantum resistance or adding a trusted
  setup per the §3.3 table) is allowed only if the mission's
  `allowed_proof_systems` policy admits the replacement system (§8.1). No
  replacement may silently downgrade a system the policy does not allow.

### 7. Recursive Proof Aggregation

#### 7.1 Aggregation Model

Multiple proofs across multiple envelopes MAY be aggregated into a single
recursive proof.

```rust
/// An aggregated proof combining multiple envelope proofs (RFC-0859 §7.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregatedProof {
    /// Commitments to the inner proofs being aggregated
    pub inner_proof_commitments: Vec<[u8; 32]>,
    /// The aggregated proof blob (at most MAX_PROOF_BLOB_SIZE)
    pub aggregated_blob: Vec<u8>,
    /// The aggregation proof system (ProofSystemId identifier)
    pub aggregation_system: u16,
    /// Merkle root of inner_proof_commitments under the aggregation domain
    pub aggregated_public_input_root: [u8; 32],
    /// Number of proofs aggregated (1..=MAX_AGGREGATION_PROOFS)
    pub proof_count: u32,
}
```

`AggregatedProof` carries no signature, no mission id and no network id, so it
is NOT independently authenticated. v2.1.0 defines its canonical DCS encoding
(§7.1.1) and the aggregate admission path (§7.4); neither is shipped. Until an
implementation lands them, no consensus caller may admit an `AggregatedProof`.
An admitted aggregate MUST be carried inside a signed `ProofCarryingEnvelope`
(`execution_model = Recursive`, whose `proof_blob` is the aggregate's canonical
encoding and whose `proof_system_id` equals `aggregation_system`). For a
`Recursive` PCE, `verify_pce` step 5 decodes `proof_blob` as an
`AggregatedProof` and calls the backend's `verify_aggregate` (§5.2 step 5,
§5.6); for any other execution model it never parses `proof_blob`. The
admitting caller MUST ALSO decode the aggregate and check the aggregate-specific
rules of §7.4. The enclosing `Recursive` PCE requires a non-zero
`parent_proof_commitment` (§2.4 step 6); for a top-level aggregate that parent
is the fixed domain-separated sentinel
`PCE_TOP_LEVEL_AGGREGATE_PARENT = BLAKE3-256("cipherocto/pce/aggregate/parent/v1")`
= `c6ca4a2ec59aca37b71b5a11180b97a8aa157689c68ab2004454bf85508c24c6`.
The requirement is part of the admission path (§7.4), not of `validate()`,
which only requires a non-zero parent for `Recursive`.

##### 7.1.1 Canonical `AggregatedProof` Encoding

`AggregatedProof` is a DCS struct with field ids 1–5 in declared order:

| Field ID | Field                          | Encoding                                                                                                  |
| -------- | ------------------------------ | --------------------------------------------------------------------------------------------------------- |
| 1        | `inner_proof_commitments`      | `DVEC<32-byte>`: `u32_be(count)` then each 32-byte commitment in order, `count <= MAX_AGGREGATION_PROOFS` |
| 2        | `aggregated_blob`              | RFC-0127 DCS `Blob`: `[u32_be length][bytes]`, non-empty; encoded total bounded by `MAX_PROOF_BLOB_SIZE`  |
| 3        | `aggregation_system`           | `u16` big-endian                                                                                          |
| 4        | `aggregated_public_input_root` | 32 raw bytes                                                                                              |
| 5        | `proof_count`                  | `u32` big-endian                                                                                          |

- `AggregatedProof::to_canonical_dcs_bytes()` calls `verify_structure()` first
  and then emits fields 1–5 in order; an invalid aggregate is refused rather
  than encoded.
- `AggregatedProof::from_canonical_dcs_bytes(bytes)` expects field ids 1–5 in
  order, rejects an unknown or out-of-order field id, trailing bytes, a
  commitment count or blob length over its bound, and a blob length of zero,
  then calls `verify_structure()`; any `verify_structure()` failure is wrapped
  and returned as `Err(PceError::MalformedProof(...))` carrying the underlying
  structural reason, so a caller of the codec observes one error variant for
  every malformed aggregate. The decoded value is structurally valid or the
  call fails. It does not check a signature or mission because the aggregate
  carries neither (§7.1).
- The canonical encoding length is `66 + 32*proof_count +
aggregated_blob.len()` bytes. Because the encoding is carried as a `Recursive`
  PCE's `proof_blob` (§7.4), which §2.2 bounds by `MAX_PROOF_BLOB_SIZE =
16_777_216`, an `AggregatedProof` is structurally valid only when its whole
  encoding is at most `MAX_PROOF_BLOB_SIZE`; the effective limit on
  `aggregated_blob.len()` is `16_777_150 - 32*proof_count` bytes (`16_744_382`
  at `proof_count = 1024`, the largest allowed). Both encoder and decoder MUST
  refuse a total encoding above `MAX_PROOF_BLOB_SIZE` before allocating.
- **Test vector.** `inner_proof_commitments = [[0x11;32], [0x22;32]]`,
  `aggregated_blob = [0xAA,0xBB,0xCC]`, `aggregation_system = 0x0001`,
  `proof_count = 2`, and `aggregated_public_input_root =
98bedc1bdcdee615ef55abb2de0f115872d60ed9322d4a32a1c18782c7c018bf`
  (the §2.1 RFC 6962 root under `"cipherocto/pce/aggregation/v1"` over the two
  commitments; the leaf hashes are
  `d378e03a702e023bc6a4fb93aca74440a3793b29a80c94cf4e449b5b50861902` and
  `4152ea557240604d6b683032c5181c4acc4e4a37232383996e8eaf6a1c2668cb`).
  The canonical encoding is 133 bytes, hex:
  `0000000100000002111111111111111111111111111111111111111111111111111111111111111122222222222222222222222222222222222222222222222222222222222222220000000200000003aabbcc0000000300010000000498bedc1bdcdee615ef55abb2de0f115872d60ed9322d4a32a1c18782c7c018bf0000000500000002`.
  The shipped tree has no encoder/decoder or this vector; the implementation
  mission adds them.

#### 7.2 Aggregation Algorithm

- A batch MUST contain `1..=MAX_AGGREGATION_PROOFS` (1024) envelopes.
- Every inner PCE is validated structurally and its commitment verified
  (`ProofCarryingEnvelope::validate`). An admitted aggregate MUST additionally
  have verified every inner PCE through `verify_pce` with its mission policy;
  `aggregate_proofs` itself performs only structural validation and does not
  verify inner proof validity.
- `aggregated_public_input_root = Merkle_agg(inner_proof_commitments)`: the
  §2.1 RFC 6962 construction under the domain tag
  `"cipherocto/pce/aggregation/v1"`, so the verifier can recompute the root from
  the leaves the `AggregatedProof` carries and a public-inputs-domain root over
  the same values does not match.
- Inner proof verification requires a wired verifier per inner envelope;
  recursive proving requires a recursive prover backend. Neither backend is
  wired in this crate.
- `aggregation_system` is supplied by the caller and MUST be a valid
  `ProofSystemId`; the function does not hardcode a system.

**Shipped status.** `aggregate_proofs` in
`crates/octo-network/src/dot/pce/aggregate.rs` bounds the batch, validates every
inner PCE, and then returns `Err(PceError::NoVerifierWired(aggregation_system))`
at the unwired recursive-proving step. It does not concatenate proof blobs and
never returns a fabricated `AggregatedProof`.

#### 7.3 Aggregated Verification

`AggregatedProof::verify_structure` checks, in order: non-zero `proof_count`,
`proof_count <= MAX_AGGREGATION_PROOFS`, `inner_proof_commitments.len() ==
proof_count`, non-empty `aggregated_blob` whose whole canonical encoding
satisfies `66 + 32*proof_count + aggregated_blob.len() <= MAX_PROOF_BLOB_SIZE`
(effective blob bound `16_777_150 - 32*proof_count`, §7.1.1), known
`aggregation_system`, and `aggregated_public_input_root ==
Merkle_agg(inner_proof_commitments)` under the
`"cipherocto/pce/aggregation/v1"` domain. An `aggregated_blob` above the
effective limit returns `PceError::ProofBlobTooLarge { actual:
aggregated_blob.len(), limit: 16_777_150 - 32*proof_count }`; the decoder path
of §7.1.1 wraps it as `MalformedProof`. The shipped `verify_structure` only
checks `aggregated_blob.len() <= MAX_PROOF_BLOB_SIZE`; the implementation
mission narrows it to the total-encoding bound. `verify_aggregated(agg, registry)`
then looks up `verification_key` and `backend` by `aggregation_system` and
refuses with `NoVerifierWired` when the entry or its backend is absent. Once a
backend exists it calls `entry.backend.verify_aggregate(entry.verification_key,
agg)` and returns that verdict (`Valid`/`Invalid`); the default trait method
returns `NoVerifierWired`. Structural verification is O(`proof_count`) because
it recomputes the Merkle root over the carried commitments; only the backend
cryptographic check of `aggregated_blob` is O(1) in the number of inner proofs
once a backend exists. `verify_aggregated` proves only structural consistency
and the backend verdict; it does not authenticate a sender, bind a mission or
require the enclosing signed PCE. For a `Recursive` PCE, `verify_pce` step 5
already decodes the aggregate and calls `verify_aggregate` (§5.2 step 5);
`verify_aggregated` is the standalone path over a decoded `AggregatedProof` and
returns the same verdict for the same inputs because the backend is
deterministic (§5.6). A consensus caller MUST admit an aggregate only through
the enclosing signed `ProofCarryingEnvelope` verified by `verify_pce` under
§7.4; a bare aggregate has no sender, mission or network binding. The canonical
encoding is §7.1.1 and the admission path is §7.4; neither is shipped.

#### 7.4 Aggregate Admission Path (Specified in v2.1.0; not shipped)

An aggregate is admitted only as the `proof_blob` of an enclosing signed
`ProofCarryingEnvelope` carried by a DOM `ProofSubmission` intent attachment
(§9.1). The admitting caller MUST enforce all of the following, in order after
`verify_pce` returns `Ok(Valid)`:

1. `attachment.proof_type == ProofType::AggregatedProof (0x0006)` and
   `pce.execution_model == Recursive`. `AggregatedProof` requires `Recursive`;
   a `Recursive` PCE MUST carry `proof_type == AggregatedProof`.
2. `verify_pce` returns `Ok(VerificationResult::Valid)`. For
   `execution_model == Recursive`, `verify_pce` step 5 decoded
   `pce.proof_blob` as an `AggregatedProof`, required
   `agg.aggregation_system == pce.proof_system_id`, and called
   `entry.backend.verify_aggregate` (§5.2 step 5, §5.6). A decode failure there
   is `Err(PceError::MalformedProof)`, an aggregation-system mismatch is
   `Err(PceError::StatementMismatch)`, and a backend rejection is
   `Ok(VerificationResult::Invalid)`. Only `Ok(Valid)` continues.
3. `pce.parent_proof_commitment == Some(PCE_TOP_LEVEL_AGGREGATE_PARENT)`
   (§7.1); otherwise refuse.
4. Decode `agg = AggregatedProof::from_canonical_dcs_bytes(pce.proof_blob)` for
   the caller's own use; a decode failure (including `verify_structure`
   failure) is a refusal, never `Invalid`. `agg.aggregation_system ==
pce.proof_system_id` holds because step 2 enforced it.
5. A caller holding the decoded aggregate MAY call `verify_aggregated(&agg,
registry)`; because the backend is deterministic it MUST return the same
   verdict as step 2, and any `Err` or `Ok(Invalid)` refuses admission. A
   consensus caller MUST NOT admit on `verify_aggregated` alone: it requires
   the enclosing signed PCE (steps 1–4).
6. Inner proof verification is not re-run by the admitting caller: the inner
   proofs are not carried by the enclosing PCE, and
   `agg.inner_proof_commitments` are commitments only. The recursive backend
   owns the aggregate's cryptographic validity; membership of each inner
   commitment in `aggregated_public_input_root` is checked by
   `verify_structure`. An implementation that produces an aggregate MUST have
   obtained the inner PCEs and verified every one with `verify_pce` before
   calling `aggregate_proofs`, and the root commits exactly those commitments
   (§7.2).

The PCE's `proof_commitment = BLAKE3-256(proof_blob)` is covered by the PCE
signature, so the aggregate encoding is signed by `envelope.source_peer`. For a
`Recursive` PCE, `verify_pce` step 5 parses `proof_blob` as an `AggregatedProof`
(§5.2); for every other execution model it treats `proof_blob` as opaque.
`verify_aggregated` alone does not authenticate the enclosing PCE, and
`verify_pce` alone does not check the attachment's `proof_type` or the top-level
parent sentinel: steps 1 and 3 are mandatory alongside it.

### 8. Mission-Scoped Proofs

#### 8.1 Mission Proof Domains

Each Mission Overlay Network (RFC-0855) MAY define its own proof requirements.
Every field of the shipped policy is evaluated by `MissionProofPolicy::check`,
which `verify_pce` calls; no shipped field is inert. The v2.1.0
`required_proof_types` field is not shipped yet and is evaluated by
`check_proof_type`, called by the admission hook (§9.1), not by `verify_pce`.

```rust
/// Mission-scoped proof requirements (RFC-0859 §8.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionProofPolicy {
    /// Network identifier this policy applies to
    pub network_id: u32,
    /// Mission identifier this policy applies to
    pub mission_id: [u8; 32],
    /// Allowed proof systems (ProofSystemId identifiers)
    pub allowed_proof_systems: Vec<u16>,
    /// Required proof types (ProofType identifiers); empty means any
    /// allocated proof type. Evaluated by `check_proof_type` (§8.1).
    pub required_proof_types: Vec<u16>,
    /// Whether the envelope must carry a Recursive aggregated proof
    pub require_aggregation: bool,
    /// Maximum proof age in logical timestamps
    pub max_proof_age: u64,
}
```

- `mission_id` MUST equal `pce.envelope.mission_id` or the refusal is
  `PceError::MissionMismatch { expected, actual }`. `mission_id` is checked
  first: a PCE that mismatches both `mission_id` and `network_id` returns
  `MissionMismatch`, following the §5.2 step 3 order.
- `network_id` MUST equal `pce.envelope.network_id` or the refusal is
  `PceError::PolicyRejected`; this is the cross-network replay check (a sender
  can recompute a root and signature for another network, so the policy is the
  enforcement point, §5.2 step 3).
- `proof_system_id` MUST be in `allowed_proof_systems` or the refusal is
  `PceError::PolicyRejected`.
- `require_aggregation` requires `execution_model == Recursive` (whose
  non-zero parent is enforced by validation); otherwise `PolicyRejected`.
- `max_proof_age` is evaluated with a caller-supplied logical timestamp:
  `current_timestamp < pce.envelope.logical_timestamp` is refused, and
  `current_timestamp - pce.envelope.logical_timestamp > max_proof_age` is
  refused. Wall-clock time is never used.
- `required_proof_types` is evaluated by
  `MissionProofPolicy::check_proof_type(proof_type: u16) -> Result<(), PceError>`,
  not by `verify_pce`: the PCE wire record carries no proof type and
  `verify_pce` receives none. `check_proof_type` returns `Ok(())` when the list
  is empty or contains `proof_type`, and `Err(PceError::PolicyRejected(...))`
  otherwise. The DOM admission hook (§9.1) calls it with
  `attachment.proof_type`. The shipped `MissionProofPolicy` has no
  `required_proof_types` field and no `check_proof_type` method; the v2.1.0
  amendment adds both (Phase 3 task 3.6). The field's absence in v2.0.4 meant
  "no restriction", which the empty list now expresses.
- `min_security_level` remains removed: no shipped capability or security-level
  registry defines a numeric security level; the §3.3 capability table carries
  boolean properties only, not a security-level scalar.
- `verify_pce` additionally refuses a capability mismatch at step 3: a
  non-`Recursive` PCE's `execution_model` MUST equal
  `capabilities(pce.proof_system_id).execution_model`, and a `Recursive` PCE
  MUST use a system whose `supports_recursion` is true (`PolicyRejected`
  otherwise; §3.3, §5.2 step 3).

#### 8.2 Mission Proof Examples

The illustrative proof type names the type an intent-attachment producer would
register for the mission (§6.2). It is NOT carried in the PCE wire record, so
`verify_pce` does not evaluate it; in v2.1.0
`MissionProofPolicy::check_proof_type` enforces `required_proof_types` at the
DOM admission hook (§8.1, §9.1 step 8), while the shipped policy has neither
the field nor the method. `verify_pce` evaluates `allowed_proof_systems` and
the other shipped policy fields.

| Mission Type         | Illustrative Proof Type | Allowed ProofSystemId                                           | Rationale               |
| -------------------- | ----------------------- | --------------------------------------------------------------- | ----------------------- |
| AI Inference         | InferenceProof          | STWO (0x0001), Cairo (0x0008)                                   | Verifiable AI execution |
| Financial Settlement | StateTransitionProof    | Groth16 (0x0006), PLONK (0x0007)                                | Minimal proof size      |
| Data Integrity       | DatasetIntegrityProof   | STWO (0x0001), Winterfell (0x0004)                              | No trusted setup        |
| Relay Audit          | RelayProof              | STWO (0x0001)                                                   | Efficient aggregation   |
| Governance           | ValidatorAttestation    | Any allocated `ProofSystemId` listed in `allowed_proof_systems` | Mission-configured      |

### 9. DOM Integration (Specified in v2.1.0; not shipped)

RFC-0857 §1 states that `OverlayIntent` carries only `payload_root`; the payload
itself travels in the DGP wrapper. The shipped `GossipObject` (RFC-0852 §3) has
no payload field: the payload bytes are carried by `GossipFragment`s and
reassembled by `FragmentAssembler`, which checks
`BLAKE3-256(reassembled_bytes) == object.payload_root` (`dgp/fragment.rs`). The
DGP "wrapper payload" of this section is therefore the **reassembled fragment
payload bytes**; the DGP object's `payload_root` equals `intent.payload_root`
for the payload of a mempool intent. There is no `ProofSubmissionIntent` struct
in the tree, and `check_admission` does not call `verify_pce`.

#### 9.1 Proof-Submission Admission Hook

**Payload.** For a `ProofSubmission` intent (`intent_type = 0x0005`), the
reassembled DGP payload is the canonical encoding of `IntentProofAttachment`
(§6.3):

- `attachment.proof_blob` is the canonical PCE encoding (§2.2).
- `attachment.public_inputs` is the ordered `public_inputs` list passed to
  `verify_pce`.
- `attachment.proof_type` is the routing label checked against the intent type
  and the mission policy.
- `intent.payload_root = BLAKE3-256(payload_bytes)` and
  `attachment.intent_id = intent.intent_id`.

**Entry point.** A new function in `crates/octo-network/src/dom/admission.rs`:

```rust
pub fn check_proof_admission(
    intent: &OverlayIntent,
    payload: &[u8],
    current_timestamp: u64,
    replay_cache: &ReplayCache,
    sequence_tracker: &SequenceTracker,
    pending_count: u32,
    config: &AdmissionConfig,
    sender_algorithm: &octo_ident::AlgorithmId,
    policy: &MissionProofPolicy,
    registry: &VerifierRegistry,
    envelope_replay_cache: &ReplayCache,
) -> Result<(), DomError>
```

`registry` is the post-`evict_expired(current_epoch)` registry with the shared
admission epoch (§5.2, §10); `envelope_replay_cache` is the RFC-0850 §11.2
cache keyed by `pce.envelope.envelope_id`. The function MUST evaluate checks in
this order and return the first failure:

1. `intent.intent_type == 0x0005`; otherwise `DomError::InvalidIntentType`.
2. `check_admission(intent, current_timestamp, replay_cache,
sequence_tracker, pending_count, config, sender_algorithm)`. This checks
   expiry, intent-id replay, execution-class and intent-type ranges, global
   capacity, sequence monotonicity and the intent signature over
   `intent.payload_root`.
3. `BLAKE3-256(payload) == intent.payload_root`; otherwise `ProofRejected`
   reason `0x0001`.
4. Decode `payload` with `IntentProofAttachment::from_canonical_dcs_bytes`
   (§6.3); a decode failure is `ProofRejected` reason `0x0002`.
5. `attachment.intent_id == intent.intent_id`; otherwise reason `0x0003`.
6. `validate_proof_type_for_intent(intent.intent_type, attachment.proof_type)`
   with the v2.1.0 ProofSubmission rule (§6.2); otherwise reason `0x0004`.
7. `attachment.validate_structure()` (§6.2: blob bound, commitment,
   non-empty blob, non-empty public inputs, `MAX_PUBLIC_INPUTS`); otherwise
   reason `0x0005`. This does not require a `ProofTypeRegistry` entry; the
   attachment-layer `verify` registry path is not used by the hook because the
   PCE pipeline is verified by `verify_pce`.
8. `policy.check_proof_type(attachment.proof_type)` (§8.1); otherwise reason
   `0x0006`.
9. Decode `attachment.proof_blob` with
   `ProofCarryingEnvelope::from_canonical_dcs_bytes`; a decode failure is
   reason `0x0007`.
10. `ProofCarryingEnvelope::validate()` on the decoded PCE; failure is reason
    `0x0008` with the `PceError` mapped to the refusal.
11. `pce.envelope.mission_id == intent.mission_id` and
    `pce.envelope.mission_id == policy.mission_id`; otherwise reason
    `0x0009`. (Step 13's `verify_pce` also checks the policy mission, but this
    check refuses an intent carrying another mission's PCE before the
    backend is invoked.)
12. Verify the embedded DOT envelope signature under RFC-0850 for
    `pce.envelope.source_peer` with `sender_algorithm`; failure is reason
    `0x000A`. `verify_pce` does not check this signature (§2.3).
13. Call
    `verify_pce(&pce, &attachment.public_inputs, policy, current_timestamp,
sender_algorithm, registry)`: `Err(PceError)` is reason `0x000B`;
    `Ok(VerificationResult::Invalid)` is reason `0x000C`; only `Ok(Valid)`
    continues.
14. If `pce.envelope.envelope_id` is present in `envelope_replay_cache`, return
    `ProofRejected` reason `0x000D`. The caller inserts the id into the cache
    only after the whole hook returns `Ok(())`.
15. Aggregate invariant: `attachment.proof_type ==
ProofType::AggregatedProof (0x0006)` if and only if
    `pce.execution_model == Recursive`; otherwise reason `0x000E`. When both
    hold, apply the checks of §7.4 in their stated order, first
    `parent_proof_commitment == Some(PCE_TOP_LEVEL_AGGREGATE_PARENT)` (reason
    `0x0011`), then the deterministic re-derivations: decode the aggregate
    (failure reason `0x000F`), `aggregation_system == pce.proof_system_id`
    (reason `0x0010`), and `verify_aggregated` (`Err` reason `0x0012`,
    `Invalid` reason `0x0013`). Because step 13's `verify_pce` already decoded
    the aggregate, required the aggregation-system match and called
    `verify_aggregate` on the same bytes and registry for a `Recursive` PCE
    (§5.2 step 5), in a conforming implementation only reason `0x0011` can be
    the first failure here; the remaining codes are defined so the reason
    table covers §7.4 and so any disagreement defensively refuses admission.
16. **Sender authorization.** Out of band, the caller MUST check that
    `pce.envelope.source_peer` is authorized for the mission through RFC-0009
    identity and mission membership before admitting the intent; the hook
    proves possession of `source_peer` only. Refusal uses the caller's
    existing `DomError::MissionUnauthorized`.
17. Return `Ok(())`; the caller records the intent in the replay cache and
    inserts it into the mempool.

**Error variant.** `DomError` gains:

```rust
/// Proof-submission admission refused at a deterministic check (§9.1).
ProofRejected { intent_id: [u8; 32], reason: u16 },
```

The reason codes are defined by the list above: `0x0001` payload root
mismatch, `0x0002` attachment decode failure, `0x0003` attachment `intent_id`
mismatch, `0x0004` intent-type/proof-type mismatch, `0x0005` attachment
structural failure, `0x0006` mission proof-type policy rejection, `0x0007` PCE
decode failure, `0x0008` PCE `validate()` failure, `0x0009` mission mismatch,
`0x000A` embedded DOT envelope signature failure, `0x000B` `verify_pce`
refusal, `0x000C` `verify_pce` returned `Invalid`, `0x000D` `envelope_id`
replay, `0x000E` aggregate/`Recursive` invariant failure, `0x000F` aggregate
decode failure, `0x0010` aggregation system mismatch, `0x0011` top-level
parent mismatch, `0x0012` `verify_aggregated` refusal, `0x0013`
`verify_aggregated` returned `Invalid`. The existing reason `0x0001` in
`DomError::AdmissionRejected` is in a **different** namespace (expiry); the
two enum variants keep the namespaces apart.

**Shipped status.** Neither `check_proof_admission`, `ProofRejected`, the
attachment codec (§6.3), nor `IntentProofAttachment::validate_structure` exists
in the tree, and `check_admission` does not call `verify_pce`. No non-test mempool admission
caller calls `check_admission` today. Until the implementation mission adds the
hook and a non-test caller, PCE proof verification is not part of DOM
admission, and no shipped code claims it is.

### Lifecycle Requirements

**No stateful actors in this RFC.** PCE defines values and stateless
verification/attachment functions. The only lifecycle-bearing element is a
`VerifierRegistry` entry, which is registered with `registered_at`, may carry
`expires_at: Option<u64>`, and is deterministically evicted by
`evict_expired(current_epoch)` (`current_epoch < expiry` retained). It has no
signing requirement and no consensus-critical transition beyond that eviction:
verification does not inspect `expires_at`, so the caller MUST call
`evict_expired(current_epoch)` with the admission epoch shared by all
verifying nodes before `verify_pce` and use the post-eviction registry as the
consensus input (§5.2, §5.4, §10).

### Determinism Requirements

- Every consensus-relevant value is derived from bytes and 32-byte values with
  BLAKE3 and Ed25519; no floating point, no wall-clock, no hardware measurement.
- The Merkle construction is the RFC 6962 Merkle Tree Hash split rule with
  domain-tagged leaves of §2.1 (no odd-leaf duplication).
- The DCS wire layout is §2.2; two encoders produce identical bytes for the
  same struct fields.
- `verify_pce` evaluates its refusals in the §5.2 order and returns the same
  error for the same input on every node.
- Local latency, hardware speed and resource load MUST NOT enter any
  verification result or consensus input (§5.4).

### Error Handling

`PceError` in `crates/octo-network/src/dot/pce/error.rs` has these variants:

```rust
pub enum PceError {
    /// Proof signature verification failed
    InvalidSignature(String),
    /// proof_commitment does not match proof_blob
    CommitmentMismatch,
    /// attachment intent id differs from the expected intent id
    IntentMismatch { expected: [u8; 32], actual: [u8; 32] },
    /// Unsupported proof_system_id
    UnsupportedSystem(u16),
    /// Unsupported proof type
    UnsupportedProofType(u16),
    /// Proof blob failed parsing or structure validation
    MalformedProof(String),
    /// public_inputs do not match commitment
    InputMismatch,
    /// envelope.mission_id differs from the policy mission_id
    MissionMismatch { expected: [u8; 32], actual: [u8; 32] },
    /// Mission policy rejected the proof
    PolicyRejected(String),
    /// Aggregation failure
    AggregationError { reason: String },
    /// Proof blob exceeds maximum size
    ProofBlobTooLarge { actual: usize, limit: usize },
    /// The proof system is known but no verifier is wired for it
    NoVerifierWired(u16),
    /// The proof is well-formed but its committed statement does not match
    /// the expected statement or the registered circuit (§5.6)
    StatementMismatch(String),
}
```

`StatementMismatch` is specified in v2.1.0 and not shipped; the shipped enum
has the first twelve variants. A statement mismatch is a refusal, not
`Ok(Invalid)`: a proof valid for a different circuit or different public inputs
is not an invalid proof of the target statement, and returning `Invalid` would
conflate the two.

Error handling rules:

- An `Err(PceError)` is never a verdict about proof validity; only a wired
  verifier returns `Ok(Valid)` or `Ok(Invalid)` (§5.1).
- `NoVerifierWired` is distinct from an invalid proof: a caller MUST NOT treat
  a refusal as valid.
- All checks are fail-closed; the first failing step in the §5.2 order determines
  the error code.
- Recovery is caller-defined: a protocol error rejects the envelope; no partial
  state is written by verification.

### 10. Proof System Registry and Verification Keys

`VerifierRegistry` (in `crates/octo-network/src/dot/pce/registry.rs`) is a
`BTreeMap<u16, VerifierEntry>` keyed by `proof_system_id` for deterministic
iteration. `VerifierEntry` carries `proof_system: ProofSystemId`,
`verification_key: Vec<u8>`, `registered_at: u64` and
`expires_at: Option<u64>` in the shipped code; v2.1.0 adds
`backend: Option<Arc<dyn PceBackend>>` (§5.6) which is not shipped.
`VerifierRegistry::register` takes a `VerifierEntry` and keys it by
`entry.proof_system`, so the map key and the entry's `proof_system` field cannot
disagree. It is the source of the `verification_key` used by the verifier
backend and, once wired, of the backend implementation. A system with an entry
whose `backend` is `None` is `NoVerifierWired` (§5.2 step 5). The registry has
one entry per `proof_system_id`, so one registered circuit (verification key)
per system; `proof_type` does not select a circuit in this revision (§4.2).
`verify_pce` and `verify_aggregated` read the
registry as passed and do not consult `expires_at`; the caller MUST call
`evict_expired(current_epoch)` first, where `current_epoch` is the admission
epoch shared by every verifying node for that admission decision, and the
post-eviction registry state is a consensus input (§5.2, §5.4). `dps::verifier::VerifierRegistry` (RFC-0854 §7) is the
separate suite-keyed registry for DPS suite metadata and is not the verifier
lookup used by `verify_pce`.

### 11. Token Economics

PCE integrates with CipherOcto's multi-token economy:

| Activity           | Token  | Rationale                              |
| ------------------ | ------ | -------------------------------------- |
| Proof generation   | OCTO-A | GPU compute for proving                |
| Proof verification | OCTO-N | Node operation for verification        |
| Proof relay        | OCTO-B | Bandwidth for proof transport          |
| Proof aggregation  | OCTO-O | Orchestration of recursive composition |
| Proof archival     | OCTO-S | Long-term proof storage                |

**Proof Market Dynamics:**

- **Supply:** Provers with GPU/FPGA hardware generating proofs
- **Demand:** Missions requiring verifiable computation
- **Price:** Per-proof fee based on circuit complexity and proof system

### Token Economics Reference

> Participants MUST satisfy dual-stake requirements: 1,000 OCTO global stake + role-specific stake per `docs/04-tokenomics/token-design.md`.

## Performance Targets

| Metric                           | Target          | Measurement                                                        |
| -------------------------------- | --------------- | ------------------------------------------------------------------ |
| Proof attachment overhead        | <1ms            | Time to wrap envelope with proof                                   |
| Proof verification (STARK)       | <50ms           | Single proof on commodity hardware                                 |
| Proof verification (SNARK)       | <10ms           | Single proof on commodity hardware                                 |
| Recursive aggregation            | <500ms          | Aggregate 100 proofs                                               |
| Aggregated verification          | <50ms           | Backend check O(1); structural root check is O(proof_count)        |
| Proof size (STARK)               | 16 MiB ceiling  | `MAX_PROOF_BLOB_SIZE`; reference STWO proof is 6,289,495 bytes     |
| Proof size (SNARK)               | <1KB            | Groth16 proof                                                      |
| Parallel verification throughput | >1000 proofs/s  | 8-core commodity machine                                           |
| PCE framing overhead             | 455 / 487 bytes | Excluding `proof_blob`; 455 without parent, 487 with parent (§2.2) |

**Verification latency targets (informational, non-consensus):**

| Proof System                  | Max Verification Latency | Rationale                                           |
| ----------------------------- | ------------------------ | --------------------------------------------------- |
| STARK (STWO/Winterfell/Cairo) | <100ms                   | Must not block block production                     |
| PLONK                         | <50ms                    | Succinct verification                               |
| Halo2                         | <80ms                    | PLONKish verification                               |
| Groth16                       | <20ms                    | Smallest proofs, fastest verify                     |
| RISC Zero / SP1 (zkVM)        | <200ms                   | Larger verification circuits                        |
| Aggregated (RFC-0650)         | <50ms                    | Backend check O(1); structural check O(proof_count) |

No latency measurement or warning is shipped in this crate. A deployment that
instruments verification MAY emit a local performance-degradation warning when
a target is exceeded; that signal is local only. Latency MUST NOT be a consensus
rejection rule: nodes on different hardware MUST reach the same verification
result (§5.4). Verification work is bounded deterministically by
`MAX_PROOF_BLOB_SIZE`, `MAX_AGGREGATION_PROOFS`, `MAX_PUBLIC_INPUTS` and the
fixed-field parsing of §2.2, not by a wall-clock threshold.

## Implicit Assumptions Audit

| Assumption                                                                                                        | Where Relied Upon  | Blast Radius if False                                                                                | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                       |
| ----------------------------------------------------------------------------------------------------------------- | ------------------ | ---------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| No proof-system backend is wired in shipped code; `verify_pce` refuses at step 5                                  | §5.2, §5.6, §7.2   | High: no proof is ever accepted until a backend ships                                                | Documented refusal; v2.1.0 specifies the backend trait, statement binding and STWO VK format (§5.6), not shipped; backend integration is Future Work F11                                                                                                                                                                                                                                                  |
| `envelope.source_peer` is the correct Ed25519 public key of the signer                                            | §2.3               | High: wrong key accepts/rejects PCE signatures                                                       | Verifier resolves the algorithm from its own registry; key resolution/rotation follows RFC-0009                                                                                                                                                                                                                                                                                                           |
| `envelope.source_peer` is authorized for the mission                                                              | §2.3, §5.2         | High: any key can sign a PCE for any mission id                                                      | `verify_pce` proves possession of the named key only; the admission layer MUST check authorization through RFC-0009 identity and mission membership before admitting (§5.2)                                                                                                                                                                                                                               |
| Verifying nodes share one eviction epoch and evict `VerifierRegistry` entries                                     | §5.2, §5.4, §10    | High: an expired verification key stays usable or nodes diverge on registry state                    | `verify_pce` does not consult `expires_at`; the caller MUST call `evict_expired(current_epoch)` with the shared admission epoch and the post-eviction registry is the consensus input (§5.2, §5.4)                                                                                                                                                                                                        |
| The admission layer performs replay detection for `envelope_id`                                                   | §5.2, §9           | High: a valid PCE is replayable within `max_proof_age`                                               | `verify_pce` is stateless; replay detection is delegated to the RFC-0850 §11.2 replay cache keyed by `envelope_id`; `max_proof_age` is only a freshness bound (§5.2)                                                                                                                                                                                                                                      |
| No consensus caller admits an `AggregatedProof` until an encoding and path ship                                   | §7.1, §7.1.1, §7.4 | High: a bare unauthenticated aggregate has no sender, mission or network binding                     | `AggregatedProof` carries no signature; v2.1.0 defines the canonical DCS encoding (§7.1.1) and admission path (§7.4), not shipped; admitting requires `verify_pce` on the enclosing signed PCE (which routes a `Recursive` PCE's `proof_blob` to `verify_aggregate`, §5.2 step 5) plus the §7.4 checks                                                                                                    |
| `verify_pce` does not itself verify `envelope.signature`                                                          | §2.3, §5.2, §9     | High: a PCE could carry an envelope whose RFC-0850 signature was not checked                         | A receiver that relies on the embedded DOT envelope's own signature MUST verify it under RFC-0850 in addition to calling `verify_pce`; altering `envelope.signature` invalidates the PCE signature                                                                                                                                                                                                        |
| `VerifierRegistry` entries carry the intended `verification_key` for a system                                     | §5.2, §10          | High: a wrong key rejects valid proofs or accepts forged ones                                        | Key provisioning is an explicit registry write with `registered_at`/`expires_at`; rotation is out of scope of this RFC                                                                                                                                                                                                                                                                                    |
| `MissionProofPolicy` is authored by the mission authority and is current                                          | §8.1               | High: too-permissive mission policy admits a disallowed system                                       | Policy is a mission-level input (RFC-0855); `check` evaluates every shipped policy field (v2.1.0 `required_proof_types` is evaluated by `check_proof_type` at the admission hook, §8.1); a policy with an empty allow-list rejects all systems                                                                                                                                                            |
| Logical timestamps are monotonic and shared across verifying nodes                                                | §8.1               | Medium: divergent age evaluation                                                                     | Uses `envelope.logical_timestamp` and a caller-supplied logical `current_timestamp`, never wall-clock                                                                                                                                                                                                                                                                                                     |
| The `proof_blob` field uses the RFC-0127 Blob encoding and the 16 MiB bound                                       | §2.2               | Medium: framed differently or an oversized record allocated                                          | `MAX_PROOF_BLOB_SIZE = 16_777_216` is one constant; field 5 is an RFC-0127 Blob (byte shape identical to a length-prefixed byte string, 4 GB ceiling); shipped code still uses 1 MiB and `dcs_serialize_bytes`                                                                                                                                                                                            |
| BLAKE3 and Ed25519 are collision-resistant and deterministic                                                      | §2.1, §2.3         | Critical: commitment/signature forgeable                                                             | Protocol-level assumption shared with RFC-0850/0853; no mitigation inside PCE                                                                                                                                                                                                                                                                                                                             |
| No consensus path calls `verify_pce` yet in shipped code                                                          | §5.4, §9.1         | High: a caller could implement a different admission rule                                            | Stated as an integrator requirement; v2.1.0 specifies the DOM admission hook `check_proof_admission` (§9.1), not shipped; this RFC claims no shipped enforcement point                                                                                                                                                                                                                                    |
| Relays forwarding opaque PCE bytes do not alter them                                                              | Compatibility      | Low: altered bytes fail commitment/signature at the receiver                                         | `proof_commitment` and `proof_signature` cover the proof fields; the receiver re-verifies                                                                                                                                                                                                                                                                                                                 |
| Merkle depth for public inputs is bounded by the number of caller-supplied leaves                                 | §2.1, §2.2, §5.2   | Medium: unbounded caller input can cost work                                                         | v2.1.0 adds `MAX_PUBLIC_INPUTS = 1024` and checks it in §5.2 step 4 and attachment structural validation; not shipped; the Merkle function is deterministic (RFC 6962 split, depth O(log n))                                                                                                                                                                                                              |
| The tree is pre-production; no stored DID, envelope or proof depends on the v1 shape                              | Compatibility      | Low: an external implementation of the old 7-field record would not interoperate                     | Clean break deletes the old shape; no compatibility window is owed or specified                                                                                                                                                                                                                                                                                                                           |
| `MissionProofPolicy::network_id` equals the receiving network                                                     | §5.2, §8.1         | High: a PCE minted for another network is accepted on this one                                       | Policy is caller-supplied and evaluated at step 3 (`PolicyRejected` on mismatch); the binding leaf commits `envelope.network_id` but does not compare it to the verifier's network (§2.1)                                                                                                                                                                                                                 |
| The attachment caller passes the target intent's `intent_id` and `intent_type`                                    | §6.2, §6.3, §9.1   | High: an attachment built for another intent is accepted                                             | Outside DOM admission, `validate_for_intent`/`verify` reject a claimed `intent_id` mismatch (`IntentMismatch`) and enforce the intent-type mapping; that is comparison, not authentication. In DOM admission the attachment is the signed DGP payload (`intent.payload_root = BLAKE3(payload)`) so the intent signature authenticates it (§6.3, §9.1); the unkeyed checksum remains a structural checksum |
| A backend compares the proof's committed statement to the expected `PceStatement`                                 | §5.6               | Critical: a valid proof of one circuit/program or of different public inputs is accepted for another | v2.1.0 requires program-identity, public-input and system/model binding before `Valid`, returning `StatementMismatch` (§5.6); not shipped; the shipped `stwo_verify` ignores its `public` argument                                                                                                                                                                                                        |
| `proof_type` is authenticated by the signed DOM intent payload and checked against intent type and mission policy | §4.2, §6.2, §9.1   | Medium: a mislabelled proof is routed to the wrong mission policy check                              | `attachment.proof_type` is covered by `intent.payload_root` and the intent signature (§9.1 step 3), matched against the intent type (§6.2) and `required_proof_types` (§8.1); it is a claimed label, not a cryptographic proof-type verdict (§4.2)                                                                                                                                                        |

## Security Considerations

### Consensus Attacks

| Attack                        | Impact   | Mitigation                                                                                                                                                                                                                                |
| ----------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Proof forgery                 | Critical | Proof system cryptographic guarantees (not wired in this crate)                                                                                                                                                                           |
| Statement substitution        | Critical | v2.1.0 backend binding compares the proof's committed program identity and public inputs to the expected `PceStatement` and refuses with `StatementMismatch` (§5.6); not shipped; the shipped `stwo_verify` ignores its `public` argument |
| Verifier panic / DoS          | High     | v2.1.0 requires a backend to catch unwinding panics at the FFI boundary and map them to `Invalid` (§5.6); not shipped; the shipped `stwo_verify` has no `catch_unwind`                                                                    |
| Verification bypass           | Critical | `verify_pce` and `verify_aggregated` are the only non-test pipeline functions returning `VerificationResult` and both refuse until a backend is wired; no consensus caller shipped (§5.4, §5.6)                                           |
| Consensus boundary violation  | Critical | Class A pipeline and fixed consensus input list (§5.3, §5.4)                                                                                                                                                                              |
| Public input manipulation     | High     | Binding leaf inside `public_input_root` (§2.1) and signed preimage (§2.3)                                                                                                                                                                 |
| Envelope substitution         | High     | A third party cannot change an envelope field without changing the root and breaking `proof_signature`; re-signing requires the `envelope.source_peer` key (§2.1, §2.3)                                                                   |
| Cross-mission replay          | Medium   | `mission_id` is in the hashed envelope and signing preimage; policy requires mission match (§8.1); a sender holding `source_peer` can re-sign, so mission membership is an admission-layer check (§5.2)                                   |
| Cross-network replay          | Medium   | `MissionProofPolicy::network_id` refuses a mismatched `envelope.network_id` with `PolicyRejected` at §5.2 step 3 (after the mission check); the binding leaf commits `network_id`, so a third party needs a new signature (§2.1, §8.1)    |
| Sender not authorized         | High     | Out-of-band caller check via RFC-0009 identity and mission membership; `verify_pce` proves possession of `envelope.source_peer` only (§5.2)                                                                                               |
| Proof replay on same envelope | Medium   | Admission-layer RFC-0850 §11.2 replay cache keyed by `envelope_id`; `verify_pce` is stateless and `max_proof_age` is a freshness bound only (§5.2)                                                                                        |

### Economic Exploits

| Attack                      | Impact | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Proof spam                  | Medium | No PCE-specific admission fee or rate limit is shipped (Future Work F10); envelope and proof-size bounds limit work per record                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Verification DoS            | Medium | `MAX_PROOF_BLOB_SIZE = 16 MiB` (§2.2, required; shipped code still 1 MiB), `MAX_AGGREGATION_PROOFS = 1024`, `MAX_PUBLIC_INPUTS = 1024` (required), fixed-field parsing; no wall-clock rejection (§Performance Targets); a backend MUST catch FFI panics (§5.6)                                                                                                                                                                                                                                                                                                           |
| Proof reuse without binding | Low    | `binding_leaf` and `proof_signature` cover the full envelope and proof fields, so a third party cannot transplant to another envelope or network without the `source_peer` key, and `MissionProofPolicy` refuses another network, mission or disallowed system (§8.1). The proof itself is verified over the statement built from `public_inputs` (verification key, system id, execution model and `public_inputs`), not over the binding leaf, so a sender holding the key can reuse a proof over unchanged `public_inputs` on a re-signed envelope (§2.1, §5.2, §5.6) |

### Privacy Attacks

| Attack                           | Impact | Mitigation                                                                                                                                                                                                                                     |
| -------------------------------- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Computation inference from proof | Low    | ZK property hides the witness; the proof bytes are cleartext and may leak metadata                                                                                                                                                             |
| Input inference                  | Low    | Raw public inputs and the witness are not exposed; the wire record exposes the embedded envelope, `proof_system_id`, `execution_model`, `proof_commitment`, `public_input_root`, `parent_proof_commitment`, `proof_blob` and `proof_signature` |
| Proof system fingerprinting      | Low    | `proof_system_id` and `execution_model` are cleartext and DO fingerprint the backend; multiple backends do not hide it; encrypted proofs are Future Work F7                                                                                    |

## Adversarial Review

| Threat                           | Impact   | Mitigation                                                                                                                                                                                                                                                                                                                                                                        | Verification                                                                                                                                                                                                                                                              |
| -------------------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Invalid proof acceptance         | Critical | No verifier wired; `verify_pce` refuses with `NoVerifierWired`                                                                                                                                                                                                                                                                                                                    | `test_verify_pce_refuses_without_a_verifier`                                                                                                                                                                                                                              |
| Valid proof rejection            | High     | One documented refusal order matches the RFC                                                                                                                                                                                                                                                                                                                                      | `test_verify_pce_*` refusal tests; `test_pce_full_pipeline`                                                                                                                                                                                                               |
| Proof system downgrade attack    | Medium   | Mission `allowed_proof_systems` policy enforced in `MissionProofPolicy::check`                                                                                                                                                                                                                                                                                                    | `test_verify_pce_rejects_policy_system_and_age`                                                                                                                                                                                                                           |
| Recursive proof manipulation     | High     | `Recursive` requires a non-zero parent; parent is in binding leaf and preimage                                                                                                                                                                                                                                                                                                    | `test_pce_validation_rejects_zero_root_and_bad_parent`, `test_aggregated_proof_verify_structure_*`                                                                                                                                                                        |
| Consensus boundary breach        | Critical | Execution class mapping and fixed consensus inputs (§5.3, §5.4)                                                                                                                                                                                                                                                                                                                   | No shipped consensus caller claimed; `verify_pce` and `verify_aggregated` are the only verdict functions and both refuse `NoVerifierWired`                                                                                                                                |
| Proof blob tampering             | High     | `proof_commitment = BLAKE3-256(proof_blob)`, covered by signature                                                                                                                                                                                                                                                                                                                 | `test_verify_pce_commitment_mismatch`                                                                                                                                                                                                                                     |
| Cross-mission proof replay       | Medium   | `mission_id` bound in leaf/preimage and checked against policy                                                                                                                                                                                                                                                                                                                    | `test_verify_pce_rejects_wrong_mission`                                                                                                                                                                                                                                   |
| Envelope / network substitution  | High     | Full 282-byte envelope wire form is hashed into the binding leaf (a change invalidates the root and signature unless re-signed by `source_peer`) and `MissionProofPolicy::network_id` refuses another network; the backend proof is verified over the statement built from `public_inputs`, not the binding leaf (§2.1, §5.6)                                                     | `test_verify_pce_binding_leaf_prevents_root_substitution`, `test_pce_binding_leaf_depends_on_fields_and_parent_presence`, `test_verify_pce_rejects_cross_network_replay_with_recomputed_root`                                                                             |
| Intent attachment substitution   | High     | Unkeyed domain-separated checksum detects accidental field edits; `validate_for_intent`/`verify` reject an attachment whose claimed `intent_id` differs from the caller's expected id (`IntentMismatch`) and enforce the intent-type mapping fail-closed. Not authentication: a rebuilt attachment claiming the target id passes, and `VerifyFn` receives no intent fields (§6.2) | `test_attachment_validate_for_intent_rejects_transplant_with_recomputed_commitment`, `test_attachment_validate_for_intent_reports_intent_mismatch_first`, `test_attachment_commitment_concrete_vector`, `test_attachment_validate_for_intent_rejects_unknown_intent_type` |
| Unauthenticated aggregate        | High     | `AggregatedProof` carries no signature; v2.1.0 defines the canonical encoding (§7.1.1) and admission path (§7.4), neither shipped; an admitting caller MUST verify the enclosing signed PCE with `verify_pce` (which routes a `Recursive` PCE's `proof_blob` to `verify_aggregate`) and enforce the §7.4 checks                                                                   | `test_aggregated_root_rejects_public_inputs_domain`, `test_verify_aggregated_refuses_without_backend`                                                                                                                                                                     |
| Merkle second-preimage ambiguity | High     | RFC 6962 split without odd-leaf duplication and per-domain leaf tags                                                                                                                                                                                                                                                                                                              | `test_merkle_root_odd_leaf_is_not_duplicated`, `test_merkle_root_domains_are_separated`                                                                                                                                                                                   |
| PCE signature tampering          | High     | Ed25519 over domain-separated preimage covering envelope and proof fields                                                                                                                                                                                                                                                                                                         | `test_verify_pce_rejects_bad_signature`, `test_verify_pce_signature_covers_proof_system_and_mission`                                                                                                                                                                      |
| Oversized PCE / aggregation      | Medium   | 16 MiB blob bound (required; shipped code 1 MiB), 1024-proof aggregation bound, 1024 public-input bound                                                                                                                                                                                                                                                                           | `test_pce_new_rejects_empty_and_oversized_blob`, `test_aggregate_count_bound`                                                                                                                                                                                             |

## Adversary Analysis

| Decision                                                | Who benefits from breaking it                                            | Cost to attacker                                                                                                                                    | Gain if successful                                                   | Defense and cost to legitimate operation                                                                                                                                                                      | Residual risk                                                                                                                                                                                                  |
| ------------------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PCE signature over envelope + proof fields (§2.3)       | Relay or sender attempting swap/detach                                   | Must forge Ed25519 or control `source_peer` key                                                                                                     | False attestation or proof transplant                                | Domain-separated preimage covers full envelope and proof fields; one Ed25519 verify per PCE; negligible cost                                                                                                  | Key compromise until identity rotation (RFC-0009)                                                                                                                                                              |
| Binding leaf inside the public input root (§2.1)        | Sender or key holder attempting to reuse a proof on a different envelope | Must control `envelope.source_peer` (or forge Ed25519) to recompute the leaf, root and signature; the backend proof itself is not bound to the leaf | Re-attach the same proof to a re-signed envelope, network or mission | Merkle leaf hashes the full 282-byte envelope wire form plus system, model and parent; one extra hash; negligible cost. Proof-level envelope binding is not established (forward-engineering, §Compatibility) | A sender holding `source_peer` can reuse a proof with unchanged `public_inputs` on a re-signed envelope; cross-party replay is bounded by the admission-layer mission-membership check (§5.2) and replay cache |
| Deterministic refusal order and input list (§5.2, §5.4) | Node seeking a divergent verdict                                         | Cannot change inputs without failing signature/policy/commitment checks                                                                             | Consensus split                                                      | Single ordered pipeline; all inputs fixed; negligible cost                                                                                                                                                    | None for identical inputs                                                                                                                                                                                      |
| Mission policy evaluation in `verify_pce` (§8.1)        | Mission participant seeking a weaker proof                               | Must be authorized to edit mission policy                                                                                                           | Use a disallowed proof system                                        | `MissionProofPolicy::check` evaluates every shipped policy field before the input-root check (v2.1.0 `required_proof_types` is checked by `check_proof_type` in §9.1 step 8); one vector lookup               | Compromised mission policy authority                                                                                                                                                                           |
| Immediate refusal at the unwired verifier step (§5.2)   | Caller seeking an unverifiable "valid" proof                             | None if `NoVerifierWired` is treated as refusal                                                                                                     | False acceptance of arbitrary bytes                                  | No `VerificationResult` is produced without a wired backend; fail-closed error                                                                                                                                | Integrator ignoring `Err` (caller MUST treat error as refusal)                                                                                                                                                 |
| Bounded blob and aggregation sizes (§2.2, §7.2)         | Spammer seeking a DoS on verify                                          | Must pay to craft up to 16 MiB blobs; parsing work per record is fixed                                                                              | Resource exhaustion                                                  | Deterministic size/count bounds; O(n) field parsing; no wall-clock rule; backend catches panics (§5.6)                                                                                                        | Sustained bandwidth/CPU spam outside consensus, pending F10                                                                                                                                                    |
| Cleartext proof metadata (§2.2, §2.3)                   | Observer performing traffic analysis                                     | Passive observation of `proof_system_id`, roots, blob                                                                                               | Backend fingerprinting / correlation                                 | Documented limitation; no concealment claimed; encrypted proofs are Future Work F7                                                                                                                            | Metadata exposure is accepted pre-production                                                                                                                                                                   |

## Economic Analysis

### Proof Generation Market

The proof generation market creates demand for specialized hardware:

| Hardware       | Proving Speed    | Cost      | Use Case                |
| -------------- | ---------------- | --------- | ----------------------- |
| GPU (RTX 4090) | ~1s for STARK    | $1,500    | General proving         |
| FPGA           | ~100ms for STARK | $10,000   | High-throughput proving |
| ASIC           | ~10ms for STARK  | $100,000+ | Enterprise proving      |
| CPU (AVX-512)  | ~10s for STARK   | $500      | Low-priority proofs     |

### Verification Economics

Verification is cheap compared to generation:

- STARK verification: ~10ms, can be done by any node
- SNARK verification: ~2ms, minimal resource usage
- Aggregated verification: backend check ~50ms for any batch size (structural root check is O(`proof_count`))

This asymmetry (expensive to prove, cheap to verify) is the fundamental economic property enabling PCE.

## Compatibility

**The tree is pre-production.** There is no deployment, no testnet, no generated
DID, no stored DID, and no artifact in the tree that holds an identity. Nothing
is owed a compatibility guarantee, and this RFC states **a clean break**: v2.0.0
replaces v1.1.8's 7-field record with the 8-field record of §2, defines the
DCS wire layout and signing preimage that v1.1.8 left unspecified, and deletes
the duplicate `dps::envelope::ProofCarryingEnvelope` and the conflicting
`dps`/`pce` preimages in the same change. No compatibility window, dual-write
period, deprecation schedule or rollback analysis is specified for a fleet that
does not exist.

**Wire discipline.** The PCE wire record is a new v2 shape with field ids 1–8
(§2.2); when a deployment exists and a shape must change under a fleet, the
change gets a new kind id or protocol version, chosen by the RFC that introduces
it. `PCE_PROTOCOL_VERSION = 2`.

**Forward-engineering guidance.** A future deployment that must migrate live
PCEs would need: a protocol-version bump bound into the envelope, a new signing
domain label, and a transition rule for nodes holding v1 records — none of which
this pre-production revision specifies. Cryptographically binding a proof to its
envelope (not merely signing the leaf) would require the proof system to include
`binding_leaf` in its public inputs; binding an intent attachment to an intent
would require an authenticated carrier and/or a proof system whose public inputs
commit `intent_id` (§2.1, §6.2).

**Bare envelopes and relays.** Bare DOT envelopes without proofs continue to
work unchanged. Gateways that do not support PCE MAY relay PCE bytes as opaque
payload; any participant that relies on an attestation MUST verify it with
`verify_pce`, and relayed bytes fail commitment/signature checks if altered. A
non-participant relay forwards without checking, but that is not verification
and MUST NOT be described as acceptance of the proof.

### RFC-0854 Integration

- DPS supplies the proof-suite identifiers (`ProofSuiteId`, `ProofSystemId`)
  and re-exports the canonical `ProofCarryingEnvelope` defined here; RFC-0854
  defines no proof-system backend trait, so §5.6 defines `PceBackend` and the
  `VerifierEntry.backend` wiring point in core.
- Proof system identifiers and execution models align with RFC-0854's enums;
  `dps::suite` re-exports the types owned by `dot/pce/proof_type.rs`.
- The shipped `verify_pce` returns `PceError::NoVerifierWired` at its verifier
  step until a backend is wired (see §5.2, §5.6).

## Test Vectors

### Merkle and Binding Leaf

```text
Input (the concrete envelope of Proof Attachment and DCS Layout):
  envelope.to_wire_bytes() = the 282-byte RFC-0850 wire form
  proof_system_id = 0x0001 (STWO)
  execution_model = 0x0001 (AIR)
  parent_proof_commitment = None
  public_inputs = [[0xAA; 32], [0xBB; 32]]

Derivations (RFC-0859 §2.1):
  binding_leaf = BLAKE3-256(
      "cipherocto/pce/binding/v2" || envelope.to_wire_bytes() (282) ||
      0x0001 || 0x0001 || 0x00 || [0x00;32])
    = 0b1343e1a0e0aa01cd6140d77e1a1f2fe45f11104f2ad7ab9963df0b834e4f2b

  domain = "cipherocto/pce/public-inputs/v1"
  h(x) = BLAKE3(0x00 || domain || x)
  i(a,b) = BLAKE3(0x01 || a || b)
  leaves = [binding_leaf, [0xAA;32], [0xBB;32]]      // n = 3, k = 2
  left = i(h(binding_leaf), h([0xAA;32]))
  right = h([0xBB;32])                               // not duplicated
  public_input_root = i(left, right)
    = 25f53441cc96cd8b96e839692ce6e6ba4434af87359755d55613d16b530fa8f0
```

### Proof Attachment and DCS Layout

```text
Input:
  envelope = DeterministicEnvelope {
    version = 1, network_id = 1, message_type = 0x0001 (Message),
    envelope_id = 0x11 repeated 32,
    mission_id = 0x22 repeated 32,
    source_peer = Ed25519 verifying-key bytes of seed 0x42 repeated 32
                = 2152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db12,
    origin_gateway = 0x33 repeated 32,
    logical_timestamp = 1000, ttl_hops = 10,
    payload_hash = 0x44 repeated 32,
    route_trace_root = 0x55 repeated 32,
    flags = 0, signature = [0x00; 64]
  }  // 282-byte wire form
  proof_system_id = 0x0001 (STWO)
  execution_model = 0x0001 (AIR)
  proof_blob = [0x00, 0x01, ..., 0xFF] (256 bytes)
  public_inputs = [[0xAA; 32], [0xBB; 32]]
  parent_proof_commitment = None
  attachment intent_id = 0x77 repeated 32
  attachment proof_type = 0x0001 (InferenceProof)

Expected:
  binding_leaf =
    0b1343e1a0e0aa01cd6140d77e1a1f2fe45f11104f2ad7ab9963df0b834e4f2b
  proof_commitment = BLAKE3-256(proof_blob) =
    4a495ba42461748eca8fdad618f976aa726cc2903de9fcb40735a786ac1c196b
  public_input_root = Merkle([binding_leaf] || public_inputs) =
    25f53441cc96cd8b96e839692ce6e6ba4434af87359755d55613d16b530fa8f0
  signing preimage length = 408 bytes (25-byte domain label + 282 + 101)
  proof_signature = Ed25519_sign(seed 0x42 repeated 32, signing preimage) =
    340aed58e156fbaf52b8171ac4f05788976856718169ed0b02c1d8ab6b9e4331
    de06780a8b0a24041d369350a272e0352dcd60e62e6ffc8df7841756d94ab301
  canonical DCS record length = 455 + 256 = 711 bytes (no parent)
  attachment proof_commitment =
    BLAKE3-256("cipherocto/pce/attachment/v1" || [0x77;32] || 0x0001 || proof_blob) =
    329f562e39391fe2ea4855b6c1f6f05c8147a86f7b7279eca0b03b45e123626f
```

The shipped `test_pce_concrete_wire_vector` in
`crates/octo-network/src/dot/pce/envelope.rs` asserts these exact values;
`test_attachment_commitment_concrete_vector` in
`crates/octo-network/src/dot/pce/attachment.rs` asserts the attachment
commitment value.

### DCS Layout Sizes

```text
without parent: 455 + len(proof_blob) bytes
with parent:    487 + len(proof_blob) bytes
MAX_PROOF_BLOB_SIZE = 16_777_216
MAX_AGGREGATION_PROOFS = 1024
MAX_PUBLIC_INPUTS = 1024
```

### Verification Result

```text
Input:
  valid_proof = correctly generated proof with a wired backend
  invalid_proof = random bytes

Expected:
  with a wired backend:  verify_pce(pce, public_inputs, policy, current_timestamp,
                                    sender_algorithm, registry) = Ok(Valid)
                         verify_pce(pce, public_inputs, policy, current_timestamp,
                                    sender_algorithm, registry) = Ok(Invalid)
                         (Invalid for a well-formed PCE whose proof fails backend verification)
  shipped (no backend):  Err(PceError::NoVerifierWired(proof_system_id))
  unknown system:        Err(PceError::UnsupportedSystem(id))
  tampered blob:         Err(PceError::CommitmentMismatch)
  empty blob:            Err(PceError::MalformedProof("empty proof_blob"))
  wrong mission:         Err(PceError::MissionMismatch { expected, actual })
  bad signature:         Err(PceError::InvalidSignature(_))
  wrong public inputs:   Err(PceError::InputMismatch)
  too many inputs:       Err(PceError::MalformedProof("public_inputs exceed MAX_PUBLIC_INPUTS"))
  statement mismatch:    Err(PceError::StatementMismatch(_))  // §5.6, not shipped
```

### Aggregation

```text
Input:
  pces = [PCE_1, PCE_2, PCE_3] (three valid PCEs)

Expected:
  aggregated_public_input_root = Merkle_agg([c1, c2, c3])
    where ci = PCE_i.proof_commitment and Merkle_agg is the §2.1 RFC 6962
    construction under the "cipherocto/pce/aggregation/v1" domain tag
    (n = 3, k = 2: i(i(h(c1), h(c2)), h(c3)), no odd-leaf duplication)
  AggregatedProof::verify_structure() checks the root equals that Merkle root
  shipped aggregate_proofs(...) = Err(PceError::NoVerifierWired(aggregation_system))
  verify_aggregated(agg, registry) = Err(PceError::NoVerifierWired(aggregation_system))
```

The canonical `AggregatedProof` encoding vector is in §7.1.1 (133-byte
encoding). The attachment canonical encoding (§6.3) is a DCS struct whose
`proof_blob` is a Blob and whose `public_inputs` is a `DVEC<32-byte>`; the
shipped `test_attachment_commitment_concrete_vector` pins the commitment
domain, and the implementation mission adds a round-trip vector for §6.3 and
the STWO statement vector of §5.6.

### Statement Binding Vector

```text
Input (STWO, §5.6):
  proof_system_id = 0x0001, execution_model = 0x0001 (AIR)
  public_inputs = [[0xAA; 32], [0xBB; 32]]
  statement bytes = "cipherocto/pce/statement/v1" ||
                    dcs_struct(1: 0001, 2: 0001,
                               3: 00000002 || AA*32 || BB*32)
  length = 111 bytes
  BLAKE3-256(statement bytes) =
    af187e8be30bbef52ca819a651183603ffaa4209229ac40d8e0af3ef687248db
Expected:
  the STWO backend accepts the proof only when
  proof.claim.public_data.public_memory.output has two entries whose [u32;8]
  values decode from the two 32-byte leaves in order, and its program values
  equal the VK program values (§5.6.1); otherwise Err(StatementMismatch).
```

## Alternatives Considered

| Approach                        | Pros                     | Cons                        | Decision |
| ------------------------------- | ------------------------ | --------------------------- | -------- |
| Inline verification (every hop) | Maximum trust            | Impractical — too expensive | Rejected |
| Off-chain proof channel         | No envelope overhead     | Loses transport integration | Rejected |
| Single proof system (STWO only) | Simplest                 | Locks to one vendor         | Rejected |
| Proof as separate envelope      | Compatible with bare DOT | Loses binding guarantee     | Rejected |
| Merkle inclusion proofs only    | Lightweight              | Not ZK — reveals data       | Rejected |

**Decision:** PCE attaches proofs to DOT envelopes, supporting multiple proof
backends via the DPS abstraction layer.

## Implementation Phases

### Phase 1: Core Structure and STWO Backend (Months 1-3)

**Goal:** PCE envelope format with STARK verification.

| Task | Description                                             | RFC Dependency |
| ---- | ------------------------------------------------------- | -------------- |
| 1.1  | Implement `ProofCarryingEnvelope` struct                | RFC-0850       |
| 1.2  | Implement `ProofSystemId` and `ProofCircuitModel` enums | —              |
| 1.3  | Implement `ProofMetadata` struct                        | —              |
| 1.4  | Implement proof commitment computation (BLAKE3-256)     | —              |
| 1.5  | Implement public input Merkle root computation          | —              |
| 1.6  | Implement STWO backend integration                      | RFC-0854       |
| 1.7  | Implement deterministic verification pipeline           | —              |
| 1.8  | Extend PCE signature to cover proof fields              | RFC-0853       |
| 1.9  | Write unit tests for PCE construction and verification  | —              |

**Shipped in v2.0.0:** tasks 1.1, 1.2, 1.4, 1.5, 1.7 (refusal path), 1.8 and
1.9 (the DCS layout, binding leaf and signature are shipped). Tasks 1.3 and 1.6
(backend integration) are not shipped; v2.1.0 specifies their target shapes
(§4.2 `ProofMetadata`, §5.6 `PceBackend`, statement binding and STWO VK
encoding) without claiming they are shipped.

### Phase 2: Multi-Backend Support (Months 3-6)

**Goal:** Support for RISC Zero, SP1, Halo2, Groth16, PLONK.

| Task | Description                                | RFC Dependency |
| ---- | ------------------------------------------ | -------------- |
| 2.1  | Implement RISC Zero backend adapter        | RFC-0854       |
| 2.2  | Implement SP1 backend adapter              | RFC-0854       |
| 2.3  | Implement Halo2 backend adapter            | RFC-0854       |
| 2.4  | Implement Groth16 backend adapter          | RFC-0854       |
| 2.5  | Implement PLONK backend adapter            | RFC-0854       |
| 2.6  | Implement proof system capability registry | —              |
| 2.7  | Implement backend selection logic          | —              |
| 2.8  | Write backend-specific test vectors        | —              |

**Deliverables:** 6 proof backends, capability registry, test vectors.

### Phase 3: Aggregation and Mission Integration (Months 6-9)

**Goal:** Recursive proof aggregation and mission-scoped proof policies.

| Task | Description                                                                      | RFC Dependency |
| ---- | -------------------------------------------------------------------------------- | -------------- |
| 3.1  | Implement `AggregatedProof` struct                                               | RFC-0650       |
| 3.2  | Implement recursive proof aggregation                                            | RFC-0650       |
| 3.3  | Implement aggregated verification (O(1) backend; O(proof_count) structural root) | RFC-0650       |
| 3.4  | Implement `MissionProofPolicy`                                                   | RFC-0855       |
| 3.5  | Implement mission proof policy enforcement                                       | RFC-0855       |
| 3.6  | Implement proof type routing                                                     | —              |
| 3.7  | Write aggregation test vectors                                                   | —              |
| 3.8  | Write mission policy compliance tests                                            | —              |

**Shipped in v2.0.0:** task 3.1 (struct), 3.4 and 3.5 (policy evaluation in
`verify_pce`); 3.2/3.3 refuse until a backend is wired; 3.6 (proof-type routing)
is not shipped. v2.1.0 specifies task 3.6 as the attachment proof type +
`required_proof_types` policy check + capability table (§3.3, §4.2, §6.2,
§8.1, §9.1), and the aggregate encoding/admission path (§7.1.1, §7.4); none is
shipped.

### Phase 4: Economics and Advanced Features (Months 9-12)

**Goal:** Proof market integration, parallel verification, hardening.

| Task | Description                                            | RFC Dependency |
| ---- | ------------------------------------------------------ | -------------- |
| 4.1  | Implement proof generation cost accounting (OCTO-A)    | —              |
| 4.2  | Implement verification reward accounting (OCTO-N)      | —              |
| 4.3  | Implement parallel verification pipeline               | —              |
| 4.4  | Implement proof caching for repeated verification      | —              |
| 4.5  | Implement proof compression for bandwidth optimization | —              |
| 4.6  | Write performance benchmarks                           | —              |
| 4.7  | Write adversarial test suite                           | —              |
| 4.8  | Hardening and stress testing                           | —              |

**Deliverables:** Economics, parallel verification, benchmarks, adversarial tests.

## Key Files to Modify

| File                                            | Change                                                                                                         |
| ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `crates/octo-network/src/dot/pce/mod.rs`        | PCE module root, constants (`MAX_PROOF_BLOB_SIZE = 16_777_216`, `MAX_AGGREGATION_PROOFS`, `MAX_PUBLIC_INPUTS`) |
| `crates/octo-network/src/dot/pce/envelope.rs`   | Canonical `ProofCarryingEnvelope`, DCS layout, binding leaf, signing preimage                                  |
| `crates/octo-network/src/dot/pce/proof_type.rs` | `ProofType`, `ProofTypeValue`, proof system / circuit model / result enums, `ProofSystemCapabilities`          |
| `crates/octo-network/src/dot/pce/backend.rs`    | v2.1.0: `PceBackend`, `PceStatement`, STWO statement encoding (§5.6)                                           |
| `crates/octo-network/src/dot/pce/registry.rs`   | `VerifierRegistry` keyed by `proof_system_id`; `VerifierEntry.backend`                                         |
| `crates/octo-network/src/dot/pce/attachment.rs` | Proof type registry, intent attachment protocol, §6.3 codec, `ProofMetadata`                                   |
| `crates/octo-network/src/dot/pce/error.rs`      | `PceError` variants, including `StatementMismatch`                                                             |
| `crates/octo-network/src/dot/pce/verify.rs`     | Deterministic verification pipeline, backend dispatch, PCE-local Merkle roots                                  |
| `crates/octo-network/src/dot/pce/aggregate.rs`  | Aggregation record, §7.1.1 codec, structural verifier and backend dispatch                                     |
| `crates/octo-network/src/dot/pce/policy.rs`     | Mission proof policy evaluation and `check_proof_type`                                                         |
| `crates/octo-network/src/dom/admission.rs`      | v2.1.0: `check_proof_admission` hook (§9.1) and `ProofRejected` mapping                                        |
| `crates/octo-network/src/dom/error.rs`          | v2.1.0: `DomError::ProofRejected { intent_id, reason }`                                                        |
| `crates/zk-vendor/stwo-sys/src/lib.rs`          | v2.1.0: PCE statement-binding FFI entry point, `catch_unwind`, return-code ABI                                 |

## Future Work

- F1: Proof-of-Inference integration (RFC-0630) — AI model execution proofs
- F2: Proof-of-Dataset integration (RFC-0631) — training data integrity
- F3: Proof-of-Relay integration (RFC-0860) — gateway behavior proofs
- F4: Proof compression for low-bandwidth carriers (LoRa, Bluetooth)
- F5: GPU-accelerated verification for high-throughput gateways
- F6: Cross-chain proof bridges (Ethereum, NEAR, Solana)
- F7: Proof privacy extensions (encrypted proofs for stealth missions)
- F8: Proof delegation (offload proving to specialized hardware nodes)
- F9: DOM admission hook: verify a `ProofSubmission` DGP payload with `verify_pce` before mempool admission (specified in v2.1.0 §9.1; not shipped; no non-test caller)
- F10: PCE-specific admission fee and rate limit (see Security Considerations)
- F11: Wire a real proof-system backend (STWO at `crates/zk-vendor/stwo-sys`) behind `verify_pce` and `verify_aggregated` (boundary specified in v2.1.0 §5.6; not shipped)
- F12: Proof-type routing and a capability registry (`ProofMetadata`, `ProofSystemCapabilities`) (specified in v2.1.0 §3.3, §4.2, §6.2, §8.1, §9.1; not shipped; selecting among multiple circuits per system by `proof_type` remains open)

## Rationale

### Why attach proofs to envelopes instead of separate channels?

Separate proof channels lose the binding guarantee — a proof could be associated with the wrong computation. By embedding proofs in the envelope, the signature covers both the message and its attestation.

### Why support multiple proof backends?

Different use cases have different tradeoffs:

- AI inference: STARK (no trusted setup, large circuits)
- Financial privacy: SNARK (minimal proof size, fast verification)
- Embedded devices: Groth16 (smallest proofs)
- Research: Cairo (native ZKML support)

Locking to one backend would exclude valid use cases.

### Why recursive aggregation?

Without aggregation, N proofs require N verifications. With recursive aggregation, N proofs require 1 verification. This is critical for:

- High-throughput mission overlays with thousands of envelopes
- Bandwidth-constrained carriers (LoRa, Bluetooth)
- Consensus nodes that must verify all proofs in a block

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1.0.0   | 2026-05-25 | Initial draft — PCE format, proof systems, verification, aggregation, phases                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 1.1.0   | 2026-05-26 | Adversarial review fixes: canonical proof boundary, RFC-0008 execution classes, verification latency, DOM integration, deterministic numerics                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.1.1   | 2026-12-20 | **Amendment — the verification interface and Key Files match the shipped PCE module.** The `DeterministicProofSystem` trait was removed from RFC-0854 and from the tree; §RFC-0854 Integration now cites the proof-suite identifiers and `ProofCarryingEnvelope` and records the shipped `PceError::NoVerifierWired` refusal at the verifier step. §5.2 records the shipped pipeline's status, and Key Files lists the nine `dot/pce/` files that exist instead of the seven `dot/pce/backends/*` paths that do not. **No wire format or verification rule changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.2   | 2026-12-20 | **Round 1 adversarial review fix.** The four §Related Use Cases links now resolve — they said `../../docs/use-cases/…`, which from `rfcs/draft/networking/` resolves to the nonexistent `rfcs/docs/use-cases/…`, and now say `../../../docs/use-cases/…`. **No wire format or verification rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.3   | 2026-12-20 | **Round 2 adversarial review fix.** §10's error enum is brought up to the shipped eight-variant `PceError` (`InvalidSignature(String)`, `CommitmentMismatch`, `UnsupportedSystem(u16)`, `MalformedProof(String)`, `InputMismatch`, `AggregationError { reason: String }`, `ProofBlobTooLarge { actual, limit }`, `NoVerifierWired(u16)`), so it no longer contradicts the `NoVerifierWired` and `MalformedProof("empty proof_blob")` refusals cited by §5.2 and RFC-0854. **No wire format or verification rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.4   | 2026-12-20 | **Round 3 adversarial review fix.** §3.2's `ProofCircuitModel` variant is renamed `ZkVm = 0x0004` to match the shipped `dot/pce/proof_type.rs` and RFC-0854 §2. **No wire format or verification rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 1.1.5   | 2026-12-20 | **Round 4 adversarial review fixes.** §8.1's `MissionProofPolicy` fields use the shipped `Vec<u16>` and `u16` shapes, and §2's `ProofCarryingEnvelope` snippet drops the non-existent `#[repr(C)]`, matching `dot/pce/policy.rs` and `dot/pce/envelope.rs`. **No wire format or verification rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 1.1.6   | 2026-12-20 | **Round 5 adversarial review fixes.** §7.1's `AggregatedProof` matches the shipped `dot/pce/aggregate.rs` shape (`u16` aggregation system, no `#[repr(C)]`), §4.1 shows the shipped eight-variant `ProofType` and its `ProofTypeValue` wrapper, §4.2 labels `ProofMetadata` as planned, and the Key Files row names the types `proof_type.rs` actually carries. **No wire format or verification rule changed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 1.1.7   | 2026-12-20 | **Round 6 adversarial review fixes.** §2's signature-coverage preimage and Proof Attachment vector were aligned to the shipped `to_signing_bytes` in `dot/pce/envelope.rs` (`envelope_id`, no `execution_model`, 32 zero bytes for a missing parent) and recorded the different `dps/envelope.rs` preimage. The signing preimage is verification-relevant and is replaced in v2.0.0; the shipped preimage was unchanged at this revision.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.8   | 2026-12-20 | **Round 7 adversarial review fixes.** §2's construction step and §6.1's attachment step were reworded to say the signing preimage covered the envelope id and proof fields rather than the full envelope, matching the then-shipped `to_signing_bytes`. The signing preimage is replaced in v2.0.0; the shipped preimage was unchanged at this revision.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 2.0.0   | 2026-12-23 | **Clean break — PCE corrected end to end after the Round 1 adversarial review.** Defines the canonical 8-field `ProofCarryingEnvelope` (adds `proof_signature`; `dps::envelope` re-exports the one type), the RFC-0126 DCS field ids 1–8 and 455/487-byte framing, `MAX_PROOF_BLOB_SIZE = 1 MiB` as one constant, the RFC-6962-style Merkle rules, the binding-leaf derivation inside `public_input_root`, and a domain-separated signing preimage covering the full envelope and proof fields. Defines `verify_pce(pce, public_inputs, policy, current_timestamp, sender_algorithm, registry)` with one documented refusal order, `VerificationResult::{Valid, Invalid}`-only verdicts, a `VerifierRegistry` keyed by `proof_system_id` as the verification-key source, an evaluated `MissionProofPolicy` (removes unevaluable `required_proof_types`/`min_security_level`), and `PceError`'s 11 variants. Rewrites aggregation (`aggregated_public_input_root = Merkle(inner_proof_commitments)`, per-inner validation, bound 1024, honest refusal at the unwired prover/verifier step, `verify_aggregated`), removes the latency-based consensus rejection, corrects execution classes to RFC-0854, removes the OCrypt encryption claim, reconciles privacy/economics/performance tables and the DOM-integration claims (§9 is planned; no shipped `check_admission` hook), aligns §6 attachment with the shipped `IntentProofAttachment` and intent-type mapping, corrects the `RelayProof` RFC-0860 citation, and adds Roles and Authorities, Lifecycle, Determinism, Error Handling, Implicit Assumptions Audit and Adversary Analysis sections. Version pins in `docs/architecture/octo-network-architecture.md` are synchronized; RFC-0854 §4 is amended to add `proof_signature`. |
| 2.0.1   | 2026-12-23 | **Round 2 adversarial review fixes.** §5.4's consensus-input list now names `current_timestamp` and `sender_algorithm`; the Proof Attachment and DCS Layout vector is concrete (fields, hashes, signature, length) with a shipped asserting test; §8.2's proof-type column is marked illustrative because proof-type routing is not carried or enforced; G7 and the Privacy Attacks table enumerate every exposed wire field; §2.3, §9 and the Implicit Assumptions Audit state that `verify_pce` does not verify the embedded DOT envelope's `envelope.signature`; §10 records that `VerifierRegistry::register` keys by `entry.proof_system`; `ProofTypeEntry::requires_aggregation` is removed; the binding-leaf and doc-citation tests are corrected. No wire layout, DCS field list, binding-leaf or signing-preimage byte rule changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 2.0.2   | 2026-12-23 | **Round 3 adversarial review fixes.** The binding leaf now hashes the full 282-byte `envelope.to_wire_bytes()` under `cipherocto/pce/binding/v2` (commits `network_id`, `mission_id`, `envelope_id`, `logical_timestamp`, `payload_hash`, `route_trace_root`, `flags`, `ttl_hops` and the DOT signature); the PCE Merkle root is the RFC 6962 split rule with domain-tagged leaves and no odd-leaf duplication (`cipherocto/pce/public-inputs/v1`; aggregation root uses `cipherocto/pce/aggregation/v1`); `IntentProofAttachment` binds `intent_id` and `proof_type` into its commitment and adds `validate_for_intent`; the RFC states the registry-eviction precondition, sender authorization, stateless replay delegation to RFC-0850 §11.2, and that an `AggregatedProof` is authenticated only through a signed PCE; O(1) aggregated-verification claims are qualified (structural check O(`proof_count`)); §6.2 and §2 match the code; the stranded Version History row is joined to the table; RFC-0854 §5 defers to RFC-0859 §5.4, its replay and verifier-key claims are corrected and its version pins dropped.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 2.0.3   | 2026-12-24 | **Round 4 adversarial review fixes.** `MissionProofPolicy` gains `network_id` and `check` refuses a mismatched `envelope.network_id` with `PolicyRejected`, so cross-network replay is enforced (the binding leaf only commits the sender-chosen `network_id`); `IntentProofAttachment` adds `IntentMismatch`, `validate_for_intent(expected_intent_id, intent_type, registry)` and `verify(expected_intent_id, intent_type, registry)` compare the attachment against the caller's target intent, unknown intent types are refused fail-closed, and the commitment is documented as an unkeyed checksum whose integrity does not cover `public_inputs`; `AggregatedProof` authentication is stated as requiring both `verify_pce` on an enclosing PCE and `verify_aggregated` (no canonical aggregate encoding or admission path is shipped and `verify_pce` never parses `proof_blob`); the shared eviction epoch is enumerated as a consensus input; a fixed attachment-commitment vector and decoder, validator and registry-boundary tests pin the guards; the DCS field table drops its duplicate id column and the Key Files row no longer says "Merkle delegation"; RFC-0854 §8's VK Merkle-commitment and O(1) wording are corrected and `common::merkle`'s non-universal doc is fixed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 2.0.4   | 2026-12-24 | **Round 5 adversarial review fixes.** §2.1, §5.2, the Security table and the Adversary Analysis now state that the binding leaf is signed into `public_input_root` but is NOT a proof input: the backend verifier receives only `public_inputs` and `proof_blob`, so a sender holding `source_peer` can reuse a proof over unchanged `public_inputs` on a re-signed envelope, and proof-level envelope binding is forward-engineering guidance (§Compatibility); §6.2, the Security table and the `IntentProofAttachment` docs state that `validate_for_intent` compares the attachment's claimed `intent_id` and is not authentication (a rebuilt attachment claiming the target id passes, and `VerifyFn` receives no intent fields); §5.2 states the mission-first policy order and §8.1 lists `mission_id` before `network_id`; the unqualified RFC-0650 O(1) statement is removed; tests pin the `IntentMismatch` precedence against later-check failures and the full 0x0001–0x0008 intent-type mapping; `verify.rs`, `common/merkle` and `aggregate.rs` docs match; RFC-0854's VK-compromise and migration rows are marked planned and the architecture dependency matrix drops the reciprocal PCE→DPS cell.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 2.1.0   | 2026-12-24 | **Amendment — backend boundary, aggregate admission, DOM admission hook and proof-type routing.** §2.2 raises `MAX_PROOF_BLOB_SIZE` to `16_777_216` (a reference STWO proof is 6,289,495 bytes) and makes field 5 an RFC-0127 Blob, adds `MAX_PUBLIC_INPUTS = 1024`; §3.3 ships the `ProofSystemCapabilities` table as a normative capability check used in §5.2 step 3; §4.2 makes `ProofMetadata` a derived view; §5.6 defines the `PceBackend` trait, `PceStatement`, the statement-binding obligation (program identity, exact public inputs, system/model), deterministic verdict order, FFI panic isolation and the STWO VK encoding; §6.2 changes `ProofSubmission` to accept any allocated proof type and §6.3 defines the canonical `IntentProofAttachment` DCS codec; §7.1.1 defines the canonical `AggregatedProof` DCS codec and vector (133 bytes), §7.4 defines the aggregate admission path with `PCE_TOP_LEVEL_AGGREGATE_PARENT`; §8.1 restores `required_proof_types` with `check_proof_type`; §9.1 defines `check_proof_admission`, the DGP fragment payload reconciliation, the ordered refusal list and `DomError::ProofRejected` reason table; `PceError` gains `StatementMismatch`. Every specified item records itself as not shipped where the code does not enforce it. **No shipped wire shape changed in this revision**; the blob-bound and Blob-encoding changes are clean-break requirements for the implementation mission.                                                                                                                                                                                                                                                                                                                                 |
| 2.1.1   | 2026-12-24 | **Round 1 adversarial review fixes on the v2.1.0 amendment.** A `Recursive` PCE is an execution mode of a supporting system, not a capability `execution_model` value: §3.3 and §5.2 step 3 now require `supports_recursion` for `Recursive` and compare `execution_model` only for non-recursive PCEs; §5.2 step 5 routes a `Recursive` PCE to `entry.backend.verify_aggregate` after decoding the canonical aggregate and checking `aggregation_system`, and §5.6/§7.1/§7.3/§7.4/§9.1 step 15 state that routing (the STWO `verify_proof` path accepts only AIR); nested bounds are stated: an `AggregatedProof` encoding is at most `MAX_PROOF_BLOB_SIZE` (`aggregated_blob <= 16_777_150 - 32*proof_count`, replacing the unreachable 16_810_050 maximum) and a PCE carried by an attachment has an inner blob `<= 16_776_729` bytes; §4.2's `ProofMetadata::from_parts` takes the caller's `expected_intent_id`; §6.2 defines `validate_structure()` and labels the shipped `ProofSubmission` mapping; §6.3 drops the non-existent field-1/3 length check; the STWO adapter parses before binding and cites the recipe's six-word wrapper header; §8.2, the policy/authority rows, the proof-reuse/aggregate rows, the performance table and the step cross-reference are corrected; §3.3 sets Halo2 `supports_recursion = Yes` to match RFC-0854 §3. **No shipped wire shape or code path changed.**                                                                                                                                                                                                                                                                                                                                                                                 |
| 2.1.2   | 2026-12-24 | **Round 2 adversarial review fixes on the v2.1.0 amendment.** §6.2 now states that §9.1 requires no `ProofTypeRegistry` entry (step 6 checks the intent-type mapping, step 8 is `policy.check_proof_type`); §5.6 puts the STWO adapter's binding checks in the normative order (program identity and VK variant, then public inputs/output, then the statement system/model check) and notes that a proof encoding with no declared system/model is checked at the statement level last; §7.1.1 wraps every `from_canonical_dcs_bytes`/`verify_structure` failure as `MalformedProof`, and §7.3 adds the total-encoding bound to `verify_structure` (shipped code is noted as weaker); §6.3 states the attachment-carried inner-blob limit per framing (16_776_761 parentless, 16_776_729 with parent) and notes §9.1 enforces it through the outer blob bound plus PCE `validate`; §5.4 scopes the consensus-input list to `verify_pce` and enumerates the §9.1 hook inputs separately; §9.1 step 15 now checks the parent sentinel first and marks the remaining re-derivations as defensive; the duplicate `### 8. Mission-Scoped Proofs` heading is removed and stale `verify_aggregated` MUSTs, the cross-reference and the implicit-assumption row title are corrected. **No shipped wire shape or code path changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 2.1.3   | 2026-12-24 | **Round 3 adversarial review low/meta fixes.** §5.4 enumerates all `OverlayIntent` fields and lists `attachment.proof_type` once; §5.6's proof-encoding cross-reference now points to the named-system bullets and the wrapper-header sentence cites the recipe's six-word `NOT_RETURNING_HEADER_SIZE = 6` record instead of asserting upstream `verify_program` behavior; §7.3 pins `ProofBlobTooLarge { actual, limit: 16_777_150 - 32*proof_count }` for the total-encoding bound (wrapped as `MalformedProof` by the §7.1.1 codec); §9.1's not-shipped sentence names `IntentProofAttachment::validate_structure`; the architecture dependency matrix rows and Mermaid graph are aligned to the RFC `Requires:` lists, including `DRS --> PoRelay`; stale shipped PCE comments are aligned with v2.1.3. **No shipped wire shape or code path changed.**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

## Related RFCs

- RFC-0850 (Networking): Deterministic Overlay Transport — envelope format
- RFC-0853 (Networking): Overlay Cryptography — cryptographic primitives
- RFC-0854 (Networking): Deterministic Proof Substrate — proof abstraction layer
- RFC-0855 (Networking): Mission Overlay Networks — mission-scoped proofs
- RFC-0860 (Networking): Proof-of-Relay — relay behavior proofs
- RFC-0630 (Proof Systems): Proof-of-Inference Consensus — AI inference proofs
- RFC-0650 (Proof Systems): Proof Aggregation Protocol — recursive aggregation
- RFC-0631 (Proof Systems): Proof-of-Dataset Integrity — dataset proofs

## Related Use Cases

- [Verifiable AI Agents in DeFi](../../../docs/use-cases/verifiable-ai-agents-defi.md)
- [Verifiable Reasoning Traces](../../../docs/use-cases/verifiable-reasoning-traces.md)
- [Probabilistic Verification Markets](../../../docs/use-cases/probabilistic-verification-markets.md)
- [Provable Quality of Service](../../../docs/use-cases/provable-quality-of-service.md)

---

**Version:** 2.1.3
**Submission Date:** 2026-05-25
**Last Updated:** 2026-12-24
**Changes:** Amendment for the four PCE-side gaps: the verifier backend boundary and STWO statement binding (§5.6), the canonical `AggregatedProof` encoding and admission path (§7.1.1, §7.4), the DOM proof-submission admission hook (§9.1), and proof-type routing with the capability table (§3.3, §4.2, §6.2, §8.1). Blob bound raised to 16 MiB with RFC-0127 Blob framing and `MAX_PUBLIC_INPUTS = 1024`. Each new normative item is marked not shipped where the tree does not enforce it. v2.1.1 closes the adversarial review round-1 findings: recursive-PCE capability and backend routing, nested size bounds, `validate_structure`, the `ProofMetadata` intent parameter, and stale-copy corrections. v2.1.2 closes the round-2 findings: the hook/registry wording, STWO binding order, the aggregate total-encoding structural bound, codec error mapping, the per-framing attachment sub-limit, the scoped consensus-input list, the reachable step-15 codes, and stale copies. v2.1.3 closes the remaining low/meta items: full `OverlayIntent` enumeration, the wrapper-header cross-reference, the total-encoding error variant, the `IntentProofAttachment::validate_structure` qualifier, the architecture dependency matrix and graph edge, and stale shipped comments.
