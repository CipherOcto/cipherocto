---
title: "RFC-0859: Proof-Carrying Envelopes (PCE)"
status: Draft
version: 2.0.4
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

Draft (v2.0.4)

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
3. **Mission policy** — a `MissionProofPolicy` is published by the mission (RFC-0855) and evaluates the network id, mission id, allowed proof systems, aggregation requirement and maximum proof age (§8.1).
4. **Intent-attachment verification** — a `ProofTypeRegistry` entry registers the `VerifyFn` used for an `IntentProofAttachment`; the default registry is empty and fails closed (§6.2).
5. **Aggregation** — a caller may request aggregation, but `aggregate_proofs` refuses at the unwired recursive-proving step and never fabricates an aggregated blob (§7.2). An `AggregatedProof` carries no signature and has no canonical encoding or shipped admission path; a future caller MUST verify both the enclosing signed PCE with `verify_pce` and the decoded aggregate with `verify_aggregated` (§7.1, §7.3).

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
  receives only `public_inputs` and `proof_blob`. A sender holding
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
| 5        | `proof_blob`              | DCS byte string (4-byte big-endian length + bytes)                 |
| 6        | `execution_model`         | `u16` big-endian                                                   |
| 7        | `parent_proof_commitment` | DCS `Option`: `0x00` for `None`, `0x01` then 32 bytes for `Some`   |
| 8        | `proof_signature`         | 64 raw bytes                                                       |

- `MAX_PROOF_BLOB_SIZE = 1_048_576` (1 MiB, the `octo-determin` DCS length
  limit `DCS_MAX_LENGTH = 1 << 20`, which matches the RFC-0126 §String
  1 MB ceiling; RFC-0127 gives Blob a 4 GB ceiling and PCE chooses the
  stricter 1 MiB bound). `proof_blob` and `aggregated_blob` MUST NOT exceed it.
- The fixed framing overhead excluding `proof_blob` is **455 bytes** when the
  parent is absent and **487 bytes** when present (the parent adds 32 bytes in
  field 7). The total record length is `455 + len(proof_blob)` or
  `487 + len(proof_blob)`.
- The decoder is schema-driven: it expects field ids 1 through 8 in order and
  rejects an out-of-order or unknown field id, trailing bytes, an option tag
  other than `0x00`/`0x01`, an embedded envelope whose length is not 282, an
  unknown `proof_system_id`, an unknown `execution_model`, and an oversized
  blob. It does not run validation; callers MUST call `validate()`.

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
2. Serialize the proof blob using RFC-0126 DCS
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

#### 3.3 Proof System Capabilities (Planned)

`ProofSystemCapabilities` is **planned (Phase 2 task 2.6) and not shipped**.
No capability table is authoritative until the struct exists; the table below
records the intended allocation only.

```rust
struct ProofSystemCapabilities {
    system_id: ProofSystemId,
    execution_model: ProofCircuitModel,
    typical_proof_size: u32,
    typical_verify_time_us: u32,
    requires_trusted_setup: bool,
    supports_recursion: bool,
    quantum_resistant: bool,
    max_circuit_size: u64,
}
```

| System     | Proof Size | Verify Time | Trusted Setup | Recursive | Quantum-Resistant |
| ---------- | ---------- | ----------- | ------------- | --------- | ----------------- |
| STWO       | ~50KB      | ~10ms       | No            | Yes       | Yes               |
| RISC Zero  | ~100KB     | ~50ms       | No            | Yes       | Yes               |
| SP1        | ~100KB     | ~50ms       | No            | Yes       | Yes               |
| Winterfell | ~50KB      | ~10ms       | No            | Yes       | Yes               |
| Halo2      | ~1KB       | ~5ms        | No (IPA)      | No        | No                |
| Groth16    | ~256B      | ~2ms        | Per-circuit   | No        | No                |
| PLONK      | ~1KB       | ~5ms        | Universal     | Yes       | No                |
| Cairo      | ~50KB      | ~10ms       | No            | Yes       | Yes               |

No proof-system backend lives in DPS or PCE: the real STWO verifier is at
`crates/zk-vendor/stwo-sys`, and `verify_pce` refuses at its verifier step until
a backend is wired.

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

`ProofMetadata` is a **planned structure (Phase 1 task 1.3) and is not
shipped**. Proof-type routing over envelopes is likewise not yet carried by the
PCE wire record; `MissionProofPolicy` therefore has no `required_proof_types`
field (§8.1).

#### 4.2 Proof Type Metadata (Planned)

```rust
struct ProofMetadata {
    proof_type: ProofType,
    proof_system: ProofSystemId,
    execution_model: ProofCircuitModel,
    generation_timestamp: u64,
    computation_hash: Option<[u8; 32]>,
    dataset_hash: Option<[u8; 32]>,
    mission_id: Option<[u8; 32]>,
}
```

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
    //    1c. proof_blob.length <= 1 MiB     -> Err(ProofBlobTooLarge{actual,limit})
    //    1d. proof_blob non-empty           -> Err(MalformedProof("empty proof_blob"))
    //    1e. public_input_root != 0         -> Err(MalformedProof(...))
    //    1f. BLAKE3(proof_blob) == commitment -> Err(CommitmentMismatch)
    //    1g. Recursive iff parent Some(non-zero) -> Err(MalformedProof(...))
    validate(pce)

    // 2. PCE signature (§2.3)
    if not Ed25519_verify(sender_algorithm, pce.envelope.source_peer,
                          pce.signing_bytes(), pce.proof_signature):
        return Err(InvalidSignature)

    // 3. Mission policy (§8.1)
    if pce.envelope.mission_id != policy.mission_id:
        return Err(MissionMismatch)
    if pce.envelope.network_id != policy.network_id:
        return Err(PolicyRejected)
    if pce.proof_system_id not in policy.allowed_proof_systems:
        return Err(PolicyRejected)
    if policy.require_aggregation and pce.execution_model != Recursive:
        return Err(PolicyRejected)
    if current_timestamp < pce.envelope.logical_timestamp:
        return Err(PolicyRejected)
    if current_timestamp - pce.envelope.logical_timestamp > policy.max_proof_age:
        return Err(PolicyRejected)

    // 4. Public input root (§2.1)
    if Merkle([pce.binding_leaf()] || public_inputs) != pce.public_input_root:
        return Err(InputMismatch)

    // 5. Verifier lookup and backend verification
    entry = registry.lookup(pce.proof_system_id)
    if entry is None:
        return Err(NoVerifierWired(pce.proof_system_id))
    // The verification key is entry.verification_key. No proof-system
    // backend trait exists (RFC-0854 §1); the concrete backend is wired on
    // the existing path (crates/zk-vendor/stwo-sys for STWO).
    // backend_verify verifies over `public_inputs` and `proof_blob` only;
    // `binding_leaf` is checked by step 4 but is not a proof input (§2.1).
    return backend_verify(entry.verification_key, public_inputs, pce.proof_blob)
```

**Shipped status.** `verify_pce` in
`crates/octo-network/src/dot/pce/verify.rs` implements steps 1–4 and the
registry lookup, and returns `PceError::NoVerifierWired` at step 5 because no
backend is wired. It never returns a `VerificationResult` value today. The
`VerifierRegistry` is keyed by `proof_system_id` and is the single source of
the `verification_key`.

**Preconditions on the caller.** Step 2 proves possession of the Ed25519 key
named by `envelope.source_peer`; it does NOT authorize that key for the
mission, which MUST be checked by the admission layer through RFC-0009
identity and mission membership. Network binding is enforced by step 3: the
caller supplies a policy whose `network_id` equals the receiving network, so a
PCE minted for another network (even with a recomputed root and a valid
signature) is refused with `PolicyRejected` once the mission id matches (a
mission mismatch is reported first as `MissionMismatch`). The backend proof is
verified over `public_inputs` only; `binding_leaf` is authenticated by the
signed root, not by the proof (§2.1). Step 5 reads the registry exactly
as passed: `verify_pce` does not consult `expires_at`, so the caller MUST call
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

**Consensus MAY depend ONLY on:**

- `public_inputs` — the claimed inputs to computation (Merkle-committed with the binding leaf in §2.1)
- `pce` — the decoded `ProofCarryingEnvelope` record: its `envelope` (all RFC-0850 fields, including `mission_id`, `logical_timestamp`, `network_id`, `source_peer`, `payload_hash`, `route_trace_root`, `flags`, `ttl_hops` and `signature`), `proof_commitment`, `public_input_root`, `execution_model`, `parent_proof_commitment` and `proof_signature`; every field is covered by the binding leaf, the signing preimage or the checks of §2 and §5.2 (including the §5.2 step 2 signature check)
- `proof_system_id` — the proof system identifier from the envelope
- `verification_key` — the key resolved from the verifier registry for that system
- `current_epoch` — the shared admission epoch passed to `evict_expired(current_epoch)` to produce `verifier_registry_state`; verifying nodes MUST use the same `current_epoch` for an admission decision (the same class of requirement as `current_timestamp`), and `verify_pce` does not take the epoch itself (§5.2, §10)
- `verifier_registry_state` — the `VerifierRegistry` after `evict_expired(current_epoch)` for that shared epoch; `verify_pce` reads that state as-is (§5.2, §10)
- `canonical_verifier` — the proof system's deterministic verification algorithm
- `proof_bytes` — the serialized proof blob (as committed in `proof_commitment`)
- `mission_policy` — the network id, mission id, allowed systems, aggregation requirement and logical-time age bound
- `current_timestamp` — the caller-supplied logical timestamp used by the policy age and future-time check (§8.1); verifying nodes MUST use the same logical time for an admission decision
- `sender_algorithm` — the RFC-0009 algorithm identifier the verifier resolves from its own registry for `envelope.source_peer` (§2.3); the PCE carries no algorithm field
- `verification_result` — the deterministic result (`Valid` / `Invalid`)
- the PCE signature check over the §2.3 preimage

**Enforcement status.** Within this crate, `verify_pce` and `verify_aggregated`
are the only non-test pipeline functions that return a `VerificationResult`: `verify_pce` handles
a single PCE and `verify_aggregated` handles an `AggregatedProof` (§7.3). Both
refuse at their verifier step with `PceError::NoVerifierWired` because no
backend is wired, and no consensus integration point calls either yet (§9,
Future Work F9). A caller that admits or acts on a PCE MUST call `verify_pce`;
a caller that admits or acts on an aggregated proof MUST call `verify_pce` on
its enclosing signed PCE and `verify_aggregated` on the decoded aggregate
(`verify_pce` alone does not inspect aggregate structure). The rule that consensus depends only on the inputs above
is a requirement on the integrator and is not enforced by a caller outside
`#[cfg(test)]` in this tree.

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

| Intent type        | Value  | Expected `ProofType`           |
| ------------------ | ------ | ------------------------------ |
| Transaction        | 0x0001 | InferenceProof (0x0001)        |
| MissionCommand     | 0x0002 | MissionExecutionProof (0x0003) |
| AIExecution        | 0x0003 | InferenceProof (0x0001)        |
| ConsensusVote      | 0x0004 | ValidatorAttestation (0x0005)  |
| ProofSubmission    | 0x0005 | AggregatedProof (0x0006)       |
| ResourceLease      | 0x0006 | StateTransitionProof (0x0008)  |
| GovernanceProposal | 0x0007 | MembershipProof (0x0007)       |
| RelayCommitment    | 0x0008 | RelayProof (0x0004)            |
| Any other value    | other  | refused: `MalformedProof`      |

Intent binding therefore requires an authenticated carrier and/or a proof system
whose public inputs commit `intent_id`; neither is shipped (§9). The unkeyed
commitment alone cannot stop a recomputed transplant, and the
`validate_for_intent` comparison only rejects an attachment whose claimed
`intent_id` or `proof_type` is not the target intent's; a rebuilt attachment
claiming the target id passes.

This attachment layer is not wired into DOM admission; see §9.

#### 6.3 Detachment, Replacement and Downgrade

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
is NOT independently authenticated. This RFC defines no canonical wire encoding
of `AggregatedProof` and ships no aggregate admission path (§9), so no
consensus caller may admit an `AggregatedProof` today. A future admission path
MUST carry the aggregate inside a signed `ProofCarryingEnvelope`
(`execution_model = Recursive`, whose `proof_blob` holds the aggregate's
canonical encoding) — `verify_pce` authenticates only that enclosing PCE and
never parses `proof_blob`, so the admitting caller MUST ALSO decode the
aggregate and run `verify_aggregated` on it. The enclosing `Recursive` PCE
requires a non-zero `parent_proof_commitment` (§2.4 step 6); the parent chosen
for a top-level aggregate is defined by the enclosing protocol and is not
specified here.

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
proof_count`, non-empty `aggregated_blob` at most `MAX_PROOF_BLOB_SIZE`, known
`aggregation_system`, and `aggregated_public_input_root ==
Merkle_agg(inner_proof_commitments)` under the
`"cipherocto/pce/aggregation/v1"` domain. `verify_aggregated(agg, registry)`
then looks up `verification_key` by `aggregation_system` and refuses with
`NoVerifierWired` until a backend is wired. Structural verification is
O(`proof_count`) because it recomputes the Merkle root over the carried
commitments; only the backend cryptographic check of `aggregated_blob` is O(1)
in the number of inner proofs once a backend exists. `verify_aggregated`
proves only structural consistency and the backend verdict; it does not
authenticate a sender or bind a mission. A consensus caller MUST admit an
aggregate only by verifying the enclosing signed `ProofCarryingEnvelope` with
`verify_pce` AND running `verify_aggregated` on the decoded aggregate;
`verify_pce` alone does not check `AggregatedProof` structure or its root
(§7.1). No canonical aggregate encoding or admission path is shipped.

### 8. Mission-Scoped Proofs

#### 8.1 Mission Proof Domains

Each Mission Overlay Network (RFC-0855) MAY define its own proof requirements.
Every field of the shipped policy is evaluated by `MissionProofPolicy::check`,
which `verify_pce` calls; no field is inert.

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
- `required_proof_types` and `min_security_level` were removed: the PCE wire
  record carries no proof type and no shipped capability/security-level
  registry exists. Proof-type routing and a capability registry are planned
  (Phase 2 task 2.6 and Phase 3 task 3.6).

#### 8.2 Mission Proof Examples

The illustrative proof type names the type an intent-attachment producer would
register for the mission (§6.2). It is NOT carried in the PCE wire record and
`MissionProofPolicy` does not enforce it (§4.1, §8.1); only the
`Allowed ProofSystemId` and the other `MissionProofPolicy` fields are enforced.

| Mission Type         | Illustrative Proof Type | Allowed ProofSystemId                                           | Rationale               |
| -------------------- | ----------------------- | --------------------------------------------------------------- | ----------------------- |
| AI Inference         | InferenceProof          | STWO (0x0001), Cairo (0x0008)                                   | Verifiable AI execution |
| Financial Settlement | StateTransitionProof    | Groth16 (0x0006), PLONK (0x0007)                                | Minimal proof size      |
| Data Integrity       | DatasetIntegrityProof   | STWO (0x0001), Winterfell (0x0004)                              | No trusted setup        |
| Relay Audit          | RelayProof              | STWO (0x0001)                                                   | Efficient aggregation   |
| Governance           | ValidatorAttestation    | Any allocated `ProofSystemId` listed in `allowed_proof_systems` | Mission-configured      |

### 9. DOM Integration (Planned)

RFC-0857 §1 states that `OverlayIntent` carries only `payload_root`; the payload
itself travels in the DGP `GossipObject` wrapper. There is no
`ProofSubmissionIntent` struct in the tree, and `check_admission` does not call
`verify_pce`.

The intended integration (Future Work F9, not shipped) is:

1. A producer encodes a PCE with the §2.2 DCS layout and puts those bytes in the
   DGP wrapper payload of a `ProofSubmission` intent (`IntentType::ProofSubmission`,
   0x0005).
2. The intent's `payload_root = BLAKE3-256(canonical PCE bytes)`.
3. An admission hook would verify the wrapper payload root, verify the embedded
   DOT envelope signature under RFC-0850, decode the PCE with
   `from_canonical_dcs_bytes`, call `validate()`, and call `verify_pce` with the
   mission policy and current logical timestamp. It would also check the
   RFC-0850 §11.2 replay cache keyed by `envelope_id` and the out-of-band
   sender authorization (`envelope.source_peer`) for the mission. Only
   `Ok(Valid)` would admit the intent; `Ok(Invalid)` and every `PceError` would
   reject it.

Until that hook ships, PCE proof verification is not part of DOM admission, and
no shipped code claims it is.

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
}
```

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
`expires_at: Option<u64>`. `VerifierRegistry::register` takes a `VerifierEntry`
and keys it by `entry.proof_system`, so the map key and the entry's
`proof_system` field cannot disagree. It is the source of the `verification_key`
used by the verifier backend. `verify_pce` and `verify_aggregated` read the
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
| Proof size (STARK)               | <100KB          | Typical inference proof                                            |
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
`MAX_PROOF_BLOB_SIZE`, `MAX_AGGREGATION_PROOFS` and the fixed-field parsing of
§2.2, not by a wall-clock threshold.

## Implicit Assumptions Audit

| Assumption                                                                           | Where Relied Upon | Blast Radius if False                                                             | Mitigation / Status                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------------------------------ | ----------------- | --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| No proof-system backend is wired; `verify_pce` refuses at step 5                     | §5.2, §7.2        | High: no proof is ever accepted until a backend ships                             | Documented refusal; backend integration is Future Work F11                                                                                                                                                                                                                                                                             |
| `envelope.source_peer` is the correct Ed25519 public key of the signer               | §2.3              | High: wrong key accepts/rejects PCE signatures                                    | Verifier resolves the algorithm from its own registry; key resolution/rotation follows RFC-0009                                                                                                                                                                                                                                        |
| `envelope.source_peer` is authorized for the mission                                 | §2.3, §5.2        | High: any key can sign a PCE for any mission id                                   | `verify_pce` proves possession of the named key only; the admission layer MUST check authorization through RFC-0009 identity and mission membership before admitting (§5.2)                                                                                                                                                            |
| Verifying nodes share one eviction epoch and evict `VerifierRegistry` entries        | §5.2, §5.4, §10   | High: an expired verification key stays usable or nodes diverge on registry state | `verify_pce` does not consult `expires_at`; the caller MUST call `evict_expired(current_epoch)` with the shared admission epoch and the post-eviction registry is the consensus input (§5.2, §5.4)                                                                                                                                     |
| The admission layer performs replay detection for `envelope_id`                      | §5.2, §9          | High: a valid PCE is replayable within `max_proof_age`                            | `verify_pce` is stateless; replay detection is delegated to the RFC-0850 §11.2 replay cache keyed by `envelope_id`; `max_proof_age` is only a freshness bound (§5.2)                                                                                                                                                                   |
| No consensus caller admits an `AggregatedProof` until an encoding and path ship      | §7.1, §7.3        | High: a bare unauthenticated aggregate has no sender, mission or network binding  | `AggregatedProof` carries no signature and has no canonical encoding; a future caller MUST both verify the enclosing PCE with `verify_pce` and run `verify_aggregated` on the decoded aggregate (§7.1, §7.3)                                                                                                                           |
| `verify_pce` does not itself verify `envelope.signature`                             | §2.3, §5.2, §9    | High: a PCE could carry an envelope whose RFC-0850 signature was not checked      | A receiver that relies on the embedded DOT envelope's own signature MUST verify it under RFC-0850 in addition to calling `verify_pce`; altering `envelope.signature` invalidates the PCE signature                                                                                                                                     |
| `VerifierRegistry` entries carry the intended `verification_key` for a system        | §5.2, §10         | High: a wrong key rejects valid proofs or accepts forged ones                     | Key provisioning is an explicit registry write with `registered_at`/`expires_at`; rotation is out of scope of this RFC                                                                                                                                                                                                                 |
| `MissionProofPolicy` is authored by the mission authority and is current             | §8.1              | High: too-permissive mission policy admits a disallowed system                    | Policy is a mission-level input (RFC-0855); `check` evaluates every field; a policy with an empty allow-list rejects all systems                                                                                                                                                                                                       |
| Logical timestamps are monotonic and shared across verifying nodes                   | §8.1              | Medium: divergent age evaluation                                                  | Uses `envelope.logical_timestamp` and a caller-supplied logical `current_timestamp`, never wall-clock                                                                                                                                                                                                                                  |
| `octo-determin` DCS length limit is 1 MiB and both encoder/decoder enforce it        | §2.2              | Medium: oversized records rejected or framed differently                          | `MAX_PROOF_BLOB_SIZE = 1_048_576` is one constant; decoder rejects oversize; tests assert the 455/487-byte framing                                                                                                                                                                                                                     |
| BLAKE3 and Ed25519 are collision-resistant and deterministic                         | §2.1, §2.3        | Critical: commitment/signature forgeable                                          | Protocol-level assumption shared with RFC-0850/0853; no mitigation inside PCE                                                                                                                                                                                                                                                          |
| No consensus path calls `verify_pce` yet                                             | §5.4, §9          | High: a caller could implement a different admission rule                         | Stated as an integrator requirement; admission hook is Future Work F9; this RFC claims no shipped enforcement point                                                                                                                                                                                                                    |
| Relays forwarding opaque PCE bytes do not alter them                                 | Compatibility     | Low: altered bytes fail commitment/signature at the receiver                      | `proof_commitment` and `proof_signature` cover the proof fields; the receiver re-verifies                                                                                                                                                                                                                                              |
| Merkle depth for public inputs is bounded by the number of caller-supplied leaves    | §2.1, §5.2        | Medium: unbounded caller input can cost work                                      | Callers bound `public_inputs`; the PCE Merkle function is deterministic (RFC 6962 split, depth O(log n)); no consensus caller is shipped yet                                                                                                                                                                                           |
| The tree is pre-production; no stored DID, envelope or proof depends on the v1 shape | Compatibility     | Low: an external implementation of the old 7-field record would not interoperate  | Clean break deletes the old shape; no compatibility window is owed or specified                                                                                                                                                                                                                                                        |
| `MissionProofPolicy::network_id` equals the receiving network                        | §5.2, §8.1        | High: a PCE minted for another network is accepted on this one                    | Policy is caller-supplied and evaluated at step 3 (`PolicyRejected` on mismatch); the binding leaf commits `envelope.network_id` but does not compare it to the verifier's network (§2.1)                                                                                                                                              |
| The attachment caller passes the target intent's `intent_id` and `intent_type`       | §6.2              | High: an attachment built for another intent is accepted                          | `validate_for_intent`/`verify` reject an attachment whose claimed `intent_id` differs from the caller's expected id (`IntentMismatch`) and enforce the intent-type mapping (unknown types refused). Not authentication: a rebuilt attachment claiming the target id passes; the unkeyed checksum does not cover `public_inputs` (§6.2) |

## Security Considerations

### Consensus Attacks

| Attack                        | Impact   | Mitigation                                                                                                                                                                                                                             |
| ----------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Proof forgery                 | Critical | Proof system cryptographic guarantees (not wired in this crate)                                                                                                                                                                        |
| Verification bypass           | Critical | `verify_pce` and `verify_aggregated` are the only non-test pipeline functions returning `VerificationResult` and both refuse until a backend is wired; no consensus caller shipped (§5.4)                                              |
| Consensus boundary violation  | Critical | Class A pipeline and fixed consensus input list (§5.3, §5.4)                                                                                                                                                                           |
| Public input manipulation     | High     | Binding leaf inside `public_input_root` (§2.1) and signed preimage (§2.3)                                                                                                                                                              |
| Envelope substitution         | High     | A third party cannot change an envelope field without changing the root and breaking `proof_signature`; re-signing requires the `envelope.source_peer` key (§2.1, §2.3)                                                                |
| Cross-mission replay          | Medium   | `mission_id` is in the hashed envelope and signing preimage; policy requires mission match (§8.1); a sender holding `source_peer` can re-sign, so mission membership is an admission-layer check (§5.2)                                |
| Cross-network replay          | Medium   | `MissionProofPolicy::network_id` refuses a mismatched `envelope.network_id` with `PolicyRejected` at §5.2 step 3 (after the mission check); the binding leaf commits `network_id`, so a third party needs a new signature (§2.1, §8.1) |
| Sender not authorized         | High     | Out-of-band caller check via RFC-0009 identity and mission membership; `verify_pce` proves possession of `envelope.source_peer` only (§5.2)                                                                                            |
| Proof replay on same envelope | Medium   | Admission-layer RFC-0850 §11.2 replay cache keyed by `envelope_id`; `verify_pce` is stateless and `max_proof_age` is a freshness bound only (§5.2)                                                                                     |

### Economic Exploits

| Attack                      | Impact | Mitigation                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| --------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Proof spam                  | Medium | No PCE-specific admission fee or rate limit is shipped (Future Work F10); envelope and proof-size bounds limit work per record                                                                                                                                                                                                                                                                                                                   |
| Verification DoS            | Medium | `MAX_PROOF_BLOB_SIZE = 1 MiB`, `MAX_AGGREGATION_PROOFS = 1024`, fixed-field parsing; no wall-clock rejection (§Performance Targets)                                                                                                                                                                                                                                                                                                              |
| Proof reuse without binding | Low    | `binding_leaf` and `proof_signature` cover the full envelope and proof fields, so a third party cannot transplant to another envelope or network without the `source_peer` key, and `MissionProofPolicy` refuses another network, mission or disallowed system (§8.1). The proof itself is verified over `public_inputs` only, so a sender holding the key can reuse a proof over unchanged `public_inputs` on a re-signed envelope (§2.1, §5.2) |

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
| Envelope / network substitution  | High     | Full 282-byte envelope wire form is hashed into the binding leaf (a change invalidates the root and signature unless re-signed by `source_peer`) and `MissionProofPolicy::network_id` refuses another network; the backend proof is verified over `public_inputs` only (§2.1)                                                                                                     | `test_verify_pce_binding_leaf_prevents_root_substitution`, `test_pce_binding_leaf_depends_on_fields_and_parent_presence`, `test_verify_pce_rejects_cross_network_replay_with_recomputed_root`                                                                             |
| Intent attachment substitution   | High     | Unkeyed domain-separated checksum detects accidental field edits; `validate_for_intent`/`verify` reject an attachment whose claimed `intent_id` differs from the caller's expected id (`IntentMismatch`) and enforce the intent-type mapping fail-closed. Not authentication: a rebuilt attachment claiming the target id passes, and `VerifyFn` receives no intent fields (§6.2) | `test_attachment_validate_for_intent_rejects_transplant_with_recomputed_commitment`, `test_attachment_validate_for_intent_reports_intent_mismatch_first`, `test_attachment_commitment_concrete_vector`, `test_attachment_validate_for_intent_rejects_unknown_intent_type` |
| Unauthenticated aggregate        | High     | `AggregatedProof` carries no signature and no canonical encoding or admission path is shipped; a future caller MUST both verify the enclosing PCE with `verify_pce` and run `verify_aggregated`                                                                                                                                                                                   | `test_aggregated_root_rejects_public_inputs_domain`, `test_verify_aggregated_refuses_without_backend`                                                                                                                                                                     |
| Merkle second-preimage ambiguity | High     | RFC 6962 split without odd-leaf duplication and per-domain leaf tags                                                                                                                                                                                                                                                                                                              | `test_merkle_root_odd_leaf_is_not_duplicated`, `test_merkle_root_domains_are_separated`                                                                                                                                                                                   |
| PCE signature tampering          | High     | Ed25519 over domain-separated preimage covering envelope and proof fields                                                                                                                                                                                                                                                                                                         | `test_verify_pce_rejects_bad_signature`, `test_verify_pce_signature_covers_proof_system_and_mission`                                                                                                                                                                      |
| Oversized PCE / aggregation      | Medium   | 1 MiB blob bound and 1024-proof aggregation bound                                                                                                                                                                                                                                                                                                                                 | `test_pce_new_rejects_empty_and_oversized_blob`, `test_aggregate_count_bound`                                                                                                                                                                                             |

## Adversary Analysis

| Decision                                                | Who benefits from breaking it                                            | Cost to attacker                                                                                                                                    | Gain if successful                                                   | Defense and cost to legitimate operation                                                                                                                                                                      | Residual risk                                                                                                                                                                                                  |
| ------------------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PCE signature over envelope + proof fields (§2.3)       | Relay or sender attempting swap/detach                                   | Must forge Ed25519 or control `source_peer` key                                                                                                     | False attestation or proof transplant                                | Domain-separated preimage covers full envelope and proof fields; one Ed25519 verify per PCE; negligible cost                                                                                                  | Key compromise until identity rotation (RFC-0009)                                                                                                                                                              |
| Binding leaf inside the public input root (§2.1)        | Sender or key holder attempting to reuse a proof on a different envelope | Must control `envelope.source_peer` (or forge Ed25519) to recompute the leaf, root and signature; the backend proof itself is not bound to the leaf | Re-attach the same proof to a re-signed envelope, network or mission | Merkle leaf hashes the full 282-byte envelope wire form plus system, model and parent; one extra hash; negligible cost. Proof-level envelope binding is not established (forward-engineering, §Compatibility) | A sender holding `source_peer` can reuse a proof with unchanged `public_inputs` on a re-signed envelope; cross-party replay is bounded by the admission-layer mission-membership check (§5.2) and replay cache |
| Deterministic refusal order and input list (§5.2, §5.4) | Node seeking a divergent verdict                                         | Cannot change inputs without failing signature/policy/commitment checks                                                                             | Consensus split                                                      | Single ordered pipeline; all inputs fixed; negligible cost                                                                                                                                                    | None for identical inputs                                                                                                                                                                                      |
| Mission policy evaluation in `verify_pce` (§8.1)        | Mission participant seeking a weaker proof                               | Must be authorized to edit mission policy                                                                                                           | Use a disallowed proof system                                        | `MissionProofPolicy::check` evaluates every field before the input-root check; one vector lookup                                                                                                              | Compromised mission policy authority                                                                                                                                                                           |
| Immediate refusal at the unwired verifier step (§5.2)   | Caller seeking an unverifiable "valid" proof                             | None if `NoVerifierWired` is treated as refusal                                                                                                     | False acceptance of arbitrary bytes                                  | No `VerificationResult` is produced without a wired backend; fail-closed error                                                                                                                                | Integrator ignoring `Err` (caller MUST treat error as refusal)                                                                                                                                                 |
| Bounded blob and aggregation sizes (§2.2, §7.2)         | Spammer seeking a DoS on verify                                          | Must pay to craft up to 1 MiB blobs; parsing work per record is fixed                                                                               | Resource exhaustion                                                  | Deterministic size/count bounds; O(n) field parsing; no wall-clock rule                                                                                                                                       | Sustained bandwidth/CPU spam outside consensus, pending F10                                                                                                                                                    |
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
  and re-exports the canonical `ProofCarryingEnvelope` defined here; DPS
  defines no proof-system backend trait.
- Proof system identifiers and execution models align with RFC-0854's enums;
  `dps::suite` re-exports the types owned by `dot/pce/proof_type.rs`.
- The shipped `verify_pce` returns `PceError::NoVerifierWired` at its verifier
  step until a backend is wired (see §5.2).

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
MAX_PROOF_BLOB_SIZE = 1_048_576
MAX_AGGREGATION_PROOFS = 1024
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
(backend integration) are not shipped.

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
is not shipped because the PCE record carries no proof type.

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

| File                                            | Change                                                                        |
| ----------------------------------------------- | ----------------------------------------------------------------------------- |
| `crates/octo-network/src/dot/pce/mod.rs`        | PCE module root, constants (`MAX_PROOF_BLOB_SIZE`, `MAX_AGGREGATION_PROOFS`)  |
| `crates/octo-network/src/dot/pce/envelope.rs`   | Canonical `ProofCarryingEnvelope`, DCS layout, binding leaf, signing preimage |
| `crates/octo-network/src/dot/pce/proof_type.rs` | `ProofType`, `ProofTypeValue`, proof system / circuit model / result enums    |
| `crates/octo-network/src/dot/pce/registry.rs`   | `VerifierRegistry` keyed by `proof_system_id`                                 |
| `crates/octo-network/src/dot/pce/attachment.rs` | Proof type registry and intent attachment protocol                            |
| `crates/octo-network/src/dot/pce/error.rs`      | `PceError` variants                                                           |
| `crates/octo-network/src/dot/pce/verify.rs`     | Deterministic verification pipeline and PCE-local domain-tagged Merkle roots  |
| `crates/octo-network/src/dot/pce/aggregate.rs`  | Aggregation record, structural verifier and refusal path                      |
| `crates/octo-network/src/dot/pce/policy.rs`     | Mission proof policy evaluation                                               |

## Future Work

- F1: Proof-of-Inference integration (RFC-0630) — AI model execution proofs
- F2: Proof-of-Dataset integration (RFC-0631) — training data integrity
- F3: Proof-of-Relay integration (RFC-0860) — gateway behavior proofs
- F4: Proof compression for low-bandwidth carriers (LoRa, Bluetooth)
- F5: GPU-accelerated verification for high-throughput gateways
- F6: Cross-chain proof bridges (Ethereum, NEAR, Solana)
- F7: Proof privacy extensions (encrypted proofs for stealth missions)
- F8: Proof delegation (offload proving to specialized hardware nodes)
- F9: DOM admission hook: verify a `ProofSubmission` DGP payload with `verify_pce` before mempool admission (see §9)
- F10: PCE-specific admission fee and rate limit (see Security Considerations)
- F11: Wire a real proof-system backend (STWO at `crates/zk-vendor/stwo-sys`) behind `verify_pce` and `verify_aggregated`
- F12: Proof-type routing and a capability registry (`ProofMetadata`, `ProofSystemCapabilities`)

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

**Version:** 2.0.4
**Submission Date:** 2026-05-25
**Last Updated:** 2026-12-24
**Changes:** Round 5 fixes: binding leaf documented as signed into `public_input_root` but not a proof input, intent-attachment comparison documented as claimed-id checking rather than authentication, `IntentMismatch` precedence and the full intent-type mapping pinned by tests, mission-first policy order and shared admission epoch wording corrected, RFC-0854 VK and migration rows marked planned, `common::merkle` caller list, aggregate doc and architecture dependency matrix corrected.
