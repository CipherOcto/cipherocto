---
title: "RFC-0854: Deterministic Proof Substrate (DPS)"
status: Accepted
version: 1.1.14
created: 2026-05-25
updated: 2026-12-26
authors:
  - CipherOcto Core Team
related:
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0104 (Numeric): Deterministic Floating Point
  - RFC-0105 (Numeric): Deterministic Quant Arithmetic
  - RFC-0650 (Proof Systems): Proof Aggregation Protocol
---

# RFC-0854: Deterministic Proof Substrate (DPS)

## Status

Accepted (v1.1.14)

Ratified v1.1.8 (2026-12-22) after the adversarial review rounds of 2026-12-20
closed the substantive findings; the residual items were LOW/Meta citation and
wording corrections recorded in the 2026-12-20 fix records. The v1.1.9 amendment
(2026-12-23) aligns §4 and the PCE test vectors with RFC-0859:
`ProofCarryingEnvelope` gains `proof_signature` and is defined once in
`dot::pce::envelope` (re-exported by `dps::envelope`), and `verify_pce` takes
the mission policy, logical timestamp, sender algorithm and verifier registry.
The v1.1.13 amendment (2026-12-25) applies the RFC-0854p-a §13 supersession to
§7/§8 and aligns §Test Vectors, §Security and §Forward Compatibility with it.
The v1.1.14 amendment (2026-12-26) applies RFC-0854p-b §11's acceptance edit to
§8, qualifying the VK signing-key derivation to a single-key authority.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

The Deterministic Proof Substrate (DPS) defines the proof-suite identification, proof-carrying envelope, verifier-registry, recursive-aggregation and witness shapes that overlay proof attachments share. Proof-system identifiers are extensible (STWO/STARK, RiscZero, SP1, Winterfell, Halo2, Groth16, PLONK, Cairo), but **no proof-system backend or backend trait lives in DPS**: the real STWO verifier is at `crates/zk-vendor/stwo-sys`, and the proof-carrying-envelope verification pipeline refuses at its verifier step until one is wired (RFC-0859 §5).

The key design principle: **Consensus depends ONLY on deterministic proof verification semantics — NEVER on prover implementation details.**

DPS provides:

- Proof-suite identification (`ProofSystemId`, `ProofSuiteId`, `ProofSuite`)
- Deterministic proof-carrying envelopes (`ProofCarryingEnvelope`)
- Verifier registry (`VerifierRegistry`, `VerifierEntry`)
- Recursive proof aggregation (`RecursiveAggregator`, `AggregatedProof`)
- Deterministic witness shapes (`Witness`, `WitnessInput`)
- Deterministic verification boundaries
- Mission-scoped verifier selection
- Cryptographic agility for proof systems through extensible suite identifiers

DPS is the "libp2p for ZK proofs" within CipherOcto — a universal proof substrate.

## Dependencies

**Requires:**

- RFC-0853 (Networking): OCrypt — cryptographic primitives
- RFC-0850 (Networking): DOT — envelope format
- RFC-0126 (Numeric): Deterministic Serialization
- RFC-0104 (Numeric): Deterministic Floating Point
- RFC-0105 (Numeric): Deterministic Quant Arithmetic

**Optional:**

- RFC-0650 (Proof Systems): Proof Aggregation Protocol — recursive aggregation

## Design Goals

| Goal                           | Target                 | Metric                                  |
| ------------------------------ | ---------------------- | --------------------------------------- |
| G1: Backend Agnostic           | 5+ proof systems       | STARK, PLONK, Halo2, RISC0, zkVM        |
| G2: Deterministic Verification | 100% identical results | Cross-implementation consistency        |
| G3: Recursive Aggregation      | 1000:1 compression     | Proofs per aggregated proof             |
| G4: Verification Speed         | <10ms per proof        | Single proof verification               |
| G5: Proof Compactness          | <10KB per proof        | Serialized proof size                   |
| G6: Cryptographic Agility      | Algorithm migration    | Backend swap without protocol change    |
| G7: Mission Scoping            | Per-mission verifier   | Different proofs for different missions |

## Motivation

### CAN WE? — Feasibility Research

CipherOcto's architecture already assumes:

- Deterministic execution (Class A/B per RFC-0008)
- Merkle-heavy state
- Replay-safe envelopes
- Hash-oriented pipelines
- Massive distributed computation
- Parallel proving

STARK systems (especially StarkWare STWO) are highly aligned:

| CipherOcto Property             | STARK Compatibility |
| ------------------------------- | ------------------- |
| Deterministic execution         | Excellent           |
| Merkle-heavy state              | Native              |
| Replay-safe proofs              | Native              |
| Hash-oriented pipelines         | Native              |
| Massive distributed computation | Excellent           |
| Parallel proving                | Excellent           |
| AI/vector computation           | Very promising      |

However, binding to one proving system is strategically dangerous. DPS provides the abstraction layer.

### WHY? — Why This Matters

Without DPS:

- CipherOcto is locked to one proving system
- Future proof system advances require protocol changes
- Different missions cannot use different proof systems
- Recursive aggregation requires tight coupling
- Post-quantum migration is impossible without protocol rewrite

## Specification

### 1. Deterministic Proof Interface (DPI)

DPS does not define a proof-system backend trait. The proof-system abstraction that earlier drafts named `DeterministicProofSystem` was removed together with its STARK and PLONK stubs, because the stubs answered "valid" for arbitrary proof bytes and the tree already carries a real STWO verifier at `crates/zk-vendor/stwo-sys`. A real backend belongs on that existing STWO path, not on a resurrected trait.

The shipped interface includes the following types:

- `ProofSystemId`, `ProofSuiteId` and `ProofSuite` — §3
- `ProofExecutionClass` and `ProofCircuitModel` — §2
- `ProofCarryingEnvelope` — §4
- `Witness` and `WitnessInput` — §6
- `VerifierRegistry` and `VerifierEntry` — §7
- `AggregationMethod`, `AggregationRole`, `AggregatedProof`, `RecursiveAggregator` and `AggregationRegistry` — §9
- `DpsError` — the error type shared by those modules

**DpsError Enum:**

```rust
enum DpsError {
    InvalidSignature { proof_system: u16 },
    CommitmentMismatch { expected: [u8; 32], actual: [u8; 32] },
    UnsupportedSystem { system_id: u16 },
    MalformedProof { reason: &'static str },
    InputMismatch,
    AggregationError { reason: &'static str },
    WitnessGenerationFailed { reason: &'static str },
    VerificationTimeout { elapsed_ms: u64, limit_ms: u64 },
    RegistryEntryNotFound { system_id: u16 },
    InvalidCircuitModel { expected: &'static str, actual: &'static str },
    TraceMismatch { expected: [u8; 32], actual: [u8; 32] },
    ProofGenerationFailed { reason: &'static str },
    VerificationFailed { reason: &'static str },
    InvalidVerificationKey { reason: &'static str },
    ConsensusBoundaryViolation { reason: &'static str },
    UnsupportedBackend { system_id: u16 },
}
```

### 2. Proof Execution Models

```rust
/// RFC-0008 execution class mapping for proof operations
enum ProofExecutionClass {
    /// Class A: Protocol Deterministic — consensus-critical
    /// Proof verification MUST be deterministic across all implementations
    ClassA = 0x0001,
    /// Class B: Deterministic Off-Chain — deterministic but not consensus-ordered
    /// Proof generation with deterministic witness (DQA/DFP inputs)
    ClassB = 0x0002,
    /// Class C: Probabilistic — non-deterministic
    /// Proof generation with OS randomness, hardware acceleration
    ClassC = 0x0003,
}

/// Backend execution model (circuit type)
enum ProofCircuitModel {
    AIR = 0x0001,        // Algebraic Intermediate Representation (STARKs)
    R1CS = 0x0002,       // Rank-1 Constraint Systems (SNARKs)
    PLONKISH = 0x0003,   // PLONK-style circuits
    ZkVm = 0x0004,       // Zero-knowledge virtual machine
    Recursive = 0x0005,  // Recursive composition
}

/// RFC-0008 execution class mapping for DPS operations
/// | DPS Operation                | Class | Rationale |
/// |------------------------------|-------|-----------|
/// | Proof verification           | A     | Consensus-critical — must be identical |
/// | Proof commitment computation | A     | Consensus-critical — Merkle inclusion |
/// | Public input canonicalization| A     | Consensus-critical — serialization |
/// | Proof generation (DQA witness)| B    | Deterministic witness, off-chain |
/// | Proof generation (OS random) | C     | Non-deterministic randomness |
/// | Witness generation (DQA/DFP) | B     | Deterministic numeric computation |
/// | Backend selection            | B     | Mission-configured, not consensus-ordered |
/// | Recursive aggregation        | B     | Deterministic given child proofs |
/// | Proof serialization          | A     | Must be canonical (RFC-0126) |
```

### 3. Proof Suite Identification

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ProofSuiteId {
    proof_system: u16,      // ProofSystemId (0x0001-0x0008, see registry below)
    field_id: u16,          // Field identifier (see registry below)
    hash_id: u16,           // Hash function used in proof (see CryptoSuiteId)
    recursion_scheme: u16,  // Recursion strategy (see registry below)
}

struct ProofSuite {
    system_id: ProofSystemId,               // Unique backend identifier
    circuit_model: ProofCircuitModel,       // Circuit model supported
    execution_class: ProofExecutionClass,   // Execution class for this proof type
    max_verification_latency_ms: u64,       // Maximum verification latency
    aggregation_support: u8,                // AGG_NONE/AGG_RECURSIVE/AGG_PLONK_COMPOSE/AGG_STARK_FRI bitmask
}
```

**Proof System Registry (aligned with RFC-0859 ProofSystemId):**

| ID     | Backend      | Notes                                       |
| ------ | ------------ | ------------------------------------------- |
| 0x0001 | STWO (STARK) | Transparent, no trusted setup, Cairo traces |
| 0x0002 | RiscZero     | RISC-V zkVM, STARK-based                    |
| 0x0003 | SP1          | RISC-V zkVM, PLONK-based                    |
| 0x0004 | Winterfell   | STARK backend, Rust-native                  |
| 0x0005 | Halo2        | No trusted setup, recursive composition     |
| 0x0006 | Groth16      | Succinct SNARK, trusted setup               |
| 0x0007 | PLONK        | Succinct proofs, universal setup            |
| 0x0008 | Cairo        | STARK-based, Cairo traces                   |

**Recursion Scheme Registry:**

| ID     | Scheme       | Notes                       |
| ------ | ------------ | --------------------------- |
| 0x0000 | None         | No recursion                |
| 0x0001 | Binary tree  | RFC-0650 binary aggregation |
| 0x0002 | Accumulation | Halo2 accumulation scheme   |
| 0x0003 | Folding      | Nova/Nova-style folding     |

**Field ID Registry:**

| ID     | Field      | Notes                  |
| ------ | ---------- | ---------------------- |
| 0x0001 | BN254      | Ethereum-compatible    |
| 0x0002 | BLS12-381  | Standard pairing curve |
| 0x0003 | Goldilocks | STWO-native, 64-bit    |

**Proof System Registration:** New proof systems are registered by assigning a new `proof_system` ID (0x0009-0xFFFF). No proof-system backend lives in `crates/octo-network/src/dps/`: the identifiers in the registry above are the allocation set. The real STWO verifier is at `crates/zk-vendor/stwo-sys`, and the proof-carrying-envelope pipeline refuses at its verifier step until a verifier is wired behind it (RFC-0859 §5).

### 4. Proof-Carrying Envelopes (RFC-0859 integration)

```rust
struct ProofCarryingEnvelope {
    envelope: DeterministicEnvelope,    // RFC-0850
    proof_system_id: u16,               // ProofSystemId enum
    proof_commitment: [u8; 32],         // BLAKE3-256(proof_blob)
    public_input_root: [u8; 32],        // Merkle root of [binding_leaf] || public_inputs
    proof_blob: Vec<u8>,                // Serialized proof (RFC-0126)
    execution_model: u16,               // ProofCircuitModel enum
    parent_proof_commitment: Option<[u8; 32]>,  // For recursive aggregation (Section 9)
    proof_signature: [u8; 64],          // Ed25519 over the RFC-0859 §2.3 preimage
}
```

The canonical Rust definition, DCS wire layout, binding-leaf and signing
preimage live in RFC-0859 §2; `crates/octo-network/src/dps/envelope.rs`
re-exports `crate::dot::pce::envelope::ProofCarryingEnvelope`.

**Construction algorithm:**

1. Serialize proof via RFC-0126 DCS → `proof_blob`
2. Compute `proof_commitment = BLAKE3-256(proof_blob)`
3. Compute `public_input_root = Merkle([binding_leaf] || public_inputs)` (RFC-0859 §2.1)
4. Set `execution_model` to the `ProofCircuitModel` variant for this backend
5. For recursive aggregation: set `parent_proof_commitment` to the parent's `proof_commitment`
6. Sign the PCE signing preimage with `envelope.source_peer`'s Ed25519 key (RFC-0859 §2.3)

**Verification flow (RFC-0859 §5.2):**

1. Validate structure: proof system, circuit model, blob bound, non-empty blob, non-zero root, commitment, parent invariant
2. Verify the PCE signature over the RFC-0859 §2.3 preimage
3. Evaluate the mission policy (network id, mission id, allowed systems, aggregation requirement, age)
4. Verify `public_input_root = Merkle([binding_leaf] || public_inputs)`
5. Look up the verification key in `crate::dot::pce::registry::VerifierRegistry` (RFC-0859 §10) by `proof_system_id` and perform backend verification — the shipped pipeline has no verifier wired, so `verify_pce` returns `PceError::NoVerifierWired` at this step (RFC-0859 §5)

This enables: verifiable AI inference, mission correctness proofs, validator proofs, distributed execution attestations, privacy-preserving coordination.

### 5. Canonical Proof Boundary

**Consensus MUST NEVER depend on:** prover runtime, hardware acceleration, proving time, measured verification latency or node hardware speed, memory layout, parallel execution order, witness generation order, proof blob byte equality.

**Consensus MAY depend ONLY on:** the RFC-0859 §5.4 canonical proof boundary inputs, which are the single enumeration and cover every caller-supplied input to `verify_pce` plus the shared eviction epoch that produces `verifier_registry_state`.

### 6. Deterministic Witness Model

Small numeric divergence (`0.30000000001` vs `0.29999999998`) can completely invalidates proofs. CipherOcto's deterministic numeric stack (RFC-0104 DFP, RFC-0105 DQA) becomes a ZK-safe arithmetic substrate for witness generation.

**DQA properties and AIR benefits:**

| DQA Property           | AIR Benefit               |
| ---------------------- | ------------------------- |
| Integer core           | Native field arithmetic   |
| Fixed scale            | Constraint simplification |
| Canonicalization       | Stable witness generation |
| Deterministic rounding | Reproducible traces       |
| Bounded ranges         | Lower proving cost        |

**Witness trait:**

```rust
trait Witness: Send + Sync {
    /// Serialize the witness to canonical bytes.
    fn to_canonical_bytes(&self) -> Vec<u8>;

    /// Validate witness consistency before proving.
    fn validate(&self) -> Result<(), DpsError>;
}

struct WitnessInput {
    pub input_id: [u8; 32],
    pub private_inputs: Vec<u8>,
    pub public_inputs: Vec<u8>,
    pub version: u32,
}
```

`WitnessInput` serializes `input_id`, length-prefixed `private_inputs`, length-prefixed `public_inputs` and `version` in that order; its `validate` method refuses empty private or public inputs with `DpsError::WitnessGenerationFailed`. **Witness generation MUST use RFC-0105 DQA arithmetic for all numeric operations, MUST use RFC-0104 DFP for any floating-point conversion, and MUST produce identical witnesses given identical inputs across all implementations.**

**DQA/DFP → Witness integration:**

```text
1. Input values are represented as DQA fixed-point integers (RFC-0105)
2. Floating-point inputs are converted via DFP canonicalization (RFC-0104)
3. All arithmetic uses DQA's integer core (no floating-point in witness generation)
4. Field element conversion: DQA integer → mod field_prime (deterministic)
5. Witness is serialized via RFC-0126 DCS before passing to prover
```

### 7. Mission-Scoped Verifiers

Different missions MAY require different proof systems:

| Mission Type          | Proof System    |
| --------------------- | --------------- |
| AI inference          | STARK           |
| Financial privacy     | PLONK           |
| Embedded edge devices | zkVM            |
| Massive aggregation   | Recursive STARK |
| Browser verification  | SNARK           |

CipherOcto supports all under one deterministic substrate.

**Verifier Registry:**

```rust
struct VerifierRegistry {
    entries: BTreeMap<[u8; 32], VerifierEntry>,  // BTreeMap for deterministic iteration
}

struct VerifierEntry {
    suite_id: ProofSuiteId,
    proof_suite: ProofSuite,
    verification_key: Vec<u8>,
    registered_at: u64,
    expires_at: Option<u64>,
}
```

`crate::dps::verifier::VerifierRegistry` keys entries by
`ProofSuiteId::to_hash()` for DPS suite metadata. It is distinct from the PCE
verification-key registry `crate::dot::pce::registry::VerifierRegistry`
(RFC-0859 §10), which is keyed by `proof_system_id` and is the source of
`verification_key` in the §4 verification flow.

**Mission Proof Requirement:**

```rust
struct MissionProofRequirement {
    mission_id: [u8; 32],
    required_backend: u16,       // ProofSystemId
    fallback_backends: Vec<u16>, // Ordered fallback list
}
```

**Backend Capability Advertisement:** RFC-0851 §5 owns the GDP capability bitmask (`AIExecution=0x0100` … `MissionCoordinator=0x0800`); no per-proof-system bit is allocated. Verification-key advertisement is the signed `VkManifest` of RFC-0854p-a.

**CryptoSuiteId Reference:** The `hash_id` field in `ProofSuiteId` uses values from `CryptoSuiteId` defined in RFC-0853 §1.1 (e.g., 0x0001=SHA-256, 0x0002=BLAKE3-256).

### 8. Verification Key Management

**VK Generation:** A verifier backend generates its VKs during setup: STARK verifiers derive VKs transparently from the circuit description, while SNARK/PLONK verifiers require a trusted setup ceremony. No verifier backend is wired in DPS today; the STWO verifier lives at `crates/zk-vendor/stwo-sys`.

**VK Distribution:** Verification keys are distributed as the signed `VkManifest` of RFC-0854p-a (§3, §8), carried over DGP as `GossipObjectType::VkManifest = 0x0009`. The manifest commits its records in the `vk_root` Merkle commitment (RFC-0854p-a §4), not under `capabilities_root`; Active records are selected from that set at `current_epoch` (RFC-0854p-a §8). `resolve_vk_manifest` (RFC-0854p-a §8) builds the `VerifierRegistry` entries keyed by `proof_system_id` (RFC-0859 §10); `verify_pce` itself does not enforce the VK lifecycle.

**VK Rotation and Revocation:** VKs rotate by publishing a successor `VkManifest` whose active-record epochs do not overlap (RFC-0854p-a §6); there is no dual-verification window. Revocation is the signed `status = 0x01` record in the manifest (RFC-0854p-a §7), carried in the same manifest gossip object (RFC-0854p-a §8).

**VK Relationship to OCrypt:** For a single-key authority, the VK signing key is derived from the mission root key by RFC-0854p-a §5: `HKDF-BLAKE3(salt = "cipherocto/dps/vk/sign/v1", ikm = mission_root_key, info = mission_id, length = 32)`; a multi-key authority's keys are independently generated and creator-authorized per RFC-0854p-b §2 and §5. The derivation is implemented in `crates/octo-network/src/dot/pce/vk.rs`.

### 9. Recursive Aggregation

DPS integrates with RFC-0650 (Proof Aggregation Protocol) for recursive proof compression.

**Shipped aggregation types:**

```rust
#[repr(u16)]
enum AggregationMethod {
    BinaryTree = 0x0001,
    Accumulation = 0x0002,
    Folding = 0x0003,
}

#[repr(u16)]
enum AggregationRole {
    Worker = 0x0001,
    Collector = 0x0002,
    Aggregator = 0x0003,
    Verifier = 0x0004,
}

struct AggregatedProof {
    aggregation_system: ProofSystemId,
    method: AggregationMethod,
    proof_count: u32,
    aggregation_root: [u8; 32],              // Merkle root of constituent proof commitments
    aggregated_blob: Vec<u8>,
    aggregated_public_input_root: [u8; 32],
    depth: u32,                              // 0 = leaf proofs
}

struct RecursiveAggregator {
    leaves: Vec<[u8; 32]>,                   // constituent proof commitments
    aggregation_system: ProofSystemId,
    method: AggregationMethod,
    max_depth: u32,                          // default DEFAULT_MAX_AGGREGATION_DEPTH = 10
}
```

`AggregatedProof::verify(expected_blob_commitment)` checks the BLAKE3-256 commitment over `aggregated_blob`, and `compute_aggregation_commitment(left, right)` is BLAKE3-256 over the two child commitments. This `crate::dps::recursive::AggregatedProof` is the DPS-level tree record; the PCE wire-level aggregated proof consumed by `verify_aggregated` is the `crate::dot::pce::aggregate::AggregatedProof` of RFC-0859 §7.1.

```rust
struct AggregationRegistry {
    seen: BTreeMap<[u8; 32], [u8; 32]>,  // aggregation_root -> first-seen commitment
    max_entries: usize,
}
```

`AggregationRegistry::new(max_entries)` registers aggregations first-seen-wins: `register(aggregation_root, commitment)` returns `Ok(false)` for a duplicate and, at capacity, evicts the smallest key (the first `BTreeMap` key) before inserting; `is_canonical(root)`, `get_commitment(root)`, `len()` and `is_empty()` read the registry.

**RFC-0650 Actor Model:**

| Actor      | Role                              | Token              |
| ---------- | --------------------------------- | ------------------ |
| Worker     | Produces individual proofs        | OCTO-A (compute)   |
| Collector  | Gathers proofs from workers       | OCTO-B (bandwidth) |
| Aggregator | Builds recursive aggregation tree | OCTO-A (compute)   |
| Verifier   | Validates aggregated proofs       | OCTO-N (node ops)  |

**Aggregation Tree (Binary Recursion per RFC-0650):**

```text
Level 0: Individual proofs (per-computation)
  ↓ aggregate
Level 1: Batch proofs (per-gateway per-window)
  ↓ aggregate
Level 2: Regional proofs (per-region per-epoch)
  ↓ aggregate
Level 3: Global proof (per-epoch)
```

Backend verification at any level is O(1) regardless of child count once a backend exists; the structural root recomputation is O(`proof_count`) (RFC-0859 §7.3).

**Double-aggregation resolution (RFC-0650 first-seen-wins):**

If two aggregators produce competing aggregated proofs for the same set of children, the first proof seen by the network wins. This is deterministic because all nodes process the same canonical ordering of proofs.

**RFC-0630 (Proof-of-Inference) integration:**

DPS generalizes RFC-0630's proof model. RFC-0630 defines Proof Structure as `(model_id, input_hash, output_hash, stark_proof)` — this maps to a DPS proof-carrying envelope (§4) whose `public_input_root` commits to `(model_id, input_hash, output_hash)` and whose opaque `proof_blob` carries the STARK proof. RFC-0630's verification modes (full, sampling, optimistic) are mission-scoped policies configured per `ProofSuiteId`.

### 10. Integration with OCrypt

```text
Application / Missions
        ↓
Mission Execution Layer
        ↓
Deterministic Proof Substrate (DPS)
        ↓
Overlay Cryptography (OCrypt)
        ↓
DOT / DGP Networking
```

## Performance Targets

| Metric                        | Target                                          |
| ----------------------------- | ----------------------------------------------- |
| Proof verification (single)   | <10ms                                           |
| Proof generation              | <1s (hardware-dependent)                        |
| Recursive aggregation         | <100ms per level                                |
| Aggregated proof verification | <10ms (backend O(1); structural O(proof_count)) |
| Proof size (STARK)            | <50KB                                           |
| Proof size (aggregated)       | <10KB                                           |

## Security Considerations

| Threat                   | Impact   | Mitigation                                                                                                                                                      |
| ------------------------ | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Invalid proof acceptance | Critical | Deterministic verification                                                                                                                                      |
| Prover side-channel      | Medium   | Proof boundary isolation                                                                                                                                        |
| Witness manipulation     | High     | DQA/DFP deterministic numerics                                                                                                                                  |
| Backend compromise       | High     | Cryptographic agility (swap backend); replacement is the successor `VkManifest` of RFC-0854p-a §6; no backend-migration path is shipped (§8)                    |
| Proof replay             | High     | Freshness bound via logical timestamp + mission_id; replay detection via the RFC-0850 §11.2 replay cache keyed by `envelope_id` (PCE verification is stateless) |
| Malformed proof DoS      | High     | Size limits, sandboxed verification, timeout                                                                                                                    |
| VK compromise            | Critical | Rotation and revocation are the signed manifests of RFC-0854p-a §6/§7; no automatic rotation trigger is shipped (§8)                                            |
| Proof malleability       | Medium   | Proof commitment = BLAKE3-256(canonical_proof_bytes)                                                                                                            |

## Implementation Phases

### Phase 1: Core Types (Months 1-3)

- `ProofSystemId`, `ProofSuiteId`, `ProofSuite` and `DpsError`
- `ProofExecutionClass` and `ProofCircuitModel` enums
- Proof-carrying envelope commitment validation
- Wiring the real STWO verifier (`crates/zk-vendor/stwo-sys`) behind the PCE verification pipeline (RFC-0859 §5)

### Phase 2: Witness Generation and Verifier Registry (Months 3-6)

- `Witness` trait and `WitnessInput` implementation
- DQA/DFP witness integration (RFC-0104/0105)
- Mission-scoped verifier registry
- `DpsError` handling
- Proof system registration mechanism

### Phase 3: Recursive Aggregation (Months 6-9)

- Multi-level aggregation pipeline
- O(1) backend aggregate verification (structural root check O(`proof_count`))
- Regional and global aggregation

### Phase 4: Multi-Verifier and Agility (Months 9-12)

- Verifier wiring on the real STWO path for PLONK, Halo2 and zkVM (not a new DPS backend trait)
- Verifier negotiation protocol
- Post-quantum readiness

## Adversarial Review

| Threat                             | Impact   | Mitigation                                                                                                                      | Verification                                             |
| ---------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| Proof forgery                      | Critical | Deterministic verification with canonical verifier                                                                              | Invalid proof rejection test                             |
| Invalid verifier key               | Critical | Registry write is the trust boundary; key validation and a committed key registry are not shipped (RFC-0859 §10)                | Registry keying test; no key-validation test shipped     |
| Replay of old proofs               | High     | Freshness bound via logical timestamp + mission_id; replay detection via the RFC-0850 §11.2 replay cache keyed by `envelope_id` | Freshness policy test; replay detection test in RFC-0850 |
| Consensus isolation violation      | Critical | Canonical proof boundary — consensus depends only on verification result                                                        | Boundary enforcement test                                |
| Prover DoS                         | Medium   | Rate limiting + economic friction (OCTO-A stake)                                                                                | Rate limit test                                          |
| Recursive aggregation manipulation | High     | Deterministic aggregation order + Merkle commitment                                                                             | Aggregation consistency test                             |
| Backend compromise                 | High     | Planned: cryptographic agility — swap to alternate backend; no migration logic is shipped (§8)                                  | No migration test shipped                                |
| Witness manipulation               | High     | DQA/DFP deterministic witness generation                                                                                        | Witness determinism test                                 |

## Compatibility

### RFC-0843 Integration

DPS extends RFC-0843's consensus layer with proof-carrying capabilities:

- RFC-0843 provides block production and consensus primitives
- DPS adds verifiable proof attachment to consensus artifacts
- Proof verification integrates with RFC-0843's block validation pipeline

### Backend Interoperability

DPS identifies multiple proof systems through `ProofSystemId` and `ProofSuiteId`; it does not define a backend trait:

- STARK (STWO) — the real verifier exists at `crates/zk-vendor/stwo-sys` and is not yet wired behind the PCE verification pipeline
- PLONK, Halo2, RiscZero, SP1, Winterfell, Groth16 and Cairo — allocated identifiers with no verifier wired in the PCE pipeline (RFC-0859 §5)

Proof-system selection is per-mission, allowing different privacy/cost tradeoffs.

### Forward Compatibility

- `ProofSuiteId` is extensible (new backends without protocol changes)
- Proof blobs are opaque to consensus (only verification result matters)
- `ProofCircuitModel` enum supports future circuit types
- Backend migration uses the non-overlapping epoch-bounded rotation of RFC-0854p-a §6/§8; no migration logic is shipped

## Test Vectors

### Proof Generation (STWO/STARK Suite)

```text
Input:
  trace_commitment = BLAKE3-256("test_execution_trace")
  public_inputs = { mission_id: [0x01; 32], result_hash: BLAKE3-256("result") }
  proof_suite = ProofSuiteId { proof_system: 0x0001 (STWO/STARK), field_id: 1, hash_id: 1, recursion_scheme: 0 }

Expected:
  proof_blob = [valid STWO proof bytes]
  proof_commitment = BLAKE3-256(proof_blob)
  verification_result = Ok(Valid) when verified with matching vk (once a verifier is wired)
```

### Proof Verification (Deterministic)

```text
Input:
  public_inputs = { mission_id: [0x01; 32], result_hash: BLAKE3-256("result") }
  proof = [proof from generation vector above]
  vk = [verification key for the STWO suite]

Expected (shipped PCE pipeline — no verifier wired):
  verify_pce(pce, public_inputs, policy, current_timestamp, sender_algorithm, registry)
    == Err(PceError::NoVerifierWired(0x0001))
Once a verifier is wired behind the verifier step:
  verify(vk, public_inputs, proof) == Ok(Valid)
  verify(vk, public_inputs, tampered_proof) == Ok(Invalid)
  verify(wrong_vk, public_inputs, proof) == Ok(Invalid)
```

### Proof-Carrying Envelope Round Trip

```text
Input:
  trace_commitment = [0x02; 32]
  public_inputs = { computation: "2 + 2 = 4" }
  proof_blob = [valid STWO proof bytes]

Execution:
  0. set public_input_root = Merkle([binding_leaf] || public_inputs) (a non-zero root, per §4 step 3)
  1. compute proof_commitment = BLAKE3-256(proof_blob)
  2. ProofCarryingEnvelope::verify_commitment() → true
  3. ProofCarryingEnvelope::validate() → Ok

Both checks MUST produce identical output across all implementations.
```

### Error Path Test Vectors

```text
Input:
  proof_blob = [0x00; 16_777_217]  // one byte over MAX_PROOF_BLOB_SIZE

Expected:
  ProofCarryingEnvelope::new(...) == Err(PceError::ProofBlobTooLarge {
      actual: 16_777_217,
      limit: 16_777_216,
  })
```

```text
Input:
  proof_system_id = 0xFFFF  // unknown proof system
  proof_blob = [] with self-consistent proof_commitment and public_input_root

Expected:
  verify_pce(pce, public_inputs, policy, current_timestamp, sender_algorithm, registry)
    == Err(PceError::UnsupportedSystem(0xFFFF))
```

```text
Input:
  proof_system_id = 0x0001  // supported system
  proof_blob = [] with self-consistent proof_commitment and public_input_root

Expected:
  verify_pce(pce, public_inputs, policy, current_timestamp, sender_algorithm, registry)
    == Err(PceError::MalformedProof("empty proof_blob"))
```

```text
Input:
  input_id = [0x00; 32]
  private_inputs = [0x01]  // non-empty, so the public-inputs check is reached
  public_inputs = []       // empty
  version = 1

Expected:
  WitnessInput::new(input_id, private_inputs, public_inputs).validate()
    == Err(DpsError::WitnessGenerationFailed { reason: "empty public inputs" })
```

## Economic Analysis

### Token Integration

| Activity                 | Token  | Rationale                            |
| ------------------------ | ------ | ------------------------------------ |
| Proof generation compute | OCTO-A | GPU/ASIC-intensive proving workloads |
| Verifier node operation  | OCTO-N | Running verification infrastructure  |
| Proof orchestration      | OCTO-O | Coordinating multi-proof missions    |
| Aggregation rewards      | OCTO-A | Recursive aggregation compute        |

### Proof Economics

Proof generation costs scale with:

- Circuit complexity (constraint count)
- Backend type (STARK vs SNARK vs zkVM)
- Proof size requirements
- Recursion depth

```text
cost = base_cost * constraint_multiplier * backend_premium
```

| Backend      | Relative Cost | Proof Size | Verification Speed |
| ------------ | ------------- | ---------- | ------------------ |
| STWO (STARK) | 1.0x          | ~50KB      | ~5ms               |
| RiscZero     | 1.5x          | ~100KB     | ~10ms              |
| SP1          | 2.0x          | ~50KB      | ~8ms               |
| Winterfell   | 1.2x          | ~60KB      | ~6ms               |
| Halo2        | 3.0x          | ~1KB       | ~3ms               |
| Groth16      | 4.0x          | ~0.5KB     | ~2ms               |
| PLONK        | 2.5x          | ~1KB       | ~3ms               |
| Cairo        | 1.0x          | ~50KB      | ~5ms               |

### Aggregation Economics

Recursive aggregation reduces per-proof verification cost:

```text
effective_cost = proof_cost / aggregation_factor
```

At Level 3 (global), 1000 individual proofs compress to 1 aggregated proof with O(1) backend verification (the structural root check is O(`proof_count`), RFC-0859 §7.3).

## Alternatives Considered

| Approach                    | Pros             | Cons                                     | Decision                              |
| --------------------------- | ---------------- | ---------------------------------------- | ------------------------------------- |
| STARK-only (no abstraction) | Simple, proven   | Locked to one system, no agility         | Rejected — too risky                  |
| ZK-rollup approach          | Batch efficiency | Requires sequencer, centralization risk  | Rejected — wrong model                |
| Optimistic verification     | Low cost         | Challenge period, latency                | Rejected — not suitable for real-time |
| No proof abstraction        | No overhead      | Cannot swap backends, no future-proofing | Rejected — strategic risk             |

**Decision:** DPS provides a universal proof abstraction that enables backend agility while maintaining deterministic verification semantics.

## Rationale

### Why abstract proof systems?

Without abstraction:

1. CipherOcto is locked to STARK (or any single system)
2. Future advances (new proof systems, post-quantum) require protocol rewrite
3. Different missions have different proof requirements — one size does not fit all
4. Recursive aggregation requires tight coupling to specific backend

DPS separates "what to prove" from "how to prove it" — `ProofSuiteId` identifies the proof system, and the proof-carrying envelope stays opaque to consensus.

### Why DQA/DFP for witness generation?

Floating-point nondeterminism (`0.30000000001` vs `0.29999999998`) completely invalidates proofs. CipherOcto's deterministic numeric stack (RFC-0104 DFP, RFC-0105 DQA) ensures:

1. All witnesses are generated from identical numeric representations
2. Integer core maps directly to native field arithmetic
3. Fixed scale eliminates constraint complexity
4. Canonicalization ensures stable trace generation

Without DQA/DFP, proofs generated on different machines would fail verification due to floating-point drift.

### Why mission-scoped verifiers?

Different missions have different trust/security requirements:

- AI inference missions need STARK (transparent, no trusted setup)
- Financial privacy missions need PLONK (compact proofs, fast verification)
- Edge device missions need zkVM (general-purpose, low memory)
- Browser missions need SNARK (small proofs, fast client-side verification)

A single global proof system forces all missions to accept the same tradeoffs. Mission-scoped verifiers allow each mission to choose the optimal system.

## Forward Compatibility

- **RFC-0850 (DOT):** DPS proof commitments are embedded in DOT envelopes via ProofCarryingEnvelope
- **RFC-0853 (OCrypt):** DPS uses OCrypt primitives (BLAKE3-256, Ed25519) for proof signatures
- **RFC-0126 (DCS):** Proof serialization uses Deterministic Canonical Serialization. RFC-0126 status: Accepted. Fallback: if RFC-0126 is not yet implemented, use big-endian byte serialization with length-prefixed fields.
- **RFC-0104/RFC-0105 (DFP/DQA):** Witness generation uses deterministic numeric arithmetic
- **RFC-0630 (Proof-of-Inference):** DPS generalizes PoI's proof model to arbitrary proof systems
- **RFC-0650 (Proof Aggregation):** DPS integrates with recursive aggregation protocol
- **Forward compatibility:** ProofSuiteId is extensible (0x0009-0xFFFF for future proof systems)

## Future Work

- F1: GPU-accelerated proof generation with STWO SIMD
- F2: Formal verification of the PCE verification pipeline properties (determinism, completeness, soundness)
- F3: Proof market integration for decentralized proving (supply/demand pricing)
- F4: Cross-chain proof verification bridges (Ethereum, Cosmos, Solana)
- F5: Hardware accelerator support (FPGA, ASIC) for proving
- F6: Proof composition DSL for mission-specific proof pipelines
- F7: ZKML integration via Cairo/STWO for verifiable AI inference
- F8: Post-quantum proof system migration (Lattice-based, STARK-Lattice hybrids)

## Key Files to Modify

| File                                       | Change                                                                                 |
| ------------------------------------------ | -------------------------------------------------------------------------------------- |
| `crates/octo-network/src/dps/mod.rs`       | DPS module root                                                                        |
| `crates/octo-network/src/dps/error.rs`     | `DpsError`                                                                             |
| `crates/octo-network/src/dps/suite.rs`     | `ProofSystemId`, `ProofSuiteId`, `ProofSuite`, circuit-model and execution-class enums |
| `crates/octo-network/src/dps/envelope.rs`  | Re-exports `ProofCarryingEnvelope` from `dot::pce::envelope`                           |
| `crates/octo-network/src/dps/recursive.rs` | Recursive aggregation                                                                  |
| `crates/octo-network/src/dps/verifier.rs`  | Verifier registry                                                                      |
| `crates/octo-network/src/dps/witness.rs`   | `Witness` and `WitnessInput`                                                           |
| `crates/zk-vendor/stwo-sys`                | Real STWO verifier (not wired behind PCE verification)                                 |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0.0   | 2026-05-25 | Initial draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.1.0   | 2026-05-27 | Round 1 adversarial review — 24 fixes (3C, 8H, 8M, 5L)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.1.1   | 2026-11-25 | **Amendment — the three `§Related Use Cases` links now resolve.** They said `../../docs/use-cases/…`, which from `rfcs/draft/networking/` resolves to `rfcs/docs/use-cases/…` — a directory that does not exist. All three target files exist, at `docs/use-cases/`. The same repair was made in RFC-0850, RFC-0853, RFC-0855 and RFC-0856 by the ORR review's round 74, and this document was left standing because it was not amended then. **No protocol rule, message, field or wire format changed** — this is a documentation correction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1.2   | 2026-12-20 | **Amendment — the removed proof-system trait and stubs are no longer described as present, and the body matches the shipped DPS surface.** `DeterministicProofSystem` and its STARK and PLONK backend stubs were removed from `crates/octo-network/src/dps/` — the stubs returned `Ok(true)` for arbitrary proof bytes and the real STWO verifier is at `crates/zk-vendor/stwo-sys` — and the RFC's `ProofError` block is replaced by the shipped `DpsError`. §1 now states DPS defines no backend trait and documents the shipped `DpsError`; §2, §3 and §6–§9 cite the shipped types (`ProofCircuitModel`, `ProofSystemId`, `Witness`/`WitnessInput`, `VerifierEntry`, PCE verification flow); test vectors use `DpsError` and the shipped `PceError::NoVerifierWired` refusal; Key Files lists the files that exist. **No wire format, proof suite identifier or verification rule changed** — the RFC now describes what the code contains                                                                                                                  |
| 1.1.3   | 2026-12-20 | **Round 1 adversarial review fixes.** The removal history now names only the STARK and PLONK stubs and records that `ProofError` was an RFC-level declaration replaced by `DpsError`, not a source symbol removed from the crate; §3 defines the shipped `ProofSuite` record; §4's parent-commitment comment cites §9 (recursive aggregation); the error-path test vectors state the shipped `PceError::UnsupportedSystem`, `PceError::MalformedProof("empty proof_blob")` and `DpsError` size-limit/witness refusals instead of uncalled `DpsError` variants. **No wire format, proof suite identifier or verification rule changed** — documentation correction only                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.1.4   | 2026-12-20 | **Round 2 adversarial review fixes.** The error-path witness vector states the non-empty `private_inputs` precondition needed to reach the `"empty public inputs"` refusal, the round-trip vector sets the non-zero `public_input_root` before calling `validate()`, and the backend-interoperability bullet lists the allocated `ProofSystemId` values instead of the non-identifier "zkVM". **No wire format, proof suite identifier or verification rule changed** — documentation correction only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.1.5   | 2026-12-20 | **Round 3 adversarial review fixes.** §9 now documents the shipped `AggregationMethod`, `AggregationRole`, `AggregatedProof` and `RecursiveAggregator` types that §1's interface list names, and §1's list says "includes" and covers `ProofExecutionClass`, `ProofCircuitModel`, `AggregationMethod`, `AggregationRole` and `AggregationRegistry` as well. **No wire format, proof suite identifier or verification rule changed** — documentation correction only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 1.1.6   | 2026-12-20 | **Round 4 adversarial review fixes.** §9 documents the shipped `AggregationRegistry` fields and first-seen-wins API, and §3's `ProofSuiteId` snippet drops the non-existent `#[repr(C)]` and adds the shipped `Hash` derive. **No wire format, proof suite identifier or verification rule changed** — documentation correction only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 1.1.7   | 2026-12-20 | **Round 5 adversarial review fix.** §7's `CryptoSuiteId` reference now cites RFC-0853 §1.1, where the struct is defined, instead of RFC-0853 Section 3. **No wire format, proof suite identifier or verification rule changed** — documentation correction only                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 1.1.8   | 2026-12-22 | **Promoted from Draft to Accepted — Ratified v1.1.8.** The adversarial review rounds on 2026-12-20 closed the substantive findings; the residual items were LOW/Meta citation and wording corrections. **No proof-suite identifier, envelope, verifier-registry, aggregation, witness shape, field, byte, wire-format or verification rule changed** — this revision records the status change and the acceptance.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.1.9   | 2026-12-23 | **Amendment — RFC-0859 alignment.** §4's `ProofCarryingEnvelope` gains `proof_signature: [u8; 64]` (8 fields) and the canonical definition is `dot::pce::envelope`, with `dps::envelope` re-exporting it; §4's construction/verification flow and the PCE test vectors match RFC-0859's DCS layout, binding leaf, signing preimage, refusal order and `PceError` shapes; §5's consensus-boundary list defers to RFC-0859 §5.4 and the generation vector uses `Ok(Valid)`. **No proof-suite identifier, witness shape, aggregation shape or DPS verifier registry changed** — the amendment follows the RFC-0859 clean break.                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.1.10  | 2026-12-23 | **Amendment — the consensus list and the security claims match the shipped code and RFC-0859.** §5 no longer restates the RFC-0859 §5.4 consensus inputs (it defers to that single enumeration). The security rows for proof replay and invalid verifier keys state what exists: replay detection is delegated to the RFC-0850 §11.2 replay cache keyed by `envelope_id`, and verifier-key validation and a committed key registry are not shipped. **No proof-suite identifier, witness shape, aggregation shape or DPS verifier registry changed** — the amendment follows RFC-0859 §2.1, §5.2 and §7.2.                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 1.1.11  | 2026-12-24 | **Amendment — verification-key and aggregation claims match what exists.** §8 marks the VK Merkle commitment, dual-verification rotation, revocation and OCrypt VK-signing-key derivation as planned rather than shipped (the shipped `VerifierRegistry` is a `BTreeMap`); §5 notes the shared eviction epoch that produces `verifier_registry_state`; and the aggregation cost claims in §9, the metrics table, Phase 3 and the Level-3 example qualify structural verification as O(`proof_count`) with O(1) only for the backend check, matching RFC-0859 §7.3. **No proof-suite identifier, witness shape, aggregation shape or DPS verifier registry changed** — the amendment follows RFC-0859 §5.2, §7.3 and §10.                                                                                                                                                                                                                                                                                                                                        |
| 1.1.12  | 2026-12-24 | **Amendment — the security table and forward-compatibility list match §8's planned status.** The VK-compromise mitigation now reads as planned (no rotation logic is shipped) and backend migration is marked planned (no migration logic is shipped), matching §8. **No proof-suite identifier, witness shape, aggregation shape or DPS verifier registry changed** — the amendment follows RFC-0859 §2.1, §5.2 and §10.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.1.13  | 2026-12-25 | **Amendment — RFC-0854p-a acceptance edit (§13).** §7 deletes the per-proof-system GDP capability bit positions (RFC-0851 §5 owns the capability bitmask; VK advertisement is the signed manifest). §8 replaces the planned VK distribution under `capabilities_root` with the signed `VkManifest` and `vk_root` of RFC-0854p-a, the dual-verification rotation with RFC-0854p-a §6's non-overlapping epoch-bounded rotation, the planned gossip revocation with RFC-0854p-a §7's signed revocation record, and the positional KDF sketch with RFC-0854p-a §5's named-argument `HKDF-BLAKE3` derivation; §Test Vectors aligns the `ProofBlobTooLarge` vector with RFC-0859 §2.2's `MAX_PROOF_BLOB_SIZE = 16_777_216`; §Security (VK compromise, backend compromise) and §Forward Compatibility (backend migration) are aligned with the new §8 so no withdrawn dual-verification window remains. **No proof-suite identifier, verifier-registry keying, aggregation shape or witness shape changed** — the amendment follows RFC-0854p-a §13 and RFC-0859 §2.2. |
| 1.1.14  | 2026-12-26 | **Amendment — RFC-0854p-b acceptance edit (§11 of RFC-0854p-b).** §8 qualifies the VK signing-key derivation to a single-key authority; a multi-key authority's keys are independently generated and creator-authorized per RFC-0854p-b §2 and §5. **No proof-suite identifier, witness shape, aggregation shape or DPS verifier registry changed** — the amendment follows RFC-0854p-b §11.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

## Related RFCs

- RFC-0853 (Networking): OCrypt — cryptographic primitives
- RFC-0859 (Networking): PCE — proof-carrying envelopes
- RFC-0860 (Networking): PoRelay — relay proofs
- RFC-0650 (Proof Systems): Proof Aggregation
- RFC-0104 (Numeric): DFP — deterministic floating point
- RFC-0105 (Numeric): DQA — deterministic quant arithmetic
- RFC-0008 (Process): Deterministic AI Execution Boundary

## Related Use Cases

- [Verifiable AI Agents DeFi](../../../docs/use-cases/verifiable-ai-agents-defi.md)
- [Verifiable Reasoning Traces](../../../docs/use-cases/verifiable-reasoning-traces.md)
- [Probabilistic Verification Markets](../../../docs/use-cases/probabilistic-verification-markets.md)
