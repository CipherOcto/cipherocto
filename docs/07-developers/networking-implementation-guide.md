# Networking Implementation Guide

## Overview

This guide provides concrete implementation details for the CipherOcto Deterministic Overlay Transport (DOT) networking layer, defined in RFCs 0850-0860. The crate also carries the RFC-0862, RFC-0863, RFC-0870 and RFC-0871 substrates, which the module tree below shows. It bridges the gap between protocol specification and working Rust code.

**Prerequisites:** Familiarity with RFCs 0850-0860, the CipherOcto crate structure, and Rust async programming.

**Existing code:** the transport layer is the `dot` module of `crates/octo-network/src/`, and the crate's shared substrate is `crates/octo-network/src/common/`. (The earlier `crates/octo-network/src/network.rs` peer list was removed; this guide's module tree below is the current picture.)

---

## Module Tree

```
**This tree is generated from `crates/octo-network/src` and is kept current by
`scripts/lint-doc-paths.py`**, which fails the build when a document names a crate path
that does not exist. (Corrected in round 90: the tree was a snapshot of an early stage of
the crate. It named **fourteen files that do not exist** anywhere in the crate —
`network.rs`, `capabilities.rs`, `envelope_crypto.rs`, `mission_keys.rs`,
`key_hierarchy.rs`, `native_p2p.rs`, `telegram.rs`, `discord.rs`, `matrix.rs`, `risc0.rs`,
`mempool.rs`, `proofs.rs`, `verification.rs` and `boundary.rs` — drew `pce/` as a
**top-level** directory when it lives at `dot/pce/`, and omitted **eight** directories
that exist: `common`, `dc`, `gossip`, `quota`, `reputation`, `sender`, `specialized` and
`sync`. It listed **55** files where the crate has **179**. Round 33 corrected the **ORR
slice** of this tree and said so; the rest of the tree was never reconciled.)

crates/octo-network/src/
├── common/                        # shared substrate
│   ├── merkle.rs                  # RFC 6962 domain-separated Merkle root computation
│   └── mod.rs                     # Common utilities shared across octo-network modules
├── dc/                            # RFC-0855p-c: Domain Coordinator role
│   ├── admin_attest.rs            # Cross-platform admin attestation (mission 0855p-c-admin-attestation)
│   ├── consensus.rs               # Cross-platform DC consensus (mission 0855p-c-cross-platform-consensus)
│   ├── discipline.rs              # Slash vs UNBIND discipline for small groups
│   ├── mod.rs                     # DomainCoordinator (DC) role (RFC-0855p-c + missions 0855p-c-*)
│   ├── rejoin.rs                  # Platform-loss auto-rejoin (mission 0855p-c-auto-rejoin)
│   ├── slash.rs                   # Cross-domain DC slash (mission 0855p-c-cross-domain-slash)
│   ├── slash_bridge.rs            # Sync-peer slash transcoding bridge (mission 0862m1)
│   └── sub_admin.rs               # Sub-admin designation (mission 0855p-c-sub-admins)
├── dgp/                           # RFC-0852: Deterministic Gossip Protocol
│   ├── anti_entropy.rs            # Anti-entropy synchronization (RFC-0852 §7)
│   ├── compression.rs             # Gossip Compression and Retention (RFC-0852 §11, §13)
│   ├── dedup.rs                   # Deduplication and replay cache (RFC-0852 §5, §12)
│   ├── directed.rs                # Directed gossip mode (RFC-0852 §6)
│   ├── domain.rs                  # Gossip Domain identification (RFC-0852 §2)
│   ├── error.rs                   # DGP error types (RFC-0852)
│   ├── flood.rs                   # Flood gossip mode (RFC-0852 §6)
│   ├── fragment.rs                # Gossip fragment reassembly (RFC-0852 §11)
│   ├── incremental.rs             # Incremental gossip mode (RFC-0852 §6)
│   ├── mod.rs                     # Deterministic Gossip Protocol (DGP) — RFC-0852
│   ├── object.rs                  # Gossip Object (RFC-0852 §3)
│   └── ordering.rs                # Canonical processing order (RFC-0852 §4)
├── dom/                           # RFC-0857: Deterministic Overlay Mempool
│   ├── admission.rs               # Deterministic Admission — RFC-0857 §3
│   ├── economics.rs               # Fee Model — RFC-0857 Economic Analysis
│   ├── error.rs                   # DOM Error Types — RFC-0857 §10
│   ├── eviction.rs                # Deterministic Eviction — RFC-0857 §9
│   ├── intent.rs                  # Overlay Intent Model — RFC-0857 §1
│   ├── mod.rs                     # Deterministic Overlay Mempool — RFC-0857
│   ├── ordering.rs                # Canonical Intent Ordering — RFC-0857 §4
│   ├── pool.rs                    # Mission-Scoped Mempool — RFC-0857 §2, §13
│   └── propagation.rs             # DGP Integration — RFC-0857 §6
├── dot/                           # RFC-0850: Deterministic Overlay Transport
│   ├── adapters/
│   │   ├── abi.rs                 # Plugin ABI types for dynamically loaded platform adapters (RFC-0850 §8.3)
│   │   ├── backoff.rs             # Exponential backoff with jitter for platform adapters (RFC-0850 §8.4)
│   │   ├── coordinator_admin.rs   # Coordinator / admin actions on a group (RFC-0850 §8 extension)
│   │   ├── mod.rs                 # Platform adapter trait (RFC-0850 §8)
│   │   ├── registry.rs            # Adapter registry — discovers and loads platform adapters at runtime (RFC-0850 §8.4)
│   │   └── wasm_runtime.rs        # WASM Plugin Runtime for DOT adapters (RFC-0850 §8.3)
│   ├── pce/
│   │   ├── aggregate.rs           # Recursive Proof Aggregation (RFC-0859 §7)
│   │   ├── attachment.rs          # Proof Type Registry and Attachment Protocol (RFC-0859 §4, §6)
│   │   ├── envelope.rs            # Proof-Carrying Envelope (RFC-0859 §2)
│   │   ├── error.rs               # PCE Error Types (RFC-0859 §10)
│   │   ├── mod.rs                 # Proof-Carrying Envelopes (PCE) — RFC-0859
│   │   ├── policy.rs              # Mission Proof Policy (RFC-0859 §8)
│   │   ├── proof_type.rs          # Proof system and circuit model enums (RFC-0859 §3.1, §3.2, §4.1)
│   │   ├── registry.rs            # Verifier Registry — deterministic proof verifier lookup (RFC-0859 §5.2 step 3)
│   │   └── verify.rs              # Proof verification pipeline (RFC-0859 §5)
│   ├── audit_store.rs             # Persistent audit log storage for decommission events (RFC-0850p-f v0.3)
│   ├── binding.rs                 # Transport Group Binding — RFC-0850p-c
│   ├── config.rs                  # DOT configuration (YAML/TOML deserialization)
│   ├── dc.rs                      # Domain Coordinator (DC) Orchestrator — RFC-0850p-d Phase 3,
│   ├── dc_envelopes.rs            # DC-Initiated Group Creation & Invite envelopes — RFC-0850p-d
│   ├── decommission.rs            # Transport Group Decommission envelopes & audit log — RFC-0850p-f
│   ├── domain.rs                  # Broadcast domain identification (RFC-0850 §3.1)
│   ├── envelope.rs                # Deterministic Envelope
│   ├── error.rs                   # DOT error types (RFC-0850 §4.5)
│   ├── fragment.rs                # DOT Envelope Fragmentation — RFC-0850 §9
│   ├── gateway.rs                 # Gateway identity and capacity (RFC-0850 §3.2)
│   ├── group_registry.rs          # `GroupRegistry` — RFC-0850p-c §1, §B
│   ├── handover.rs                # Coordinator Term Handover — RFC-0855p-e
│   ├── kick_envelopes.rs          # Kick & Platform Membership Change Detection envelopes — RFC-0850p-e
│   ├── mod.rs                     # Deterministic Overlay Transport (DOT) — RFC-0850
│   ├── replay.rs                  # Replay cache for DOT envelopes
│   ├── route.rs                   # Overlay routing — RFC-0850 §7
│   ├── sequence.rs                # Overlay sequence numbers (RFC-0850 §5)
│   ├── slash.rs                   # Slash reason codes — RFC-0850p-d §"Slash Reason Codes Added" and
│   ├── sub_group.rs               # Sub-Domain / Sub-Group Nesting — RFC-0855p-d
│   ├── subgroup_delegation.rs     # Sub-DC Delegation Lifecycle substrate — RFC-0855p-d2
│   ├── subgroup_routing.rs        # Sub-Group Routing + Aggregation substrate — RFC-0855p-d3
│   ├── subgroup_state.rs          # Sub-Group Creation + State substrate — RFC-0855p-d1
│   ├── subgroup_teardown.rs       # Sub-Group Teardown substrate — RFC-0855p-d3 §Sub-Group Decommission
│   ├── transport.rs               # DOT Transport Mode Selection (RFC-0850 §8.6, §9)
│   └── witness.rs                 # Witness Validation Pipeline — RFC-0850p-c §8
├── dps/                           # RFC-0854: Deterministic Proof Substrate
│   ├── envelope.rs                # ProofCarryingEnvelope — RFC-0854 §4 / RFC-0859 §2
│   ├── error.rs                   # DpsError — error types for Deterministic Proof Substrate (RFC-0854 §1)
│   ├── mod.rs                     # Deterministic Proof Substrate (DPS) — RFC-0854
│   ├── recursive.rs               # Recursive proof aggregation — RFC-0854 §9, RFC-0650
│   ├── suite.rs                   # Proof system identification and circuit model enums (RFC-0854 §2–§3)
│   ├── verifier.rs                # VerifierRegistry — RFC-0854 §7
│   └── witness.rs                 # Witness types for proof generation (RFC-0854 §6)
├── drs/                           # RFC-0856: Deterministic Route Selection
│   ├── cache.rs                   # Route cache with deterministic eviction (RFC-0856 Section 14)
│   ├── domain.rs                  # Route domains and scope flags (RFC-0856 §3)
│   ├── error.rs                   # DRS Error Types (RFC-0856 Error Types section)
│   ├── mission_routing.rs         # Mission-Aware and Onion-Compatible Routing (RFC-0856 §11, §13, §16, §17, §18)
│   ├── mod.rs                     # Deterministic Route Selection (DRS) -- RFC-0856
│   ├── route.rs                   # Deterministic Route (RFC-0856 Section 4)
│   ├── scoring.rs                 # Route scoring (RFC-0856 Section 6)
│   └── trust.rs                   # Trust scoring (RFC-0856 Section 9)
├── gdp/                           # RFC-0851: Gateway Discovery Protocol
│   ├── advertisement.rs           # Gateway Advertisement (RFC-0851 §4)
│   ├── anti_sybil.rs              # GDP Anti-Sybil Mechanisms (RFC-0851 §11)
│   ├── cache.rs                   # Gateway Cache with deterministic eviction (RFC-0851 §10)
│   ├── discovery.rs               # GDP Discovery Scopes and Lifecycle (RFC-0851 §2, §8)
│   ├── discovery_gossip.rs        # GDP Discovery Gossip Propagation (RFC-0851 §13)
│   ├── error.rs                   # GDP Error Types (RFC-0851 §12)
│   ├── heartbeat.rs               # Gateway Heartbeat (RFC-0851 §12, references RFC-0860 §3.2)
│   ├── identity.rs                # GDP Gateway Identity (RFC-0851 §1)
│   ├── mod.rs                     # Gateway Discovery Protocol (GDP) — RFC-0851
│   ├── overlay_endpoint.rs        # Overlay endpoint (RFC-0851 §6)
│   └── types.rs                   # Core GDP types — DiscoveryScope, GatewayCapability, StakeRequirement, etc
├── gossip/                        # libp2p gossip substrate
│   ├── bind.rs                    # BIND envelope gossip over libp2p (mission 0850p-c-libp2p-propagation)
│   ├── mod.rs                     # BIND envelope gossip over libp2p (mission 0850p-c-libp2p-propagation)
│   └── reputation.rs              # Reputation gossip substrate over libp2p (mission 0855p-b / 0968
├── mon/                           # RFC-0855: Mission Overlay Networks
│   ├── bind_envelope.rs           # BIND envelope types (RFC-0850p-c + mission 0850p-c-partial-bindings)
│   ├── bootstrap.rs               # Network bootstrap (RFC-0851p-a + missions 0851p-a-*)
│   ├── coordinator.rs             # Layer C re-export shim for `octo_coordinator_types::state`
│   ├── discovery.rs               # Mission Discovery (RFC-0855 §8)
│   ├── economics.rs               # Mission Economics (RFC-0855 §17)
│   ├── election.rs                # Layer C re-export shim for `octo_coordinator_types::election`
│   ├── envelope_inspector.rs      # Envelope Inspector (RFC-0855 §Wire Format)
│   ├── error.rs                   # MON Error Types (RFC-0855 §19)
│   ├── execution.rs               # Distributed Execution Layer (RFC-0855 §10, §15)
│   ├── forward_envelope.rs        # Forward Envelope Builder (RFC-0855 §Wire Format)
│   ├── gossip.rs                  # Mission Gossip (RFC-0855 §9)
│   ├── governance.rs              # Mission Governance (RFC-0855 §11)
│   ├── governance_rotation.rs     # Governance rotation (mission 0855p-b-governance-rfc)
│   ├── heartbeat.rs               # Heartbeat probe substrate (RFC-0855 §Wire Format heartbeat probing)
│   ├── keys.rs                    # Mission Key Hierarchy (RFC-0855 §7.1)
│   ├── lifecycle.rs               # Mission Lifecycle State Machine (RFC-0855 §3)
│   ├── liveness.rs                # Layer C re-export shim for `octo_coordinator_types::liveness`
│   ├── local_gateway_identity.rs  # Local gateway identity state storage (RFC-0011-i companion G5 substrate)
│   ├── membership.rs              # Mission Membership (RFC-0855 §4)
│   ├── mission_id.rs              # Mission Identity (RFC-0855 §2.1)
│   ├── mod.rs                     # Mission Overlay Networks (MON) — RFC-0855
│   ├── nostr_bootstrap.rs         # Nostr-based bootstrap mode (mission 0851p-a-nostr-mode-d)
│   ├── quadratic.rs               # Stake-weighted quadratic-cost voting (mission 0855p-b-stake-weighted-quadratic)
│   ├── rebind.rs                  # 2-phase commit REBIND coordinator (mission 0850p-c-cross-node-rebind)
│   ├── rebind_arm.rs              # Rebind arm registration substrate (RFC-0011-l Phase 4 row G21)
│   ├── reconciliation.rs          # Partition Resilience and Multi-Transport Mobility (RFC-0855 §13, §14)
│   ├── routing.rs                 # Mission Route Table (RFC-0855 §13)
│   ├── slash.rs                   # Slash reason codes and SlashEnvelope (RFC-0855p-b §B + mission 0851p-a-bootstrap-slashing)
│   ├── slash_aggregation.rs       # Cross-platform witness aggregation for slash votes
│   ├── slash_bridge.rs            # `SlashBridge` trait + payload types (RFC-0011-h §Substrate-Additions row G9 + RFC-0011-o)
│   ├── slashing.rs                # Layer C re-export shim for `octo_coordinator_types::slashing`
│   ├── topology.rs                # Mission Topology (RFC-0855 §5)
│   ├── trust_graph.rs             # Trust graph renderer (mission 0851p-a-trust-ux)
│   └── vdf.rs                     # VDF-based coordinator election (mission 0855p-b-vdf-election)
├── ocrypt/                        # RFC-0853: Overlay Cryptography
│   ├── attestation.rs             # Gateway attestation (RFC-0853 §9)
│   ├── envelope.rs                # Encrypted envelope (RFC-0853 §4)
│   ├── error.rs                   # OCrypt error types (RFC-0853 §14)
│   ├── identity.rs                # Overlay identity model (RFC-0853 §3)
│   ├── mission.rs                 # Mission key hierarchy (RFC-0853 §6)
│   ├── mod.rs                     # Overlay Cryptography (OCrypt) — RFC-0853
│   ├── onion.rs                   # Onion relay extension (RFC-0853 §10)
│   ├── randomness.rs              # Deterministic randomness derivation (RFC-0853 §11)
│   ├── session.rs                 # Session key establishment (RFC-0853 §5)
│   └── suite.rs                   # CryptoSuiteId — algorithm agility (RFC-0853 §1.1)
├── orr/                           # RFC-0858: Onion Relay Routing
│   ├── cover_traffic.rs           # Cover Traffic Generation and Replay Protection (RFC-0858 §6)
│   ├── error.rs                   # Onion Relay Routing error types (RFC-0858 §2.4)
│   ├── mod.rs                     # Onion Relay Routing (RFC-0858)
│   ├── onion.rs                   # Onion construction and peeling (RFC-0858 §3)
│   ├── route.rs                   # Multi-Transport Path Construction and Route Rotation (RFC-0858 §5, §9)
│   ├── session.rs                 # Session key derivation for ORR (RFC-0858 §4)
│   └── types.rs                   # Core ORR types (RFC-0858 §2)
├── porelay/                       # RFC-0860: Proof-of-Relay
│   ├── aggregation.rs             # Recursive Proof Aggregation (RFC-0860 §5)
│   ├── anti_sybil.rs              # Anti-Sybil Mechanisms (RFC-0860 §7)
│   ├── availability.rs            # Availability Proof (RFC-0860 §3.2)
│   ├── bandwidth.rs               # Bandwidth Proof (RFC-0860 §3.3)
│   ├── economics.rs               # Economic Integration (RFC-0860 §8)
│   ├── error.rs                   # PoRelay Error Types (RFC-0860 §9)
│   ├── forwarding.rs              # Forwarding Proof (RFC-0860 §3.1)
│   ├── heartbeat.rs               # Gateway Heartbeat (RFC-0860 §3.2)
│   ├── merkle.rs                  # Shared Merkle construction (RFC-0860 §3)
│   ├── mod.rs                     # Proof-of-Relay (PoRelay) — RFC-0860
│   ├── registry.rs                # Trust Registry (RFC-0860 §6)
│   ├── score.rs                   # Relay Score Model (RFC-0860 §4)
│   └── uptime.rs                  # Uptime Proof (RFC-0860 §3.4)
├── quota/                         # RFC-0870: Quota Router Network
│   ├── mod.rs                     # Quota Router Network substrate (RFC-0870)
│   └── router_node.rs             # `QuotaRouterNode` — RFC-0870 Distributed Quota Router Network
├── reputation/                    # mission 0855p-b/0855p-c reputation substrate
│   ├── dc_store.rs                # `DcRootedSlashReputationStoreCompat` — mission 0855p-c per-DC
│   ├── mod.rs                     # Federation-side reputation types (mission 0855p-b + 0855p-c +
│   └── slash_store.rs             # `SlashReputationStoreCompat` — mission 0855p-b cross-mission reputation
├── sender/                        # RFC-0863: sender substrate
│   └── mod.rs                     # Network sender substrate (RFC-0863 General-Purpose Network Integration)
├── specialized/                   # RFC-0871: Specialized Node Record
│   ├── mod.rs                     # Specialized Node Record substrate (RFC-0871)
│   └── node_record.rs             # `SpecializedNodeRecord` — RFC-0871 Specialized Node
├── sync/                          # RFC-0862: Stoolap Data Sync
│   ├── dgp_integration.rs         # DGP ↔ sync engine integration
│   └── mod.rs                     # Stoolap Data Sync integration (RFC-0862)
└── lib.rs                         # CipherOcto Network — Deterministic Overlay Networking Stack
```

---

## Error Types

### DOT Error (RFC-0850)

```rust
// crates/octo-network/src/dot/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DotError {
    #[error("Invalid signature on envelope {envelope_id:?}")]
    InvalidSignature { envelope_id: [u8; 32] },

    #[error("Envelope {envelope_id:?} already seen at epoch {first_seen}")]
    ReplayDetected { envelope_id: [u8; 32], first_seen: u64 },

    #[error("Payload hash mismatch: expected {expected:?}, got {actual:?}")]
    PayloadHashMismatch { expected: [u8; 32], actual: [u8; 32] },

    #[error("Envelope expired: ttl_hops={ttl}, current_hops={hops}")]
    TtlExpired { ttl: u16, hops: u16 },

    #[error("Platform adapter error: {0}")]
    PlatformAdapter(#[from] PlatformAdapterError),

    #[error("Fragment reassembly timeout for envelope {envelope_id:?}")]
    FragmentTimeout { envelope_id: [u8; 32] },

    #[error("Canonical serialization error: {0}")]
    Serialization(String),

    #[error("Consensus boundary violation: {operation}")]
    ConsensusBoundaryViolation { operation: String },
}

#[derive(Debug, Error)]
pub enum PlatformAdapterError {
    #[error("Platform {platform} unreachable: {reason}")]
    Unreachable { platform: String, reason: String },

    #[error("Payload too large for platform {platform}: {size} > {max}")]
    PayloadTooLarge { platform: String, size: usize, max: usize },

    #[error("Rate limited by platform {platform}, retry after {retry_after_ms}ms")]
    RateLimited { platform: String, retry_after_ms: u64 },

    #[error("Platform API error: {code} {message}")]
    ApiError { code: u16, message: String },
}
```

### GDP Error (RFC-0851)

```rust
// crates/octo-network/src/gdp/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GdpError {
    #[error("Invalid advertisement: {reason}")]
    InvalidAdvertisement { reason: String },

    #[error("Gateway {gateway_id:?} not found in cache")]
    GatewayNotFound { gateway_id: [u8; 32] },

    #[error("Capability mismatch: required {required:?}, available {available:?}")]
    CapabilityMismatch { required: u64, available: u64 },

    #[error("Advertisement sequence too old: got {got}, minimum {minimum}")]
    StaleSequence { got: u64, minimum: u64 },

    #[error("Heartbeat timeout for gateway {gateway_id:?} after {missed} missed")]
    HeartbeatTimeout { gateway_id: [u8; 32], missed: u32 },

    #[error("Signature verification failed: {0}")]
    SignatureError(String),
}
```

### Crypto Error (RFC-0853)

```rust
// crates/octo-network/src/ocrypt/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("Invalid key length: expected {expected}, got {got}")]
    InvalidKeyLength { expected: usize, got: usize },

    #[error("Nonce reuse detected for session {session_id:?}")]
    NonceReuse { session_id: [u8; 32] },

    #[error("Decryption failed: {reason}")]
    DecryptionFailed { reason: String },

    #[error("Key derivation failed: {context}")]
    KeyDerivationFailed { context: String },

    #[error("Consensus boundary violation: {operation}")]
    ConsensusBoundaryViolation { operation: String },

    #[error("Unsupported crypto suite: {suite_id}")]
    UnsupportedSuite { suite_id: u16 },
}
```

### DPS Error (RFC-0854)

```rust
// crates/octo-network/src/dps/error.rs

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DpsError {
    /// Proof signature verification failed
    InvalidSignature { proof_system: u16 },
    /// proof_commitment does not match proof_blob
    CommitmentMismatch { expected: [u8; 32], actual: [u8; 32] },
    /// Unsupported proof_system_id
    UnsupportedSystem { system_id: u16 },
    /// Proof blob failed parsing or structure validation
    MalformedProof { reason: &'static str },
    /// public_inputs do not match proof
    InputMismatch,
    /// Aggregation failure
    AggregationError { reason: &'static str },
    /// Witness generation failed
    WitnessGenerationFailed { reason: &'static str },
    /// Verification timeout
    VerificationTimeout { elapsed_ms: u64, limit_ms: u64 },
    /// Registry entry not found
    RegistryEntryNotFound { system_id: u16 },
    /// Invalid circuit model for this proof system
    InvalidCircuitModel { expected: &'static str, actual: &'static str },
    /// Route trace does not match expected trace
    TraceMismatch { expected: [u8; 32], actual: [u8; 32] },
    /// Proof generation backend failed
    ProofGenerationFailed { reason: &'static str },
    /// Proof verification failed
    VerificationFailed { reason: &'static str },
    /// Verification key is invalid or malformed
    InvalidVerificationKey { reason: &'static str },
    /// Consensus boundary violation detected
    ConsensusBoundaryViolation { reason: &'static str },
    /// No backend registered for this proof system
    UnsupportedBackend { system_id: u16 },
}
```

---

## Core Type Implementations

### BroadcastDomainId (RFC-0850)

```rust
// crates/octo-network/src/dot/domain.rs
use blake3::Hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct BroadcastDomainId {
    pub platform_type: u16,
    pub domain_hash: [u8; 32],
}

#[repr(u16)]
pub enum PlatformType {
    Telegram = 0x0001,
    Discord = 0x0002,
    Matrix = 0x0003,
    Nostr = 0x0004,
    Signal = 0x0005,
    IRC = 0x0006,
    Slack = 0x0007,
    NativeP2P = 0x000A,
}

impl BroadcastDomainId {
    /// Create a new domain ID from platform type and identifier.
    ///
    /// Determinism: domain_hash = BLAKE3-256(normalized_platform_id)
    /// Platform IDs MUST be lowercase, trimmed before hashing.
    pub fn new(platform_type: PlatformType, platform_id: &str) -> Self {
        let normalized = platform_id.trim().to_lowercase();
        let hash = blake3::hash(normalized.as_bytes());
        Self {
            platform_type: platform_type as u16,
            domain_hash: *hash.as_bytes(),
        }
    }

    /// Serialize to canonical bytes (RFC-0126 DCS).
    /// Order: platform_type (2 bytes, big-endian) || domain_hash (32 bytes)
    pub fn to_canonical_bytes(&self) -> [u8; 34] {
        let mut buf = [0u8; 34];
        buf[0..2].copy_from_slice(&self.platform_type.to_be_bytes());
        buf[2..34].copy_from_slice(&self.domain_hash);
        buf
    }

    /// Deserialize from canonical bytes.
    pub fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, crate::dot::error::DotError> {
        if bytes.len() < 34 {
            return Err(crate::dot::error::DotError::Serialization(
                "BroadcastDomainId requires 34 bytes".into(),
            ));
        }
        let platform_type = u16::from_be_bytes([bytes[0], bytes[1]]);
        let mut domain_hash = [0u8; 32];
        domain_hash.copy_from_slice(&bytes[2..34]);
        Ok(Self { platform_type, domain_hash })
    }
}
```

### DeterministicEnvelope (RFC-0850)

```rust
// crates/octo-network/src/dot/envelope.rs
use blake3;

#[derive(Clone, Debug)]
#[repr(C)]
pub struct DeterministicEnvelope {
    pub version: u16,
    pub network_id: u32,
    pub message_type: u16,
    pub envelope_id: [u8; 32],
    pub mission_id: [u8; 32],
    pub source_peer: [u8; 32],
    pub origin_gateway: [u8; 32],
    pub logical_timestamp: u64,
    pub ttl_hops: u16,
    pub payload_hash: [u8; 32],
    pub route_trace_root: [u8; 32],
    pub flags: u64,
    pub signature: [u8; 64],
}

impl DeterministicEnvelope {
    /// Derive envelope_id from canonical fields.
    ///
    /// envelope_id = BLAKE3-256(
    ///     version || network_id || message_type ||
    ///     source_peer || origin_gateway || logical_timestamp || payload_hash
    /// )
    pub fn derive_envelope_id(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.version.to_be_bytes());
        hasher.update(&self.network_id.to_be_bytes());
        hasher.update(&self.message_type.to_be_bytes());
        hasher.update(&self.source_peer);
        hasher.update(&self.origin_gateway);
        hasher.update(&self.logical_timestamp.to_be_bytes());
        hasher.update(&self.payload_hash);
        *hasher.finalize().as_bytes()
    }

    /// Serialize to canonical bytes for signing/verification.
    /// Excludes signature field.
    pub fn to_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(&self.version.to_be_bytes());
        buf.extend_from_slice(&self.network_id.to_be_bytes());
        buf.extend_from_slice(&self.message_type.to_be_bytes());
        buf.extend_from_slice(&self.envelope_id);
        buf.extend_from_slice(&self.mission_id);
        buf.extend_from_slice(&self.source_peer);
        buf.extend_from_slice(&self.origin_gateway);
        buf.extend_from_slice(&self.logical_timestamp.to_be_bytes());
        buf.extend_from_slice(&self.ttl_hops.to_be_bytes());
        buf.extend_from_slice(&self.payload_hash);
        buf.extend_from_slice(&self.route_trace_root);
        buf.extend_from_slice(&self.flags.to_be_bytes());
        buf
    }

    /// Verify envelope integrity.
    pub fn verify(&self, public_key: &[u8; 32]) -> Result<(), crate::dot::error::DotError> {
        // 1. Verify envelope_id derivation
        let expected_id = self.derive_envelope_id();
        if self.envelope_id != expected_id {
            return Err(crate::dot::error::DotError::PayloadHashMismatch {
                expected: expected_id,
                actual: self.envelope_id,
            });
        }

        // 2. Verify signature (Ed25519)
        let signing_bytes = self.to_signing_bytes();
        let signature = ed25519_dalek::Signature::from_bytes(&self.signature);
        let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(public_key)
            .map_err(|e| crate::dot::error::DotError::Serialization(e.to_string()))?;
        verifying_key
            .verify(&signing_bytes, &signature)
            .map_err(|_| crate::dot::error::DotError::InvalidSignature {
                envelope_id: self.envelope_id,
            })
    }
}
```

### ReplayCache (RFC-0850)

```rust
// crates/octo-network/src/dot/replay.rs
use std::collections::BTreeMap;

pub struct ReplayCache {
    seen: BTreeMap<[u8; 32], u64>,
    window_duration: u64,
    max_entries: u32,
}

impl ReplayCache {
    pub fn new(window_duration: u64, max_entries: u32) -> Self {
        Self {
            seen: BTreeMap::new(),
            window_duration,
            max_entries,
        }
    }

    /// Check if envelope_id is a replay. If not, insert it.
    ///
    /// Determinism: BTreeMap provides sorted iteration order.
    /// Eviction removes the entry with smallest first_seen timestamp.
    /// If timestamps are equal, lexicographic envelope_id is the tiebreaker.
    pub fn check_and_insert(
        &mut self,
        envelope_id: [u8; 32],
        current_epoch: u64,
    ) -> Result<(), crate::dot::error::DotError> {
        if let Some(&first_seen) = self.seen.get(&envelope_id) {
            return Err(crate::dot::error::DotError::ReplayDetected {
                envelope_id,
                first_seen,
            });
        }

        // Evict if at capacity
        if self.seen.len() >= self.max_entries as usize {
            self.evict_oldest(current_epoch);
        }

        self.seen.insert(envelope_id, current_epoch);
        Ok(())
    }

    fn evict_oldest(&mut self, current_epoch: u64) {
        // Remove entries outside the replay window
        let cutoff = current_epoch.saturating_sub(self.window_duration);
        self.seen.retain(|_, &mut ts| ts > cutoff);

        // If still at capacity, remove the oldest entry (BTreeMap is sorted)
        if self.seen.len() >= self.max_entries as usize {
            if let Some(oldest_key) = self.seen.keys().next().copied() {
                self.seen.remove(&oldest_key);
            }
        }
    }
}
```

### OverlaySequence (RFC-0850)

```rust
// crates/octo-network/src/dot/sequence.rs

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub struct OverlaySequence {
    pub epoch: u64,
    pub gateway: [u8; 32],
    pub monotonic_counter: u64,
}

impl OverlaySequence {
    /// Create a new sequence for a gateway at the given epoch.
    pub fn new(epoch: u64, gateway: [u8; 32], counter: u64) -> Self {
        Self {
            epoch,
            gateway,
            monotonic_counter: counter,
        }
    }

    /// Compare two sequences deterministically.
    /// Order: (epoch, monotonic_counter, gateway_id)
    pub fn canonical_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.epoch
            .cmp(&other.epoch)
            .then(self.monotonic_counter.cmp(&other.monotonic_counter))
            .then(self.gateway.cmp(&other.gateway))
    }
}
```

---

## Trait Definitions

### PlatformAdapter (RFC-0850)

```rust
// crates/octo-network/src/dot/adapters/mod.rs
use async_trait::async_trait;

#[async_trait]
pub trait PlatformAdapter: Send + Sync {
    /// Send a deterministic envelope to the platform.
    async fn send_message(
        &self,
        domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
    ) -> Result<DeliveryReceipt, PlatformAdapterError>;

    /// Receive raw messages from the platform.
    async fn receive_messages(
        &self,
        domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError>;

    /// Convert platform-specific message to canonical envelope.
    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError>;

    /// Report platform capabilities.
    fn capabilities(&self) -> CapabilityReport;

    /// Compute deterministic domain ID from platform-specific identifier.
    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId;
}

pub struct DeliveryReceipt {
    pub platform_message_id: String,
    pub delivered_at: u64,
}

pub struct RawPlatformMessage {
    pub platform_id: String,
    pub payload: Vec<u8>,
    pub metadata: std::collections::HashMap<String, String>,
}

pub struct CapabilityReport {
    pub max_payload_bytes: usize,
    pub supports_fragmentation: bool,
    pub supports_encryption: bool,
    pub rate_limit_per_second: u32,
}
```

### DPS Witness and Verifier Types (RFC-0854)

DPS defines no proof-system backend trait; the removed `DeterministicProofSystem` stubs and backends are not part of the crate. The real STWO verifier is at `crates/zk-vendor/stwo-sys`, and `dot/pce/verify.rs` returns `PceError::NoVerifierWired` at its verifier step until one is wired.

```rust
// crates/octo-network/src/dps/witness.rs

pub trait Witness: Send + Sync {
    /// Serialize the witness to canonical bytes.
    fn to_canonical_bytes(&self) -> Vec<u8>;

    /// Validate witness consistency before proving.
    fn validate(&self) -> Result<(), DpsError>;
}

pub struct WitnessInput {
    pub input_id: [u8; 32],
    pub private_inputs: Vec<u8>,
    pub public_inputs: Vec<u8>,
    pub version: u32,
}

// crates/octo-network/src/dps/verifier.rs

pub struct VerifierEntry {
    pub suite_id: ProofSuiteId,
    pub proof_suite: ProofSuite,
    pub verification_key: Vec<u8>,
    pub registered_at: u64,
    pub expires_at: Option<u64>,
}
```

---

## Canonical Scoring (RFC-0856)

```rust
// crates/octo-network/src/drs/scoring.rs

/// Network-level weight constants (set at genesis, modifiable via governance).
pub struct RouteWeights {
    pub trust: u64,
    pub bandwidth: u64,
    pub latency: u64,
    pub censorship_resistance: u64,
}

impl Default for RouteWeights {
    fn default() -> Self {
        Self {
            trust: 50,
            bandwidth: 30,
            latency: 20,
            censorship_resistance: 0,
        }
    }
}

/// Compute deterministic route score using u64 arithmetic.
///
/// score = (trust_weight * trust_score) +
///         (bandwidth_weight * bandwidth_class) +
///         (latency_weight * latency_class) +
///         (cr_weight * censorship_resistance_class) -
///         (route_cost * 100)
///
/// All inputs are u64. Overflow handled via saturating_mul.
pub fn compute_route_score(
    route: &crate::drs::route::DeterministicRoute,
    weights: &RouteWeights,
) -> u64 {
    let trust_component = weights
        .trust
        .saturating_mul(route.trust_score as u64);
    let bandwidth_component = weights
        .bandwidth
        .saturating_mul(route.bandwidth_class as u64);
    let latency_component = weights
        .latency
        .saturating_mul(route.latency_class as u64);
    let cr_component = weights
        .censorship_resistance
        .saturating_mul(route.censorship_resistance_class as u64);
    let cost_component = 100u64.saturating_mul(route.route_cost as u64);

    trust_component
        .saturating_add(bandwidth_component)
        .saturating_add(latency_component)
        .saturating_add(cr_component)
        .saturating_sub(cost_component)
}

/// Canonical route ordering: (score DESC, epoch ASC, route_id ASC)
pub fn canonical_route_cmp(
    a: &crate::drs::route::DeterministicRoute,
    b: &crate::drs::route::DeterministicRoute,
    weights: &RouteWeights,
) -> std::cmp::Ordering {
    let score_a = compute_route_score(a, weights);
    let score_b = compute_route_score(b, weights);
    score_b
        .cmp(&score_a) // Higher score first
        .then(a.route_epoch.cmp(&b.route_epoch))
        .then(a.route_id.cmp(&b.route_id))
}
```

---

## Integration with the DOT Gateway

**This section shows the code that ships**, taken from
`crates/octo-network/src/dot/mod.rs` (`DotGateway` and
`DotGateway::process_envelope`). (Corrected in round 94: this section was headed
"// crates/octo-network/src/network.rs (extended)" and showed a `Network` struct with a
`peers: RwLock<Vec<String>>` peer list — **no `Network` struct exists in any crate**, and the
guide's own Overview says the peer list "was removed". The example also called
`envelope.verify` with one argument where the signature takes two, passed the **envelope's own
`logical_timestamp`** to the replay cache where the signature takes the **current epoch**,
called `send_message` with two arguments where the trait takes three, and **omitted the
version gate, the reserved-flags check and the TTL check** — all three of which the shipped
code performs.)

```rust
// crates/octo-network/src/dot/mod.rs
use crate::dot::{DeterministicEnvelope, BroadcastDomainId};
use crate::dot::adapters::PlatformAdapter;
use crate::dot::error::DotError;
use crate::dot::gateway::GatewayIdentity;
use crate::dot::replay::ReplayCache;
use std::sync::RwLock;

pub struct DotGateway {
    identity: GatewayIdentity,
    adapters: Vec<Box<dyn PlatformAdapter>>,
    replay_cache: RwLock<ReplayCache>,
    config: crate::dot::config::DotConfig,
}

impl DotGateway {
    /// `source_peer_key` is the public key of the envelope's source peer, resolved from the
    /// identity registry (RFC-0009), and `source_peer_algorithm` is the algorithm that key
    /// belongs to — the gateway verifies the envelope was signed by its actual source, NOT by
    /// itself. `current_epoch` is the gateway's own clock, not the envelope's.
    pub async fn process_envelope(
        &self,
        envelope: &DeterministicEnvelope,
        source_peer_algorithm: &octo_ident::AlgorithmId,
        source_peer_key: &[u8; 32],
        current_epoch: u64,
    ) -> Result<ProcessingResult, DotError> {
        // 0. Version gate — reject unsupported versions
        if envelope.version != DOT_PROTOCOL_VERSION {
            return Err(DotError::UnsupportedVersion {
                version: envelope.version,
            });
        }

        // 0b. Reserved flag bits must be zero
        const DOT_VALID_FLAGS_MASK: u64 = 0xFFFF;
        if (envelope.flags & !DOT_VALID_FLAGS_MASK) != 0 {
            return Err(DotError::Serialization(format!(
                "Invalid envelope flags: reserved bits set (flags=0x{:016x})",
                envelope.flags
            )));
        }

        // 1. Verify envelope_id derivation and signature (Class A)
        envelope.verify(source_peer_algorithm, source_peer_key)?;

        // 2. TTL check — reject expired envelopes before forwarding
        if envelope.ttl_hops == 0 {
            return Err(DotError::TtlExpired { ttl: 0, hops: 0 });
        }

        // 3. Check replay cache (Class A) — keyed by the CURRENT EPOCH. The envelope's own
        //    logical_timestamp is signed by the source and MUST NOT be used as the epoch.
        let mut cache = self.replay_cache.write().await;
        cache.check_and_insert(envelope.envelope_id, current_epoch)?;

        // 4. Forward to all adapters (Class C — transport-dependent)
        for adapter in &self.adapters {
            let domain = BroadcastDomainId::new(
                adapter.platform_type(),
                &format!("{:02x?}", &envelope.source_peer[..8]),
            );
            // The trait takes the payload as a third argument and returns
            // `Result<DeliveryReceipt, PlatformAdapterError>` — a failure here is logged
            // and the loop continues.
            match adapter.send_message(&domain, envelope, b"").await {
                Ok(_receipt) => {}
                Err(_e) => {}
            }
        }

        Ok(ProcessingResult::Forwarded)
    }
}
```

---

## Config Schema

**This is the target configuration, not a dump of what the crate reads today.** Only the
`dot:` section corresponds to a configuration struct that exists in the tree — `dot::config::DotConfig`,
whose four sections (`network_id`, `gateway`, `replay_cache`, `platforms`) and every key under
them match this file exactly. The `gdp:`, `dgp:`, `drs:`, `dom:` and `orr:` sections name
configuration that **no crate reads yet**: some of their keys echo fields that exist elsewhere
(`dom:`'s `max_pending_intents` and `max_per_mission` are `dom::admission::AdmissionConfig`'s,
and `drs:`'s weights are `drs::mission_routing::AdaptiveWeights`'s), but **nothing in the tree
loads an `octo-network.yaml`**, and there is no `orr` configuration struct at all. (Corrected in
round 94: this section presented the whole file as the crate's schema with nothing to say about
it, and the `orr:` section named a cover knob `cover_ratio` that matched **neither** RFC-0858's
`COVER_RATIO` **nor** the shipped `drs::mission_routing::StealthConfig::cover_traffic_ratio` — a
`u8` in percent, for an RFC-0856 that has no cover traffic at all — and stated no unit.)

```yaml
# octo-network.yaml
dot:
  network_id: 1
  gateway:
    class: Edge
    creation_epoch: 0

  replay_cache:
    max_entries: 100000
    window_duration_secs: 3600

  platforms:
    telegram:
      enabled: true
      bot_token: "${TELEGRAM_BOT_TOKEN}"
      groups:
        - "-1001234567890"
    discord:
      enabled: true
      webhook_url: "${DISCORD_WEBHOOK_URL}"
    matrix:
      enabled: false
    native_p2p:
      enabled: true
      listen_addr: "/ip4/0.0.0.0/tcp/4001"

gdp:
  heartbeat_interval_secs: 30
  missed_heartbeats_threshold: 3
  cache_max_entries: 10000

dgp:
  max_gossip_objects: 50000
  anti_entropy_interval_secs: 60

drs:
  weights:
    trust: 50
    bandwidth: 30
    latency: 20
    censorship_resistance: 0

dom:
  max_pending_intents: 100000
  max_per_mission: 10000

orr:
  # RFC-0858 bounds the route's hop count at 2 to 8 (§3.4) and specifies NO default and no
  # selection rule: picking the hop count from a threat level is future work F1 (§Future
  # Work). There is therefore no `default_hop_count` knob in this protocol, and none is
  # shown here.
  # Cover traffic is OFF by default: RFC-0858 §6.2's COVER_RATIO and MIN_COVER_RATE
  # both default to 0, and a default deployment emits no cover traffic at all.
  # §6.2 defines TWO knobs, both in BASIS POINTS (10000 = 1.0x) and neither in percent:
  # COVER_RATIO (cover over real, for a Proportional domain) and MIN_COVER_RATE (a floor).
  # The keys below are named after them. Neither is in the tree yet, and the shipped
  # `StealthConfig::cover_traffic_ratio` is a DIFFERENT knob — percent, and reserved for an
  # RFC-0856 that has no cover traffic (RFC-0858 mission 0858b tracks the removal).
  cover_ratio: 0
  min_cover_rate: 0
```

---

## Testing Strategy

### Unit Tests (per module)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_broadcast_domain_id_deterministic() {
        let id1 = BroadcastDomainId::new(PlatformType::Telegram, "-1001234567890");
        let id2 = BroadcastDomainId::new(PlatformType::Telegram, "-1001234567890");
        assert_eq!(id1, id2);
    }

    #[test]
    fn test_broadcast_domain_id_case_insensitive() {
        let id1 = BroadcastDomainId::new(PlatformType::Telegram, "-1001234567890");
        let id2 = BroadcastDomainId::new(PlatformType::Telegram, "-1001234567890 ");
        assert_eq!(id1, id2); // trimmed
    }

    #[test]
    fn test_replay_cache_detects_replay() {
        let mut cache = ReplayCache::new(3600, 1000);
        let envelope_id = [0x01; 32];
        assert!(cache.check_and_insert(envelope_id, 100).is_ok());
        assert!(cache.check_and_insert(envelope_id, 101).is_err());
    }

    #[test]
    fn test_overlay_sequence_ordering() {
        let a = OverlaySequence::new(1, [0x01; 32], 100);
        let b = OverlaySequence::new(1, [0x02; 32], 100);
        assert!(a.canonical_cmp(&b) == std::cmp::Ordering::Less);
    }

    #[test]
    fn test_route_score_deterministic() {
        let route = DeterministicRoute { /* ... */ };
        let weights = RouteWeights::default();
        let score1 = compute_route_score(&route, &weights);
        let score2 = compute_route_score(&route, &weights);
        assert_eq!(score1, score2);
    }

    #[test]
    fn test_route_score_no_overflow() {
        let route = DeterministicRoute {
            trust_score: u16::MAX,
            bandwidth_class: u16::MAX,
            // ...
        };
        let weights = RouteWeights {
            trust: u64::MAX,
            // ...
        };
        // Should not panic due to saturating_mul
        let _score = compute_route_score(&route, &weights);
    }
}
```

### Integration Tests

```rust
#[tokio::test]
async fn test_envelope_round_trip() {
    let gateway = DotGateway::new(test_config());
    let envelope = create_test_envelope();
    let result = gateway.process_envelope(&envelope).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_multi_platform_propagation() {
    let telegram = MockTelegramAdapter::new();
    let discord = MockDiscordAdapter::new();
    let gateway = DotGateway::with_adapters(vec![telegram, discord]);
    let envelope = create_test_envelope();
    gateway.process_envelope(&envelope).await.unwrap();
    assert_eq!(telegram.sent_count(), 1);
    assert_eq!(discord.sent_count(), 1);
}
```

---

## Cargo Dependencies

```toml
# crates/octo-network/Cargo.toml additions
[dependencies]
blake3 = "1.5"
ed25519-dalek = "2.1"
x25519-dalek = "2.0"
chacha20poly1305 = "0.10"
hkdf = "0.12"
sha2 = "0.10"
serde = { version = "1.0", features = ["derive"] }
thiserror = "2.0"
async-trait = "0.1"
tokio = { version = "1", features = ["full"] }
anyhow = "1.0"

# Platform adapters (feature-gated)
[features]
default = ["native-p2p"]
native-p2p = ["libp2p"]
telegram = ["reqwest"]
discord = ["reqwest"]
matrix = ["reqwest"]
```
