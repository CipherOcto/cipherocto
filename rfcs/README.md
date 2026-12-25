# CipherOcto RFCs

**Request for Comments** — Protocol Design Layer

RFCs define **WHAT** must exist before implementation begins.

Inspired by:

- [Rust RFCs](https://github.com/rust-lang/rfcs)
- [Ethereum EIPs](https://eips.ethereum.org/)
- [Internet RFC Process](https://www.rfc-editor.org/)

---

## What is an RFC?

An RFC is a **design specification**, not implementation.

**RFC answers:**

- What are we building?
- What are the constraints?
- What are the interfaces?
- What is the expected behavior?

**RFC does NOT answer:**

- How do we implement it? (→ Missions)
- Who will implement it? (→ Agents/Humans)
- When will it be done? (→ Roadmap)

---

## RFC Lifecycle

```
Draft → Review → Accepted → Final
       → Rejected → Archived
       → Superseded → Archived
       → Deprecated → Archived
```

| Status         | Description                      | Location             |
| -------------- | -------------------------------- | -------------------- |
| **Draft**      | Open for discussion              | `rfcs/0000-title.md` |
| **Review**     | PR submitted, community feedback | PR comment thread    |
| **Accepted**   | Approved, create missions        | `rfcs/XXXX-title.md` |
| **Final**      | Implemented and verified         | `rfcs/XXXX-title.md` |
| **Rejected**   | Declined, record reasoning       | `rfcs/archived/`     |
| **Superseded** | Replaced by newer RFC            | `rfcs/archived/`     |
| **Deprecated** | Still supported but discouraged  | `rfcs/archived/`     |

---

## RFC Template

For the complete template with all required sections, see [RFC-0000-template.md](0000-template.md).

Key sections include:

- Dependencies
- Design Goals
- Determinism Requirements
- Security Considerations
- Adversarial Review
- Economic Analysis
- Compatibility
- Test Vectors
- Version History

```markdown
# RFC-XXXX (Category): [Title]

## Status

Draft | Review | Accepted | Final | Rejected | Superseded | Deprecated

## Summary

One-paragraph overview of the proposal.

## Motivation

Why is this RFC needed? What problem does it solve?

### Use Case Link

Link to the motivating use case in `docs/use-cases/`.

## Specification

Detailed technical specification:

- Data structures
- APIs/interfaces
- Protocols
- Constraints
- Error handling

## Rationale

Why this approach over alternatives?
What trade-offs were made?

## Implementation

Path from RFC to Missions:

- Mission 1: [description]
- Mission 2: [description]
- Mission 3: [description]

## Impact

What does this change?

- Breaking changes?
- Migration path?
- Dependencies?

## Related RFCs

- RFC-XXXX
- RFC-YYYY

## References

Links to external specs, prior art, discussions.
```

---

## RFC Process

### 1. Draft RFC

Create `rfcs/0000-your-title.md` using the template.

```bash
# Start with template
cp rfcs/0000-template.md rfcs/0000-my-proposal.md
```

### 2. Submit for Review

Create PR: `rfcs: RFC-XXXX: [Title]`

Include in description:

- Link to use case (if applicable)
- Summary of change
- Request for reviewers

### 3. Discussion Period

- **Minimum 7 days** for substantial RFCs
- **3 days** for minor clarifications
- All feedback must be addressed

### 4. Decision

**Acceptance Criteria:**

- At least 2 maintainer approvals
- No blocking objections
- Technical soundness verified

**Possible Outcomes:**

| Outcome             | Action                                      |
| ------------------- | ------------------------------------------- |
| **Accepted**        | Renumber to next available, create missions |
| **Rejected**        | Move to `rfcs/archived/` with reasoning     |
| **Request Changes** | Continue discussion, resubmit               |
| **Postpone**        | Not now, keep in `rfcs/` as Draft           |

### 5. Implementation

Once accepted:

1. RFC is numbered (e.g., `0001`)
2. Missions created in `missions/open/`
3. Agents/humans claim missions
4. PRs reference RFC

---

## RFC Numbering (Category-Based System)

```
0000-0099: Process/Meta (governance, mission, architecture)
0100-0199: Numeric (DFP, DQA, DNT, crypto, linear algebra)
0200-0299: Storage (vector-SQL, persistence)
0300-0399: Retrieval (RAG, vector search, query routing)
0400-0499: Agents (runtime, memory, reasoning, orgs)
0500-0599: AI Execution (VM, transformers, MoE, training)
0600-0699: Proof Systems (verification, consensus, aggregation)
0700-0799: Consensus (sharding, DAG, DA)
0800-0899: Networking (P2P, hardware registry)
0900-0999: Economics (markets, tokenomics)
```

---

## RFC Index by Category

### Process & Meta (RFC-0000-0099)

| RFC                     | Title                             | Status   | Description                                                                                                       |
| ----------------------- | --------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------- |
| RFC-0000 (Process/Meta) | CipherOcto Architecture Overview  | Draft    | System architecture                                                                                               |
| RFC-0001 (Process/Meta) | Mission Lifecycle                 | Accepted | Mission framework                                                                                                 |
| RFC-0002 (Process/Meta) | Agent Manifest Specification      | Accepted | Agent definition                                                                                                  |
| RFC-0003 (Process/Meta) | Deterministic Execution Standard  | Draft    | Core determinism requirements                                                                                     |
| RFC-0004 (Process/Meta) | Implementation Roadmap            | Draft    | Phased implementation plan                                                                                        |
| RFC-0011-x (Process)    | Wallet Store Identity Substrate   | Draft    | `WalletStore`, the unlock split, and the `OctoCliError` slots 92-94                                               |
| RFC-0009-A1 (Process)   | The V2 Bundle Is Not A Credential | Draft    | Restore the v1 macaroon wire as the mint response payload; the V2 bundle describes a capability without being one |

> **This table is not a complete index of the RFC-0011 family.** RFC-0011 and its
> amendments `-a` through `-w` are accepted and unindexed here, so the absence of a
> row for one of them is not evidence that it does not exist. RFC-0011-x is listed
> because it is the newest and its two companion missions reference it by name. Closing
> the rest of the family is its own task and is deliberately not bundled into the
> registration of one draft.

### Numeric (RFC-0100-0199)

| RFC                | Title                                       | Status     | Description                                                     |
| ------------------ | ------------------------------------------- | ---------- | --------------------------------------------------------------- |
| RFC-0102 (Numeric) | Wallet Cryptography                         | Accepted   | Wallet security and key management                              |
| RFC-0104 (Numeric) | Deterministic Floating-Point (DFP)          | Draft      | Deterministic floating-point types                              |
| RFC-0105 (Numeric) | Deterministic Quant Arithmetic (DQA)        | Draft      | Quantized arithmetic types                                      |
| RFC-0106 (Numeric) | Deterministic Numeric Tower (DNT)           | Superseded | Replaced by 0110-0115 (Track B)                                 |
| RFC-0107 (Numeric) | Deterministic Transformer Circuit           | Draft      | Transformer circuit design                                      |
| RFC-0108 (Numeric) | Deterministic Training Circuits             | Draft      | Training circuit design                                         |
| RFC-0109 (Numeric) | Deterministic Linear Algebra Engine         | Draft      | Vector/matrix operations                                        |
| RFC-0110 (Numeric) | Deterministic BIGINT                        | Accepted   | Arbitrary-precision integers                                    |
| RFC-0111 (Numeric) | Deterministic DECIMAL                       | Draft      | Extended precision decimals (i128)                              |
| RFC-0112 (Numeric) | Deterministic Vectors (DVEC)                | Draft      | Vector operations for AI inference                              |
| RFC-0113 (Numeric) | Deterministic Matrices (DMAT)               | Draft      | Matrix operations for linear algebra                            |
| RFC-0114 (Numeric) | Deterministic Activation Functions          | Accepted   | ReLU, Sigmoid, Tanh for ML                                      |
| RFC-0115 (Numeric) | Deterministic Tensors (DTENSOR)             | Planned    | N-dimensional tensors (Phase 4)                                 |
| RFC-0116 (Numeric) | Unified Deterministic Execution Model       | Draft      | Unified execution framework                                     |
| RFC-0126 (Numeric) | Deterministic Canonical Serialization (DCS) | Accepted   | Cross-language deterministic serialization for consensus        |
| RFC-0127 (Numeric) | DCS Blob Amendment                          | Accepted   | Adds Blob as first-class DCS type with schema-driven dispatcher |

### Storage (RFC-0200-0299)

| RFC                  | Title                                    | Status   | Description                                                  |
| -------------------- | ---------------------------------------- | -------- | ------------------------------------------------------------ |
| RFC-0200 (Storage)   | Production Vector-SQL Storage            | Draft    | Vector storage with SQL interface                            |
| RFC-0201 (Storage)   | Binary BLOB Type for Hash Storage        | Accepted | Native blob type for crypto hashes                           |
| RFC-0202-A (Storage) | Stoolap BIGINT and DECIMAL Core Types    | Accepted | DataType, Value, SQL parsing, VM dispatch for BigInt/Decimal |
| RFC-0202-B (Storage) | BIGINT and DECIMAL Conversions           | Draft    | BIGINT↔DQA, BIGINT↔DECIMAL, DECIMAL↔DQA conversions          |
| RFC-0204 (Storage)   | Expression Compiler Aggregate Resolution | Accepted | SUM/COUNT/AVG/MIN/MAX inside MVCC transactions               |

### Retrieval (RFC-0300-0399)

| RFC                  | Title                                   | Status | Description                         |
| -------------------- | --------------------------------------- | ------ | ----------------------------------- |
| RFC-0300 (Retrieval) | Verifiable AI Retrieval                 | Draft  | Deterministic retrieval foundations |
| RFC-0301 (Retrieval) | Retrieval Architecture & Read Economics | Draft  | Retrieval system design + economics |
| RFC-0302 (Retrieval) | Retrieval Gateway & Query Routing       | Draft  | Query routing layer                 |
| RFC-0303 (Retrieval) | Deterministic Vector Index (HNSW-D)     | Draft  | ANN index                           |
| RFC-0304 (Retrieval) | Verifiable Vector Query Execution       | Draft  | Query layer                         |

### Agents (RFC-0400-0499)

| RFC               | Title                                     | Status | Description                            |
| ----------------- | ----------------------------------------- | ------ | -------------------------------------- |
| RFC-0410 (Agents) | Verifiable Agent Memory                   | Draft  | Agent memory with cryptographic proofs |
| RFC-0411 (Agents) | Knowledge Market & Verifiable Data Assets | Draft  | Data ownership and trading             |
| RFC-0412 (Agents) | Verifiable Reasoning Traces               | Draft  | Agent reasoning verification           |
| RFC-0413 (Agents) | State Virtualization for Massive Scaling  | Draft  | Virtualized state for agents           |
| RFC-0414 (Agents) | Autonomous Agent Organizations            | Draft  | Agent governance structures            |
| RFC-0415 (Agents) | Alignment & Control Mechanisms            | Draft  | Agent safety and control               |
| RFC-0416 (Agents) | Self-Verifying AI Agents                  | Draft  | Agents that verify themselves          |
| RFC-0450 (Agents) | Verifiable Agent Runtime (VAR)            | Draft  | Agent execution                        |

### AI Execution (RFC-0500-0599)

| RFC                     | Title                                | Status | Description                                  |
| ----------------------- | ------------------------------------ | ------ | -------------------------------------------- |
| RFC-0520 (AI Execution) | Deterministic AI Virtual Machine     | Draft  | VM for AI model execution                    |
| RFC-0521 (AI Execution) | Verifiable Large Model Execution     | Draft  | Large model verification                     |
| RFC-0522 (AI Execution) | Mixture-of-Experts                   | Draft  | MoE architecture for decentralized inference |
| RFC-0523 (AI Execution) | Scalable Verifiable AI Execution     | Draft  | Unified scalable execution                   |
| RFC-0550 (AI Execution) | Verifiable RAG Execution (VRE)       | Draft  | RAG pipelines                                |
| RFC-0555 (AI Execution) | Deterministic Model Execution Engine | Draft  | Transformer execution                        |

### Proof Systems (RFC-0600-0699)

| RFC                      | Title                                    | Status | Description                           |
| ------------------------ | ---------------------------------------- | ------ | ------------------------------------- |
| RFC-0615 (Proof Systems) | Probabilistic Verification Markets       | Draft  | Market for probabilistic verification |
| RFC-0616 (Proof Systems) | Proof Market & Hierarchical Inference    | Draft  | Distributed inference + proof market  |
| RFC-0630 (Proof Systems) | Proof-of-Inference Consensus             | Draft  | Consensus for inference results       |
| RFC-0631 (Proof Systems) | Proof-of-Dataset Integrity               | Draft  | Dataset integrity verification        |
| RFC-0650 (Proof Systems) | Proof Aggregation Protocol               | Draft  | Aggregating proofs efficiently        |
| RFC-0651 (Proof Systems) | Proof Market & Hierarchical Verification | Draft  | Verification layer                    |

### Consensus (RFC-0700-0799)

| RFC                  | Title                        | Status | Description                  |
| -------------------- | ---------------------------- | ------ | ---------------------------- |
| RFC-0740 (Consensus) | Sharded Consensus Protocol   | Draft  | Sharded blockchain consensus |
| RFC-0741 (Consensus) | Parallel Block DAG           | Draft  | DAG-based block structure    |
| RFC-0742 (Consensus) | Data Availability & Sampling | Draft  | DAS protocol                 |

### Networking (RFC-0800-0899)

| RFC                       | Title                                                    | Status   | Description                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| ------------------------- | -------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0843 (Networking)     | OCTO-Network Protocol                                    | Draft    | Network protocol specification                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0845 (Networking)     | Hardware Capability Registry                             | Draft    | Hardware capability tracking                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0850 (Networking)     | Deterministic Overlay Transport (DOT)                    | Accepted | DOT envelope format, broadcast domain IDs, native P2P                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| RFC-0850ab-a (Networking) | Telegram Auth Onboarding                                 | Accepted | TDLib-based adapter onboarding (operator side)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0850p-a (Networking)  | WhatsApp Auth Onboarding                                 | Accepted | WhatsApp Web multi-account operator side, `GroupConfig`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| RFC-0850p-c (Networking)  | Transport Group Binding Ceremony                         | Accepted | `GroupBinding`, `GroupState`, BIND/REBIND/UNBIND envelopes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0850p-d (Networking)  | DC-Initiated Transport Group Creation & Invite           | Draft    | CGROUP/INVITE/UNBIND_ALL envelopes; DC creates new groups                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0850p-e (Networking)  | Kick & Platform Membership Change Detection              | Draft    | SELF_KICKED/KICK_DETECTED/REJOIN envelopes; closes E2E IS-5.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0850p-f (Networking)  | Transport Group Decommission                             | Draft    | UNBIND_ALL_DONE/AUDIT envelopes; DC rotation handover (early)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0851 (Networking)     | Gateway Discovery Protocol                               | Accepted | Gateway peer discovery and capability advertisement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0851p-a (Networking)  | Network Bootstrap Protocol                               | Accepted | Initial node bootstrap and seed authority                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0852 (Networking)     | Deterministic Gossip Protocol                            | Draft    | Gossip-based message propagation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| RFC-0853 (Networking)     | Overlay Cryptography                                     | Draft    | Signatures, commitments, encrypted payloads                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0854 (Networking)     | Deterministic Proof Substrate                            | Accepted | Proof substrate abstraction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0854p-a (Networking)  | Verification Key Lifecycle                               | Accepted | `VkRecord`/`VkManifest` codecs, `vk_root` Merkle commitment, signed rotation and revocation, `VkManifest = 0x0009` carrier                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0854p-b (Networking)  | Verification Key Lifecycle — Follow-on                   | Draft    | Creator-signed `VkSigningContext`, `VkManifestFetch = 0x000A`, `vk_roots_root`, threshold format `0x0002`, STWO admission check                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RFC-0855 (Networking)     | Mission Overlay Networks                                 | Accepted | Mission lifecycle, `MissionDescriptor`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0855p-b (Networking)  | Mission Coordinator Lifecycle                            | Accepted | `CoordinatorLifecycle` and `CoordinatorRecord`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0855p-c (Networking)  | DomainCoordinator Role                                   | Accepted | DC authority, slash codes, mission-scoped envelopes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0855p-d (Networking)  | Sub-Domain / Sub-Group Nesting                           | Draft    | New `CreateSubGroupEnvelope` envelope variant (subtype `b"CGSB"`) carrying a `SubGroupExtension` payload; sub-DC delegation                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0855p-e (Networking)  | HandoverRequest Envelope & Coordinator Term Handover     | Draft    | HANDOVER_REQUEST/ACK/DONE envelopes; slash tally transfer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0856 (Networking)     | Deterministic Route Selection                            | Draft    | Route selection algorithm                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0857 (Networking)     | Deterministic Overlay Mempool                            | Draft    | Mempool for overlay envelopes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0858 (Networking)     | Onion Relay Routing                                      | Accepted | Privacy-preserving onion routing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| RFC-0859 (Networking)     | Proof-Carrying Envelopes                                 | Draft    | Envelopes with attached proofs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0860 (Networking)     | Proof-of-Relay (PoRelay)                                 | Accepted | Cryptographic proof of relay participation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0861 (Networking)     | CoordinatorAdmin Adapter Contract Refinements            | Accepted | Closes 11 R1 findings deferred from R20/R21: capability honesty, validation, error semantics                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0863 (Networking)     | General-Purpose Network Integration (`octo-transport`)   | Accepted | `NetworkSender` trait, `PlatformAdapterBridge`, `NodeTransport` — serves all 27+ use cases                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0870 (Networking)     | Distributed Quota Router Network                         | Accepted | Mesh of quota router nodes: provider capacity gossip, request forwarding, peer scoring, announce/HMAC contract (amended §2.2: borsh announce body in the Layer 1 substrate, secret-derived network key, per-namespace announce payload kind)                                                                                                                                                                                                                                                                                                               |
| RFC-0871 (Networking)     | Specialized Node Protocol Envelope                       | Accepted | Unified `NodeEnvelope` for all specialized nodes (quota router, identity resolver, reputation anchor, capability issuer, market node, wallet); DID-bound, 128-bit `PayloadKindId` UUID, `Vec<Authorization>`, replay defense; 7-round adversarial review (R7 DRY)                                                                                                                                                                                                                                                                                          |
| RFC-0872 (Networking)     | Specialized Node Identity Forms and Response Envelope    | Accepted | Names the three identity representations a specialized node carries (node id / signature-form DID / canonical DID) and the field each one travels in; defines the join between them and the direction it runs (invertible for the signature form, non-invertible for the canonical form); specifies the response-envelope construction rules (recipient, nonce, expiry, authorization, payload kind) and the response-kind pairing; five adversarial review rounds, DRY                                                                                    |
| RFC-0873 (Networking)     | DID String Forms — One Identity Form and a Migration     | Accepted | Elects the RFC-0010 canonical DID as the single identity form, reserves the signature form for envelope signature fields, retires the two legacy hex DID forms, and specifies the per-artifact migration for every store, index and primary key that holds a DID                                                                                                                                                                                                                                                                                           |
| RFC-0874 (Networking)     | The DID Forms Are Told Apart by Shape                    | Accepted | Amends RFC-0873: the forms are discriminated by SHAPE, not by prefix — a legacy hex DID whose payload starts with `b` is no longer swallowed by the base32 refusal; the retired base32 spelling is refused by name; the identity comparison becomes fallible (`identity_dids_equal_checked`); two adversarial review rounds, 35 findings, all closed                                                                                                                                                                                                       |
| RFC-0875 (Networking)     | The Node's Envelope Path Runs the Dispatcher's Check Set | Accepted | The substrate's dispatcher runs the full acceptance check set (TTL ceiling, expiry, served kind, recipient, replay, nonce, authorization) and NO production node called it — the four specialized nodes called `verify_all()` only, so no node enforced the TTL, the expiry, the recipient, the replay window or the nonce window. The check set becomes an additive `admit` step every node's envelope path runs; the replay reservation becomes atomic; an empty authorization vector is refused. Two adversarial review rounds, 36 findings, all closed |
| RFC-0876 (Networking)     | A Request Names Its Recipient by Its Canonical DID       | Accepted | Adds `RecipientRef::Named(WireDid)` — a request may name one recipient by the canonical DID it derives from the node id, which a peer holding only a name could not previously express; the receiver accepts it for requests only, and the sender gains a resolution obligation. Accepted as a coupled pair with RFC-0875 (each amends the other). Two adversarial review rounds, 33 findings, all closed                                                                                                                                                  |

### Economics (RFC-0900-0999)

| RFC                   | Title                                                               | Status              | Description                                                                                                                                                                                                                |
| --------------------- | ------------------------------------------------------------------- | ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0900 (Economics)  | AI Quota Marketplace Protocol                                       | Accepted            | Marketplace for AI compute quotas                                                                                                                                                                                          |
| RFC-0901 (Economics)  | Quota Router Agent                                                  | Draft               | Agent for routing requests                                                                                                                                                                                                 |
| RFC-0909 (Economics)  | Deterministic Quota Accounting                                      | Final               | Deterministic quota accounting                                                                                                                                                                                             |
| RFC-0910 (Economics)  | Pricing Table Registry                                              | Accepted (v31)      | Versioned immutable pricing tables                                                                                                                                                                                         |
| RFC-0918 (Economics)  | Inference Task Market                                               | Accepted            | Per-model inference-task marketplace substrate                                                                                                                                                                             |
| RFC-0919 (Economics)  | Stoolap Partial Indexes                                             | Planned             | `CREATE INDEX ... WHERE` support                                                                                                                                                                                           |
| RFC-0950 (Economics)  | Agent Mission Marketplace (AMM)                                     | Archived Superseded | Subsumed by RFC-0960 + RFC-0959 + RFC-0957 (grand-design family, Accepted 2026-07-23 / 2026-08-04)                                                                                                                         |
| RFC-0955              | Model Liquidity Layer                                               | Accepted 2026-07-27 | Tokenized AI models (canonical: 4 asset types, multi-owner, 5-way split, liquidity pools, governance)                                                                                                                      |
| RFC-0955-R1           | Reputation Anchoring (Amendment)                                    | Accepted 2026-07-27 | On-chain reputation anchoring binding; requires RFC-0968 (also Accepted)                                                                                                                                                   |
| RFC-0956 (Economics)  | Model Liquidity Layer (MLL) v2                                      | Archived Superseded | Simplified models-only v2 superseded by RFC-0955 + RFC-0957 (2026-05-16)                                                                                                                                                   |
| RFC-0957 (Economics)  | Capability Token Format (Macaroon v1)                               | Accepted            | Capability tokens: bearer + caveat; 23-variant Constrain Set                                                                                                                                                               |
| RFC-0957-A1           | Holder Registry + Catalog Storage (Amendment)                       | Accepted 2026-08-02 | On-chain holder registry + cross-DC catalog storage (in-place amendment to RFC-0957)                                                                                                                                       |
| RFC-0959 (Economics)  | Ask Settlement Chain (Independent)                                  | Accepted 2026-08-04 | Per-Ask settlement receipts; independent from RFC-0126 settlement carrier                                                                                                                                                  |
| RFC-0959-A1           | Market Delivery Envelope (Amendment)                                | Accepted 2026-08-02 | Market-side DeliveryEnvelope format (in-place amendment to RFC-0959)                                                                                                                                                       |
| RFC-0960 (Economics)  | Grand Design — Vaults, Capabilities, Reservations                   | Accepted (v2.0)     | Umbrella architecture: 4 primitives (Vault, Capability, Reservation, Settlement) over 7 RFC stack (0961/0962/0963/0964/0965/0967)                                                                                          |
| RFC-0961 (Economics)  | CIPHERO_SQL — Deterministic SQL Dialect                             | Accepted            | Strategic reframe (v2.0): deterministic SQL spec for cipherocto-side persistence + cross-DC federation                                                                                                                     |
| RFC-0962 (Economics)  | ExecutionEnvelope — DB Transaction Object                           | Accepted            | `ExecutionEnvelope` as database transaction object over RFC-0862 stoolap sync layer                                                                                                                                        |
| RFC-0963 (Economics)  | Resource Shard Routing                                              | Accepted            | Strategic reframe (v2.0): shard routing over `ExecutionEnvelope`                                                                                                                                                           |
| RFC-0964 (Economics)  | Constraint Encoding Standard                                        | Accepted            | 23-variant Constraint Set catalog + encoding (per RFC-0957 §caveats)                                                                                                                                                       |
| RFC-0965 (Economics)  | Capability Extension Format (Caveat DSL)                            | Accepted            | Caveat extension type-set for RFC-0957                                                                                                                                                                                     |
| RFC-0967 (Economics)  | Policy Object Graph                                                 | Accepted            | Separable authorization policy: policy_ref + caveat + PolicyGraph                                                                                                                                                          |
| RFC-0968              | Reputation Registry                                                 | Accepted            | Reputation registry (353 KB; canonical reputation substrate)                                                                                                                                                               |
| RFC-0969 (Economics)  | Dual-Pipeline Authorization                                         | Accepted 2026-08-02 | Legacy bearer + capability dual-pipeline authorization (RFC-0969)                                                                                                                                                          |
| RFC-0972 (Economics)  | Capability `root_id` Derivation Reconciliation                      | Draft               | In-place amendment to RFC-0957 §Mint: spec reconciles to the implemented `root_id` form (no wire change)                                                                                                                   |
| RFC-0970 (Networking) | Forwarding-Hop Authorization Envelope                               | Accepted 2026-08-02 | Forwarding-hop authorization envelope form                                                                                                                                                                                 |
| RFC-0971 (Networking) | Destination-Node Role Consolidation                                 | Accepted 2026-08-02 | Consolidates destination-node roles                                                                                                                                                                                        |
| RFC-0973 (Economics)  | Pluggable Proof Attestation for Capabilities                        | Accepted            | Attestation strategy trait + fail-closed registry in `octo-wallet`; operator-selected acceptance set; two reference strategies                                                                                             |
| RFC-0975 (Networking) | The Key Travels — the protocols that carry the holder's key         | Accepted 2026-11-28 | The protocol half: the mint, paid-query, revocation and settlement payloads carry the holder's key and proof, the ledger's write and drain APIs take a derived identity, and the artifacts are migrated. Requires RFC-0976 |
| RFC-0976 (Networking) | The Derived Identity — a DID that cannot be built from a string     | Accepted 2026-11-28 | The substrate half: the derived identity, the key-holder proof over a DCS body, the unverified marker, and the gate that fails the build on an asserted identity string. Retires RFC-0873's fallback DID                   |
| RFC-0977 (Networking) | The Propagation Model — the row and the authority                   | Accepted 2026-11-29 | One channel: the row carries the state and the authority. The registry is insert-only, and a revocation is a signed, content-addressed event row. The substrate's apply requirements are stated as blocking prerequisites  |
| RFC-0978 (Networking) | The Replicated Apply Contract — what a peer must believe            | Accepted 2026-12-03 | The substrate's apply contract in full: thirty requirements closing thirty-nine defects - keyed, ordered, atomic, idempotent, with a contiguous watermark and a checked row's authority                                    |
| RFC-0979 (Networking) | Operational Key Derivation — a root key that outlives what it signs | Draft 2026-12-10    | The labelled derivation that turns an identity's root key into a rotatable operational key, so a DID outlives the keys that sign for it. Requires RFC-0853                                                                 |
| RFC-0986 (Economics)  | Marketplace Fund Custody and Escrow Settlement                      | Draft               | Custody boundary, purchase and dispute state machines, ledger invariants and settlement preconditions for a marketplace that holds buyer funds                                                                             |

### Archived

| RFC                  | Title                           | Status                                                                       |
| -------------------- | ------------------------------- | ---------------------------------------------------------------------------- |
| RFC-0103 (Storage)   | Unified Vector-SQL Storage      | Superseded by RFC-0200 (Storage)                                             |
| RFC-0106 (Numeric)   | Deterministic Numeric Tower     | Superseded by 0110-0115                                                      |
| RFC-0950 (Economics) | Agent Mission Marketplace (AMM) | Superseded by RFC-0960 + RFC-0959 + RFC-0957 (grand-design family, Accepted) |
| RFC-0956 (Economics) | Model Liquidity Layer (MLL) v2  | Superseded by RFC-0955 + RFC-0957 (simplified models-only v2; 2026-05-16)    |

---

## RFC Folder Structure

RFCs are organized by status and category per the BLUEPRINT:

```
rfcs/
├── draft/
│   ├── process/       (0000-0099)
│   ├── numeric/       (0100-0199)
│   ├── storage/      (0200-0299)
│   ├── retrieval/    (0300-0399)
│   ├── agents/       (0400-0499)
│   ├── ai-execution/ (0500-0599)
│   ├── proof-systems/(0600-0699)
│   ├── consensus/    (0700-0799)
│   ├── networking/   (0800-0899)
│   └── economics/    (0900-0999)
├── planned/
│   ├── process/
│   ├── numeric/
│   ├── proof-systems/
│   └── economics/
├── accepted/
├── final/
└── archived/
```

See [docs/BLUEPRINT.md](../docs/BLUEPRINT.md) for the full specification.

```
Determinism Standard (RFC-0003 Process/Meta) ← Foundation
        ↓
Numeric Foundation (RFC-0104/0105 DFP/DQA)
        ↓
BIGINT & DECIMAL (RFC-0110/0111)
        ↓
Vectors & Matrices (RFC-0112/0113)
        ↓
Activation Functions (RFC-0114)
        ↓
Linear Algebra (RFC-0109 Numeric)
        ↓
Vector Index (RFC-0303 Retrieval) → Vector Storage (RFC-0200 Storage)
        ↓
Vector Query (RFC-0304 Retrieval)
        ↓
RAG Execution (RFC-0550 AI Execution)
        ↓
Agent Runtime (RFC-0450 Agents)
        ↓
Mission Marketplace (RFC-0960 Grand Design + RFC-0959 Settlement + RFC-0957 Capability Tokens)
        ↓
Proof Verification (RFC-0651 Proof Systems)
        ↓
Model Execution (RFC-0555 AI Execution)
        ↓
Model Liquidity (RFC-0955 Economics)
```

---

## Submitting an RFC

**Before writing an RFC:**

1. Check `docs/use-cases/` for motivation
2. Search existing RFCs for similar work
3. Discuss in issue/forums first (optional but recommended)

**When to write an RFC:**

- ✓ New protocol feature
- ✓ Breaking change
- ✓ New agent capability
- ✓ Architecture change
- ✓ Standard/specification

**When NOT to write an RFC:**

- ✗ Bug fixes (just fix them)
- ✗ Documentation improvements
- ✗ Internal refactoring
- ✗ Test additions

---

## RFC Review Guidelines

**For Reviewers:**

- Focus on technical merit
- Consider long-term implications
- Suggest alternatives if concerns
- Explain reasoning for objections

**For Authors:**

- Address all feedback
- Update spec based on discussion
- Withdraw if consensus impossible
- Be willing to compromise

---

## FAQ

### Q: Can I implement without an RFC?

A: Only for bug fixes, docs, tests. New features require RFC.

### Q: How long does RFC review take?

A: Plan for 2-4 weeks including discussion and revisions.

### Q: Can RFCs be changed after acceptance?

A: Minor clarifications: yes. Major changes: new RFC.

### Q: What if my RFC is rejected?

A: It's archived with reasoning. You can revise and resubmit.

### Q: Do agents participate in RFCs?

A: Agents can provide input, but humans accept/reject.

---

**See [`BLUEPRINT.md`](../docs/BLUEPRINT.md) for how RFCs fit into the overall governance flow.**
