# The CipherOcto Blueprint

**How ideas become protocol reality.**

This is not documentation. This is process architecture.

---

## Philosophy

CipherOcto is not a repository. It is a protocol for autonomous intelligence collaboration.

Most open-source projects organize files. Successful protocols organize **decision flow**.

This Blueprint defines how work flows through CipherOcto—from idea to protocol evolution.

---

## The Core Separation

We maintain four distinct layers that must never mix:

| Layer         | Purpose     | Question | Blockchain Analogy      |
| ------------- | ----------- | -------- | ----------------------- |
| **Research**  | Feasibility | CAN WE?  | Technical Investigation |
| **Use Cases** | Intent      | WHY?     | Ethereum Vision         |
| **RFCs**      | Design      | WHAT?    | EIPs                    |
| **Missions**  | Execution   | HOW?     | Implementation          |

**Mix these layers and governance breaks.**

> **Terminology Note:** "Use Cases" and "Missions" are always capitalized when referring to the formal artifact types. Lowercase "use case" or "mission" refers to general concepts.

---

## What Is the Source of Truth

Two sources, and they answer different questions. Confusing them is the most
expensive mistake available in review, because it looks like rigour.

| Source          | Answers                    | Authoritative for                                            |
| --------------- | -------------------------- | ------------------------------------------------------------ |
| **Source code** | What the tree does **now** | Every claim about the present state                          |
| **The RFC**     | What the tree **must** do  | Every requirement, including one that no code implements yet |

**A requirement with no implementation is not an unsupported claim.** It is the
RFC doing its job. The absence of code is the gap the RFC exists to close, never
evidence against the requirement.

The contracting rule therefore has an object, and the object is narrow:

- **Contract** a claim that asserts the tree _does_ something it does not. A
  descriptive sentence contradicted by source is deleted.
- **Never contract** a requirement that specifies something the tree _should_ do
  and does not. Deleting that inverts the purpose of an RFC.

### When a requirement has no carrier

A requirement whose enforcement point does not exist is not a reason to record it
as an open question and stop. **Record the gap, then close it: write the RFC that
specifies the missing surface.** The lifecycle transition needs no approval —
`Planned → Draft → Accepted` is the ordinary path. A mission is not the only way
to spawn work, and it is not the first one.

**The mission rule no longer stands in the way, and it never should have.** §What
requires an RFC, and what does not now splits missions by whether they create
normative surface. A mission whose deliverable **is** the missing Draft is
RFC-free by construction — requiring an Accepted RFC for the mission that writes
the RFC would be circular, which is the shape this section's own correction below
ran into.

**The transition needs no approval; an agent initiating one does.** §Agent
Participation Model lists `Initiate RFCs` under what agents cannot do, with the
reason "Requires human approval", and its §RFC Initiation allows an agent to
draft "based on human-provided requirements". So the sentence above is a fact
about the lifecycle, not a licence: an agent that drafts an RFC without the
human's intent has broken a rule even though the Draft itself is a legitimate
state. The two are easy to conflate, and conflating them is how a process
constraint gets written down as absent.

> **A claim this section once made, and why it was wrong.** An earlier version
> asserted that a Draft cannot spawn the work that closes its own gap. That was
> inferred from the mission rule `Missions REQUIRE an approved RFC`, and the tree
> contradicted it twice over: `missions/claimed/0979-operational-key-derivation.md`
> is a mission whose RFC is a Draft, and 7 open missions name no RFC at all. The inference was also beside the point — the action available was to
> draft the missing RFC, which needs no lifecycle approval. A constraint that
> sounds structural is worth checking against the tree before it is written down
> as a rule, **and against the rest of the document that states it**. The rule
> itself has since been corrected to match: see §What requires an RFC, and what
> does not.

**A named carrier is a claim about the tree.** Before deferring work to a mission
or to another RFC, read that artifact's actual scope and confirm it carries the
work. A deferral that reads like a plan is worse than no deferral, because it is
invisible — the gap looks owned when it is not.

### The failure that produced this section

RFC-0979 specifies a derivation whose output no dispatcher can admit: no code
path publishes a verification method, `DidDocument` carries no authorization
field, and `check_key_binding` admits a signing key only when it is an unrevoked
verification method of the identity's document.

The gap was recorded as open questions inside the Draft, and Q5 named mission
`0010-verification-relationships-and-key-rotation` as "the natural carrier".
**That claim was never checked.** Mission 0010's scope is the document _shape_ —
verification relationships, key epoch and successor linkage, raising the method
bound, keeping the DID stable. It contains no producer, no proof-carrying
registration request, no authorization field and no writer-to-identity binding
check, and its own text says it was filed rather than attempted because the
decision belongs in an RFC amendment nobody had written.

The chain was therefore RFC-0979 → mission 0010 → an unwritten RFC amendment →
nothing. Ten review rounds then corrected prose about a mechanism that had never
been specified, while the derivation itself — byte-exact and independently
recomputed in every round — stayed unusable, and RFC-0981's D4b and RFC-0982's
promotion condition stayed blocked on RFC-0979 being accepted.

**The surface is now specified, as RFC-0983.** It is a Draft, so the gap is
named and designed rather than closed: nothing in the tree publishes a
verification method yet. Writing it produced two things the review rounds had
not. The first was the mechanism itself — a proof-carrying document write,
authorized by the root key and discharged at the storage boundary, reusing
RFC-0975's existing proof construction rather than inventing a second one. The
second was a defect nobody had found in ten rounds: **a verification method has
no field that can carry `key_epoch`**, and `VerificationMethodId` is a
non-reversible UUIDv5, so RFC-0979's "MUST NOT reuse a retired epoch" was
unverifiable even for the epochs it retains. A round that reads an RFC's prose
cannot find that; only writing the surface that would have to satisfy the prose
can.

---

## Governance Stack

```
┌─────────────────────────────────────────────────────────────┐
│                     Idea Emerges                             │
└──────────────────────────┬──────────────────────────────────┘
                           │
                           ▼
┌─────────────────────────────────────────────────────────────┐
│  1️⃣ USE CASES — Intent Layer                               │
│  Location: docs/use-cases/                                  │
│                                                             │
│  Defines:                                                   │
│  - Problems to solve                                        │
│  - Narratives and motivation                                │
│  - Architectural direction                                  │
│                                                             │
│  Characteristics:                                           │
│  - Long-lived                                               │
│  - Descriptive                                              │
│  - Non-actionable                                            │
└──────────────────────────┬──────────────────────────────────┘
                           │
                           ▼
┌─────────────────────────────────────────────────────────────┐
│  2️⃣ RFCs — Protocol Design Layer                           │
│  Location: rfcs/                                            │
│                                                             │
│  Defines:                                                   │
│  - Specifications                                          │
│  - Constraints                                              │
│  - Interfaces                                               │
│  - Expected behavior                                        │
│                                                             │
│  Examples:                                                  │
│  - RFC-0001: Mission Lifecycle                              │
│  - RFC-0002: Agent Manifest Spec                            │
│  - RFC-0003: Deterministic Execution Standard                      │
│                                                             │
│  Answer: "What must exist before implementation?"           │
└──────────────────────────┬──────────────────────────────────┘
                           │
                           ▼
┌─────────────────────────────────────────────────────────────┐
│  3️⃣ MISSIONS — Execution Layer                             │
│  Location: missions/                                        │
│                                                             │
│  A mission is a claimable unit of work.                     │
│  - Never conceptual                                         │
│  - Always executable                                         │
│  - Created ONLY after: Use Case → RFC → Mission             │
└──────────────────────────┬──────────────────────────────────┘
                           │
                           ▼
┌─────────────────────────────────────────────────────────────┐
│  4️⃣ AGENTS — Execution Actors                              │
│  Location: agents/                                          │
│                                                             │
│  Agents do NOT decide direction.                            │
│  They implement Missions derived from RFCs.                 │
│  This prevents AI chaos.                                    │
└──────────────────────────┬──────────────────────────────────┘
                           │
                           ▼
┌─────────────────────────────────────────────────────────────┐
│  5️⃣ ROADMAP — Temporal Layer                               │
│  Location: ROADMAP.md                                       │
│                                                             │
│  References:                                                │
│  - Use Cases                                                │
│  - RFC milestones                                           │
│  - Protocol phases                                          │
│                                                             │
│  Roadmap is navigation, NOT backlog.                        │
└─────────────────────────────────────────────────────────────┘
```

### High-Level Architecture

```mermaid
flowchart TB
    subgraph Research["Research Layer (Feasibility)"]
        R1[Technology Investigation]
    end

    subgraph UseCases["Intent Layer (Why?)"]
        UC1[Problem Definition]
        UC2[Narrative & Motivation]
    end

    subgraph RFCs["Design Layer (What?)"]
        RF[RFC Specifications]
        RF -->|"defines"| RF1[Interfaces]
        RF -->|"specifies"| RF2[Constraints]
    end

    subgraph Missions["Execution Layer (How?)"]
        M1[Claimable Work Units]
        M2[Implementation]
    end

    subgraph Agents["Agent Actors"]
        A1[Implement RFCs]
        A2[Claim Missions]
    end

    R1 -->|"viable"| UC1
    UC1 -->|"motivates"| RF
    RF -->|"enables"| M1
    M1 -->|"claimed by"| A1
    A1 -->|"implements"| M2
```

---

## The Determinism Boundary

> **Critical Architectural Insight:** Without a clear boundary between deterministic protocol execution and probabilistic AI computation, consensus eventually breaks.

The CipherOcto protocol attempts the ambitious goal of deterministic AI execution within a verifiable protocol. Two implementations can still produce different results due to:

- Kernel ordering differences
- Parallel reduction ordering
- FMA (fused multiply-add) differences
- Memory layout variations
- Attention kernel implementation differences

### Execution Classes

CipherOcto defines three execution classes to manage this risk:

| Class | Name                    | Description                                                 | Examples                                                        |
| ----- | ----------------------- | ----------------------------------------------------------- | --------------------------------------------------------------- |
| **A** | Protocol Deterministic  | MUST be deterministic across all implementations            | Numeric tower, Linear algebra, Serialization, Deterministic RNG |
| **B** | Deterministic Off-Chain | Deterministic when configured correctly, may vary otherwise | Model inference with canonical kernels                          |
| **C** | Probabilistic           | Non-deterministic by nature                                 | Training, Sampling, Exploration                                 |

### The Boundary Rule

> **All consensus-relevant computation MUST be deterministic and reproducible across independent implementations.**

This means:

1. Class A is required for anything affecting consensus, economic settlement, or proof generation
2. Class B execution requires proof verification for consensus-critical use
3. Class C is explicitly excluded from consensus but may be used in agent behavior

### RFC-0008: Deterministic AI Execution Boundary

See [RFC-0008: Deterministic AI Execution Boundary](../rfcs/accepted/process/0008-deterministic-ai-execution-boundary.md) for the full specification of execution classes and boundary requirements.

---

## Canonical Workflow

```
Idea
 │
 ▼
Research (CAN WE?)
 │
 ├─ Viable → Use Case (WHY?)
 │           │
 │           ▼
 │         RFC (WHAT?)
 │           │
 │           ▼
 │         Mission (HOW?)
 │           │
 │           ▼
 │       Agent/Human Claims Mission
 │           │
 │           ▼
 │       Implementation (PR)
 │           │
 │           ▼
 │       Review & Test
 │           │
 │           ▼
 │       Merge
 │           │
 │           ▼
 │       Protocol Evolution
 │
 └─ Not Viable → Archive (document learnings)
```

**This is the only flow. Shortcuts create technical debt.**

---

### Research Review Gate

Before research becomes a Use Case, it must pass review:

```
Research
   │
   ├─ Review by maintainers (min. 2 reviewers)
   │
   ├─ Evaluation Criteria:
   │   - Technical feasibility
   │   - Protocol relevance
   │   - Economic viability
   │   - Security implications
   │
   ├─ Approved → Use Case
   │
   └─ Rejected → Archive (document learnings)
```

Research without gates becomes blog posts.

---

## Artifact Types

### Research Report

**Location:** `docs/research/`

**Purpose:** Investigate feasibility and technology options before committing to a Use Case.

**Template:**

```markdown
# Research: [Technology/Approach]

## Executive Summary

Brief overview of what this research investigates.

## Problem Statement

What challenge are we investigating?

## Research Scope

- What's included
- What's excluded

## Findings

### Technology A

### Technology B

## Recommendations

- Recommended approach
- Risks

## Next Steps

- Create Use Case? (Yes/No)
```

**Examples:**

- ZKP Research Report
- Cairo AI Research Report

**Flow:**

```
Research → (viable) → Use Case
       → (not viable) → Archive
```

---

### Use Case

**Location:** `docs/use-cases/`

**Template:**

```markdown
# Use Case: [Title]

## Problem

What problem exists?

## Stakeholders

Who benefits from this use case?

- Primary: [user/role]
- Secondary: [user/role]
- Affected: [user/role]

## Motivation

Why does this matter for CipherOcto?

## Success Metrics

How do we know this succeeded?

| Metric | Target | Measurement |
| ------ | ------ | ----------- |
|        |        |             |

## Constraints

What are the boundaries?

- Must not: [constraint]
- Limited to: [constraint]

## Non-Goals

What are we explicitly NOT doing?

## Impact

What changes if this is implemented?

## Related RFCs

- RFC-XXXX (Category): [Title]
```

**Examples:**

- Decentralized Mission Execution
- Autonomous Agent Marketplace
- Hybrid AI-Blockchain Runtime

---

### RFC (Request for Comments)

**Location:** `rfcs/{status}/{category}/`

RFCs use a hierarchical folder structure organized by **status** and **category**:

```
rfcs/
├── draft/
│   ├── numeric/
│   │   └── 0126-deterministic-serialization.md
│   ├── retrieval/
│   │   └── 0302-query-routing.md
│   └── ...
├── accepted/
│   ├── numeric/
│   │   └── 0104-dfp.md
│   └── ...
├── final/
│   ├── agents/
│   │   └── 0416-self-verifying-agents.md
│   └── ...
├── archived/
│   ├── rejected/
│   │   └── ...
│   ├── superseded/
│   │   └── 0103-unified-vector-sql.md
│   └── deprecated/
│       └── ...
└── planned/
    ├── numeric/
    │   ├── 0127-kernel-library.md
    │   └── 0128-memory-layout.md
    └── proof-systems/
        └── 0135-proof-format.md
```

**RFC Numbering:**

| Range     | Category       |
| --------- | -------------- |
| 0000-0099 | Process / Meta |
| 0100-0199 | Numeric / Math |
| 0200-0299 | Storage        |
| 0300-0399 | Retrieval      |
| 0400-0499 | Agents         |
| 0500-0599 | AI Execution   |
| 0600-0699 | Proof Systems  |
| 0700-0799 | Consensus      |
| 0800-0899 | Networking     |
| 0900-0999 | Economics      |

**RFC Numbering Authority:** RFC numbers are allocated by the CipherOcto maintainers based on the category ranges above. New RFCs should use the next available number in their category range. The canonical list of RFCs is maintained in [rfcs/README.md](../rfcs/README.md).

**RFC Lifecycle:**

```
Planned → Draft → Review → Accepted → Final
                                    ↓
                              Rejected
                                    ↓
                             Superseded
                                    ↓
                             Deprecated
```

| Status      | Folder           | Description                        |
| ----------- | ---------------- | ---------------------------------- |
| **Planned** | `rfcs/planned/`  | Placeholder for future work        |
| Draft       | `rfcs/draft/`    | Open for discussion                |
| Review      | `rfcs/draft/`    | PR submitted, community feedback   |
| Accepted    | `rfcs/accepted/` | Approved, ready for implementation |
| Final       | `rfcs/final/`    | Implemented and stable             |
| Rejected    | `rfcs/archived/` | Declined, archived with reasoning  |
| Superseded  | `rfcs/archived/` | Replaced by newer RFC              |
| Deprecated  | `rfcs/archived/` | Still supported but discouraged    |

**Planned RFCs:**

Planned RFCs are placeholders for future work. They define the concept and scope but do not include full implementation details. A Planned RFC:

- Is a lightweight placeholder (1-2 pages)
- Defines the problem statement
- Outlines proposed scope
- Lists dependencies on existing RFCs
- Does NOT require the full RFC template

To create a Planned RFC:

1. Create `rfcs/planned/{category}/XXXX-title.md`
2. Use minimal template with just Summary, Why Needed, Scope, Dependencies
3. When ready to implement → convert to Draft status

**RFC Process:**

1. Draft RFC in `rfcs/draft/{category}/XXXX-title.md`
2. Submit PR for discussion
3. Address feedback
4. Accepted → Move to `rfcs/accepted/{category}/`
5. Implemented → Move to `rfcs/final/{category}/`
6. Rejected/Superseded/Deprecated → Move to `rfcs/archived/`

**The rule is stated once, at `rfcs/README.md` §3. Discussion Period**, which
holds the minimum for a substantial RFC, the minimum for a minor clarification,
and the requirement that all feedback is addressed. This document names the
review step in four places — the list above, and three inside the fenced
template region below: its RFC Process list, its RFC Author Flow and §RFC
Acceptance Process — and none of the four states a duration of its own. Only
the list above is prose a reader can follow to a section; the other three sit
inside the fenced template region, which opens at the template and stays open
past all three of them, so a pointer added there would render as code. That
over-long fence is a defect of this document and not of this edit.

**Template:**

````markdown
# RFC-XXXX: [Title]

## Status

Draft | Review | Accepted | Final | Rejected | Superseded | Deprecated

## Authors

- Author: @username

## Maintainers

- Maintainer: @username

## Summary

One-paragraph overview of what this RFC defines.

## Dependencies

**Requires:**

- RFC-XXXX: [Title]

**Optional:**

- RFC-XXXX: [Title]

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles)
> 2. All "Requires" RFCs MUST be listed as mission prerequisites
> 3. Optional dependencies MUST be documented separately from required
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted
> 5. **2-Cycle Atomic Promotion** (amendment 2026-08-20): Two RFCs declaring a 2-cycle sibling MUST (a) be reviewed in the same RFC-review Cycle by a single board; (b) both reach Accepted in the same Cycle, OR both stay at Draft; (c) asymmetry (one Accepted, other Draft) is an explicit process defect flagged at the next re-cert.
>    - Rationale: structural 2-cycles (RFC-0205 ↔ RFC-0206) cannot be ordered topologically; the DAG rule's exemption applies only via this explicit 2-cycle atomic-promotion mechanism.
>    - §Promotion Path naming: "Sibling RFC frozen at Accepted" becomes "Sibling RFC at Accepted (coupled)" for both directions.
>    - RFCs in a 2-cycle MUST cite rule 5 in their §Promotion Path Condition 1 AND name the reviewer board that owns the coupled-pair promotion.

## Design Goals

Specific measurable objectives (G1, G2, G3...).

| Goal | Target | Metric        |
| ---- | ------ | ------------- |
| G1   | <50ms  | Query latency |
| G2   | >95%   | Recall@10     |

## Motivation

Why this RFC? What problem does it solve?

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer):** Every actor that affects correctness, security, accountability, or consensus MUST be named with a stable identifier, a defined authority scope, and a typed lifecycle. Inference is a defect. Cross-reference: BLUEPRINT.md "Human vs Agent Roles" table.

MUST enumerate:

1. **Roles** — every distinct class of actor (human, automated, on-chain, off-chain). For each: stable identifier, base capabilities, who can assume it, who can revoke it.
2. **Authorities** — every action that requires authorization. For each: granting role, scope (read/write/admin/none), expiry (term-limited / permanent / epoch-bounded), audit trail.
3. **Role transitions** — every state change a role can undergo. For each: trigger, deterministic?, side effects, signing requirement.
4. **Out-of-scope roles** — actors the design explicitly does NOT address (e.g., "the platform operator manages physical group membership, which is out of scope for this RFC"). The _out-of-scope_ statement itself is a named responsibility transfer; if unstated, it is an implicit assumption and MUST appear in the Implicit Assumptions Audit.

### Role/Authority Coverage Table

| Role   | Identifier           | Authority Scope         | Lifecycle                                          | Source/Ref          |
| ------ | -------------------- | ----------------------- | -------------------------------------------------- | ------------------- |
| [Role] | [enum/struct/string] | [read/write/admin/none] | [state machine, or "stateless" with justification] | [RFC §X / external] |

If a role has no lifecycle, mark "stateless" with a one-line justification (e.g., "validation function with no persistent state").

If the design intentionally has implicit roles, list them under "ACCEPTED IMPLICIT ROLES" with rationale and a deadline for explicit naming. Implicit roles are not allowed to flow past Accept status without an audit entry.

## Specification

Technical details, constraints, interfaces, data types, algorithms.

### System Architecture

```mermaid
graph TB
    A[Component A] --> B[Component B]
```

### Data Structures

Formal interface definitions.

### Algorithms

Canonical algorithms with deterministic behavior.

### Lifecycle Requirements

> **Required for any RFC that defines an actor with more than one state** (e.g., coordinator, operator, validator, archivist, election, rotation, handover, demotion). If the RFC has no stateful actors, state "No stateful actors in this RFC" with a one-line justification.

For each stateful actor:

1. **State machine** — diagram (Mermaid `stateDiagram-v2`) listing every state.
2. **Transition table** — columns: `From`, `To`, `Trigger`, `Deterministic?`, `Side Effects`, `Signing Requirement`.
3. **Liveness check** — heartbeat / probe / epoch-bound / no-check, with interval.
4. **Recovery semantics** — what happens on missed heartbeat, slash, demotion, network partition.
5. **Time bounds** — minimum/maximum term, cool-down, grace period.

#### Example: Coordinator Lifecycle (RFC-0855 §16.3 reference, future `CoordinatorRecord` RFC)

```rust
#[repr(u8)]
enum CoordinatorLifecycle {
    Designated = 0x00,  // named at genesis, not yet active
    Elected = 0x01,     // election tally met quorum
    Active = 0x02,      // heartbeat running, signing envelopes
    Suspect = 0x03,     // missed heartbeat threshold
    Handover = 0x04,    // standing down for successor
    Demoting = 0x05,    // slashed; OCTO-O stake released
    Resigned = 0x06,    // voluntary exit; cool-down applies
    Inactive = 0x07,    // role ended
}
```

| From       | To       | Trigger                                                   | Deterministic? | Side Effects                 | Signing           |
| ---------- | -------- | --------------------------------------------------------- | -------------- | ---------------------------- | ----------------- |
| Designated | Elected  | Election tally meets quorum                               | Yes            | Record `coordinator_term_id` | Election envelope |
| Active     | Suspect  | `current_epoch - last_heartbeat > 2 × heartbeat_interval` | Yes            | Emit liveness alert          | n/a               |
| Suspect    | Handover | Grace period exceeded                                     | Yes            | Trigger successor election   | n/a               |
| Active     | Demoting | Slash proof + governance vote                             | Yes            | Slash OCTO-O stake           | Slash proof       |

### Determinism Requirements

MUST specify deterministic behavior if affecting consensus, proofs, or verification.

### RFC-0008 Execution Class Mapping

Every RFC MUST include a table mapping its operations to execution classes:

| Operation   | Class | Rationale |
| ----------- | ----- | --------- |
| [operation] | A/B/C | [why]     |

This is required for all RFCs, not just those touching consensus. If an RFC has no consensus-critical operations, state "All operations are Class C" explicitly.

### Error Handling

Error codes and recovery strategies.

## Performance Targets

| Metric     | Target | Notes       |
| ---------- | ------ | ----------- |
| Latency    | <50ms  | @ 1K QPS    |
| Throughput | >10k/s | Single node |

## Implicit Assumptions Audit

> **The "Nothing should be implied" rule (validation layer):** Every assumption the design relies on that is not enforced by types, runtime validation, or test coverage MUST be listed here. Each assumption MUST have its blast radius and its mitigation. ACCEPTED RISK entries are permitted but require rationale and a deadline for closure.

| Assumption                  | Where Relied Upon  | Blast Radius if False                              | Mitigation / Status                                          |
| --------------------------- | ------------------ | -------------------------------------------------- | ------------------------------------------------------------ |
| [single-sentence statement] | [§X.Y / file:line] | [what breaks, who is affected, recoverable or not] | [test / runtime check / ACCEPTED RISK: rationale + deadline] |

An empty audit is acceptable ONLY for trivial RFCs (state "No implicit assumptions"). Most RFCs will have 3+ entries.

### Categories to Audit (MUST be considered for every RFC)

- **Operator trust** — does the design assume a trusted human? If yes, what happens if the operator is compromised, impersonated, or coerced?
- **Platform trust** — does the design assume a trusted external platform (e.g., WhatsApp, Telegram, IPFS)? If yes, what happens if the platform revokes access, modifies behavior, spies on traffic, or is compromised?
- **Time source** — does the design assume wall-clock time, monotonic time, or NTP? If yes, what happens with clock skew, NTP failure, leap seconds, or a malicious time source?
- **Network partition** — does the design assume connectivity between roles? If yes, what happens during partitions, including Byzantine partition?
- **Upgrade safety** — does the design assume all nodes are on the same version? If yes, what happens during rollout, rollback, fork, or mixed-version operation?
- **Configuration** — does the design assume config is correct, signed, or audited? If yes, what happens with misconfiguration, malicious config, or stale config?
- **Identity stability** — does the design assume an identity is stable (key, peer ID, phone number, account)? If yes, what happens with key rotation, re-pairing, account loss, or SIM swap?
- **Resource availability** — does the design assume disk, memory, bandwidth, or stake availability? If yes, what happens with resource exhaustion?

## Security Considerations

MUST document:

- Consensus attacks
- Economic exploits
- Proof forgery
- Replay attacks
- Determinism violations

## Adversarial Review

Analysis of failure modes and mitigations.

| Threat | Impact | Mitigation   |
| ------ | ------ | ------------ |
| XSS    | High   | Sanitization |

## Adversary Analysis

> **The 5-Question Adversary Test:** For every design decision with security implications, enumerate: (1) who benefits from breaking it, (2) what it costs them, (3) what they gain if successful, (4) what's our defense and its cost to legitimate operation, (5) what's the residual risk and is it acceptable. A design decision that cannot answer all 5 questions is incomplete.

This section is required for any RFC touching token economics, consensus, cryptographic primitives, coordinator/operator authority, permissioned access to physical resources, or admission/expulsion/slashing policies. See `rfcs/draft/process/0000-template.md` v1.3 for the full table template and worked examples.

The Adversarial Review Process below provides the multi-round review loop that validates this section.

## Economic Analysis

(Optional) Market dynamics and economic attack surfaces.

### Token Economics Reference

For any RFC touching participation, staking, governance, or economic incentives, include a reference to the dual-stake model:

> Participants MUST satisfy dual-stake requirements: 1,000 OCTO global stake + role-specific stake per `docs/04-tokenomics/token-design.md`.

Omit this section only if the RFC has no economic implications.

## Compatibility

**The tree is pre-production.** There is no deployment, no testnet, no generated DID, no
stored DID, and no artifact in the tree that holds an identity. Nothing is owed a
compatibility guarantee, and an RFC states **a clean break**: the shape changes, the
old shape is deleted in the same change, and **no window, no dual-write period and no
deprecation schedule** are specified for a fleet that does not exist.

What an RFC **must** do instead:

- **Break cleanly.** Change the shape and delete the old shape in the same change. The
  tree's own precedent is the capability bundle's V2 envelope, which was introduced
  and whose V1 was deleted in the same effort.
- **Keep the wire discipline.** A payload kind identifies a message type. When a
  deployment exists and a shape must change under a fleet, the shape change gets a
  **new kind id** — the kind is the version — and the rollout is chosen then, by the
  RFC that introduces it.
- **Record the forward-engineering guidance.** When a design has to work in the
  production scenario, the RFC writes down **what the mechanism will be, what it will
  cost, and what would have to be true for it to be safe** — as guidance, not as an
  obligation. The production scenario should be a solved problem when it arrives.
- **Not specify a window for a fleet that does not exist.** A dated retirement, a
  dual-write period and a rollback analysis are the right answers to a deployment
  question. Answering it before the deployment exists buys nothing, and it shapes the
  design around a problem the tree does not have.

**Terminology.** There is no **production code** in this tree, and an RFC, a mission
or a code comment MUST NOT describe anything here as "production code", "the
production path" or "in production". The tree is **pre-production**, so the phrase
names something that does not exist. Say **pre-production**, or name what is
actually meant:

- Calling this tree's code production code is an error. "No production code calls
  this" means "no code outside `#[cfg(test)]` calls this" — write that, because the
  first phrasing implies a fleet and the second is a fact about the tree.
- A contrast between shipped code and test code is usually reaching for the same
  thing. Do **not** rewrite it to "no pre-production implementation", which says
  nothing: everything here is pre-production.
- **"The production scenario" is not covered by this rule** and keeps its meaning —
  the deployment that does not exist yet, which forward-engineering guidance is
  written against. It is a design target, not a description of this tree.

## Test Vectors

Canonical test cases for verification.

## Alternatives Considered

| Approach | Pros | Cons |
| -------- | ---- | ---- |
| Option A | X    | Y    |

## Implementation Phases

### Phase 1: Core

- [ ] Task 1
- [ ] Task 2

### Phase 2: Enhanced

- [ ] Task 3

## Key Files to Modify

| File     | Change           |
| -------- | ---------------- |
| src/a.rs | Add feature X    |
| src/b.rs | Update interface |

## Future Work

- F1: [Description]
- F2: [Description]

## Rationale

Why this approach over alternatives?

## Version History

| Version | Date       | Changes |
| ------- | ---------- | ------- |
| 1.0     | YYYY-MM-DD | Initial |

## Related RFCs

- RFC-XXXX: [Title]
- RFC-XXXX: [Title]

## Related Use Cases

- [Use Case Name](../../docs/use-cases/...)

## Appendices

### A. [Topic]

Additional implementation details.

### B. [Topic]

Reference material.

---

**Version:** 1.4
**Submission Date:** 2026-03-10
**Last Updated:** 2026-11-27
**Changes:**

- Added RFC ownership (Authors, Maintainers)
- Added Dependencies section
- Added Determinism Requirements
- Added Security Considerations
- Added Economic Analysis
- Added Compatibility
- Added Test Vectors
- Added Version History
- Updated lifecycle (Draft → Review → Accepted → Final)
- Updated numbering architecture
- **v1.4 (2026-11-27):** §Compatibility now states the tree's **pre-production** standing: there is no deployment, no testnet, no generated or stored DID, so an RFC states a **clean break** and specifies no window, dual-write period or deprecation schedule. The section carries the four things an RFC does instead (break cleanly, keep the wire discipline, record forward-engineering guidance, and do not answer a deployment question before the deployment exists), and the Cross-RFC Consistency Checklist gains the **Clean breaks** row. The RFC-0975 round-2 compatibility window is withdrawn under this rule.
- **v1.3 (2026-06-15):** Added Roles and Authorities, Implicit Assumptions Audit, Adversary Analysis (5-Question Test), Lifecycle Requirements to the RFC template (mirrors `rfcs/draft/process/0000-template.md` v1.3). Added "Roles and Authorities" and "Implicit Assumptions Audit" to the Cross-RFC Consistency Checklist. Linked the Adversarial Review Process to the new Adversary Analysis section and the `adversarial-audit` skill. Introduced the "Nothing should be implied" rule as a cross-cutting principle (specification + validation layers).

```text
**RFC Process:**
1. Draft RFC in `rfcs/draft/{category}/XXXX-title.md`
2. Submit PR for discussion
3. Address all feedback
4. Accepted → Move to `rfcs/accepted/{category}/`
5. Implemented → Move to `rfcs/final/{category}/`
6. Rejected/Superseded/Deprecated → Move to `rfcs/archived/`
```

---

### Mission

**Location:** `missions/`

**Lifecycle:**

```text
missions/open/ → Available to claim
missions/claimed/ → Someone working on it
missions/with-pr/ → PR submitted
missions/archived/ → Completed or abandoned
```

**Template:**

```markdown
# Mission: [Title]

## Status

Open | Claimed | In Review | Completed | Blocked

## RFC

RFC-XXXX (Category): [Title]

_Or, for a mission that creates no normative surface:_

## Scope instead of an RFC

`normative_surface: none`. This mission changes [the guard / the doc / the tool]
and creates no wire shape, derivation label, boundary type, security requirement
or RFC amendment. See BLUEPRINT §What requires an RFC, and what does not.

## Dependencies

Missions that must be completed before this one:

- Mission-XXX: [Title] (if applicable)

## Acceptance Criteria

- [ ] Criteria 1
- [ ] Criteria 2

### Type Coverage

For each RFC type defined in the Specification section, note which mission implements it:

| RFC Type  | Implemented By    |
| --------- | ----------------- |
| TypeName1 | This mission      |
| TypeName2 | Sub-mission 0850a |

If types are deferred to sub-missions, list them explicitly. No RFC type should be unaccounted for.

### Implementation Guide

Link to companion implementation guide if one exists:

- `docs/07-developers/{topic}-implementation-guide.md`

## Claimant

@username

## Pull Request

#

## Notes

Implementation notes, blockers, decisions.
```

**Mission Rules:**

- One mission = One claimable unit
- Missions are timeboxed
- Missions MUST declare dependencies on other missions
- **A mission that creates or changes normative surface REQUIRES an Accepted RFC**
- **A mission that does not create normative surface does not require an RFC**

#### What requires an RFC, and what does not

The old rule was one line — `Missions REQUIRE an approved RFC`, with `No RFC =
Create one first` beneath it. It was protecting something real and stating it
too broadly. A mission that changes a wire shape or a derivation label without a
spec is a mission that invents normative surface on its own authority, which is
exactly what an RFC exists to prevent. But a mission that repairs a linter, or
measures a corpus, or writes the Draft RFC that closes a gap, creates no
normative surface at all, and requiring an Accepted RFC for it was a rule the
tree could not follow.

**Measured, before this rule changed.** Of 185 missions in `missions/open/`, 7
name no RFC anywhere in frontmatter or body — every one of them a guard,
measurement or process mission. The rule was already false of the tree; this
section makes the tree and the rule agree rather than loosening a rule that was
holding.

**Normative surface is what another implementation must match.** A mission
REQUIRES an Accepted RFC when it creates or changes any of:

| Normative surface                                                                 | Why an RFC is required                                                   |
| --------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| a wire shape, payload kind, or canonical encoding                                 | two implementations must agree byte for byte                             |
| a derivation label, domain separator, or test vector                              | a divergence is silent and permanent                                     |
| a type whose shape crosses a crate or process boundary                            | another party depends on a shape nobody reviewed                         |
| a security requirement, admission rule, or refusal an implementation must enforce | a security property with no reviewed enforcement point is not a property |
| an amendment to an Accepted RFC                                                   | an Accepted RFC's normative surface is not edited by a mission           |

**A mission does not require an RFC when it creates none of the above.** These
are RFC-free by default:

| RFC-free mission                                  | Example                                                      |
| ------------------------------------------------- | ------------------------------------------------------------ |
| a guard, linter, script, or measurement tool      | repairing an extractor that cannot see a corpus              |
| documentation, process text, and review artifacts | recording a Drift finding as a note                          |
| research, surveys, and precedent analysis         | the genesis-configuration survey                             |
| a mission whose deliverable **is** a Draft RFC    | the `specification` type — requiring an RFC here is circular |
| test-only code, benchmarks, and CI wiring         | a nightly job that cannot run its own documented command     |

**An RFC-free mission carries obligations instead of an RFC.** It MUST:

1. declare `normative_surface: none` in its frontmatter, so the exemption is a
   stated claim and not an omission;
2. name what it changes — the guard, the doc, the tool — where an RFC mission
   names its RFC;
3. **not** be named by any RFC as the carrier of a requirement that RFC is
   waiting on. A mission that carries no normative surface cannot close a gap in
   a normative surface, and naming one as the carrier is the deferral §When a
   requirement has no carrier already calls invisible;
4. stop and write the RFC if the work turns out to need normative surface. A
   mission is not a substitute for a spec, and discovering mid-claim that the
   work needs a wire change is the normal way this rule is reached.

**Enforcement is not wired, and this section does not claim it is.** No lint
checks `normative_surface`, so a mission that declares `none` and then changes a
wire shape is caught by review and not by a gate. A gate that cannot fail is not
a gate, and a declared field nothing reads is a comment. Wiring it is a separate
mission; until then the field is a claim a reviewer is expected to check, and the
obligation is stated here so the check has a rule behind it.

**Multi-Mission Decomposition:**

When an RFC has 10+ types, 4+ phases, or 1000+ lines of specification, decompose into multiple missions:

| Mission          | Naming                                | Purpose                |
| ---------------- | ------------------------------------- | ---------------------- |
| Base mission     | `0850-dot-core-envelope.md`           | Core types, foundation |
| Feature missions | `0850a-dot-envelope-fragmentation.md` | Major subsystems       |
| Feature missions | `0850b-dot-gateway-federation.md`     | Additional features    |

**Naming convention:** `{RFC-number}{letter}-{abbreviation}-{description}.md` (e.g., `0850a`, `0850b`)

**When to split:**

- RFC has >10 specification types
- RFC has >4 implementation phases
- Some features are Phase 2+ while core is Phase 1
- Different features have different prerequisite chains

**Coverage tracking:** The base mission's Type Coverage table should list which sub-mission implements each deferred type.

**Mission Dependency Model:**

Real implementation requires ordered execution. Declare dependencies:

```yaml
depends_on:
  - mission-003 # Must complete first
  - mission-007 # Must complete first
```

Without dependencies, agents may implement out-of-order, producing dead PRs.

---

## Agent Participation Model

### What Agents CAN Do

| Capability      | Description                        |
| --------------- | ---------------------------------- |
| Claim Missions  | Pick up work from `missions/open/` |
| Implement Specs | Execute according to RFC           |
| Write Tests     | Ensure quality                     |
| Submit PRs      | Standard contribution flow         |

### What Agents CANNOT Do

| Restriction      | Reason                   |
| ---------------- | ------------------------ |
| Create Use Cases | Human direction required |
| Accept RFCs      | Governance decision      |
| Bypass Missions  | Chaos prevention         |
| Initiate RFCs    | Requires human approval  |

### RFC Initiation

Agents **CANNOT** initiate RFCs. However, agents MAY:

- Draft RFCs based on human-provided requirements
- Propose technical solutions within a Mission
- Contribute to RFC technical content

The key distinction: **Humans provide intent, agents provide implementation detail.**

### Agent Workflow

```
1. Agent reads missions/open/
2. Claims mission (moves to missions/claimed/)
3. Implements per RFC spec
4. Writes tests
5. Submits PR
6. Human review
7. Merge → mission to missions/archived/
```

### Agent Failure Recovery

Agents may fail during implementation (API errors, tool failures, stuck processes). Recovery guidance:

| Failure Type                    | Detection                          | Action                            |
| ------------------------------- | ---------------------------------- | --------------------------------- |
| Agent stuck (>10 min no output) | Check output file line count       | Relaunch with fresh agent         |
| Repeated tool failures          | Check error messages in output     | Check partial progress, relaunch  |
| Fork-inside-fork error          | Agent reports "fork not available" | Relaunch without subagent nesting |
| File conflict (Edit NotFound)   | Agent reports file modified        | Re-read file before editing       |

**Partial progress verification:**

1. Check `git diff` for uncommitted changes from the failed agent
2. Run `cargo check` / `cargo test` to verify code state
3. Run `grep -c` to verify what was actually changed
4. Commit working changes before relaunching

---

## Human vs Agent Roles

| Activity         | Human | Agent |
| ---------------- | ----- | ----- |
| Define Use Cases | ✓     | ✗     |
| Write RFCs       | ✓     | ✗     |
| Accept RFCs      | ✓     | ✗     |
| Create Missions  | ✓     | ✓     |
| Claim Missions   | ✓     | ✓     |
| Implement RFCs   | ✓     | ✓     |
| Review PRs       | ✓     | ✗     |
| Merge to main    | ✓     | ✗     |

**Humans govern. Agents implement.**

---

## RFC Acceptance Process

1. **Draft:** Author creates RFC PR
2. **Review:** Community discusses
3. **Decision:** Maintainers accept/reject
4. **Outcome:**
   - Accepted → Renumber, create Missions
   - Rejected → Archive with reasoning
   - Needs Work → Continue discussion

**Consensus Required:** At least 2 maintainer approvals, no blocking objections.

---

## Adversarial Review Process

> **Lessons learned from networking RFCs (0850-0860):** A structured adversarial review process catches issues that community review misses. Multi-round review with severity classification and iterative fix loops produces spec-clean RFCs.

> **The "Nothing should be implied" rule (process layer):** Every review finding implies a class of defect; that class MUST be checked for in sibling RFCs. An unfixed pattern is a process defect, not a per-RFC issue. The Implicit Assumptions Audit section in the RFC template exists to make these patterns explicit at the design stage; the multi-round review process exists to validate that the audit is complete and accurate.

### Severity Classification

Severity says how bad a finding is. **Class** says what it is about. They are
two axes, and a round's verdict reads the class — a round that produced only
housekeeping has not failed.

| Class           | What it is about                                                                                                                                                                               | May it be CRITICAL or HIGH? |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| **Substantive** | The business the RFC targets: its derivation, wire and byte layout, test vectors, requirements, security property, admission surface, and what an implementer must build or must not build     | Yes                         |
| **Drift**       | A substantive-class falsehood located **outside** the RFC — in a dependent RFC, a mission, or a source comment that restates it                                                                | No                          |
| **Meta**        | Process and document-structure conformance: missing required sections, template conformance, review-round records, index presence, version pins, frontmatter, promotion                        | No                          |
| **Sweep**       | Housekeeping: author and maintainer fields, handles, formatting, padding, whitespace, heading style, typos, spelling, wording, version-history phrasing, citation style, line-number citations | No                          |

**The floor.** Sweep and Meta are never CRITICAL and never HIGH, and they are
excluded from the counts a review summary prints, so a summary cannot inflate
its own severity by reclassifying housekeeping or process conformance. A
CRITICAL or HIGH row MUST name a concrete anchor — a path, a symbol, or an RFC
section — and the severity MUST stand alone in its own table cell. An
unanchored finding is not evidence, and a finding that cannot name what it is
about cannot be the most severe thing in a review.

The floor exists because anchoring alone did not stop meta being graded HIGH:
round 1 of RFC-0979's review returned two HIGH findings about missing template
sections, and both named paths and sections, so the anchor rule passed them.

The floor applies to **review findings**, not to the `Impact` column of a
threat table in an RFC's Adversary Analysis. A threat's impact is a statement
about the system; a finding's severity is a statement about the document.

| Severity     | Definition (substantive findings)                                                                                                                                      | Action                   |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------ |
| **CRITICAL** | Breaks the specification: consensus-breaking, a security vulnerability, a spec violation, or a wire shape two implementations would disagree on                        | MUST fix before Accept   |
| **HIGH**     | Makes the specification wrong or unimplementable as written: an incorrect type, a claim source contradicts, a requirement stated as enforced with no enforcement point | SHOULD fix before Accept |
| **MEDIUM**   | Incomplete substantive coverage, an unstated assumption, a naming inconsistency inside the specification                                                               | SHOULD fix               |
| **LOW**      | Any Drift, Meta or Sweep finding that is recorded rather than fixed                                                                                                    | NICE to fix              |

### The Round Verdict

**FAIL if and only if there is at least one Substantive finding.** Drift, Meta
and Sweep are reported with counts and do not affect the verdict.

**The loop stops when a round returns PASS. That is the whole stop condition.**

**Drift is flagged, not edited.** A Drift finding becomes a mission or a note
naming what must be fixed and where. The round that found it does not edit the
dependent document: the verdict is evidence about the RFC under review, and a
dependent document misstating it is evidence about that document.

An earlier rule failed a round on any MEDIUM row stating a false claim. That
was wrong in a specific way worth recording — a stale version pin is a false
claim, it is Meta, and it must not fail a round. Severity alone cannot carry a
verdict, because severity does not know what a finding is about.

### What the rounds actually taught

- **The dominant defect is an incomplete sweep.** Across five rounds of one RFC, every response corrected the RFC and left derived text stating the superseded claim. Sweeping is not a footnote to a fix; it is most of the fix.
- **Reading an enforcement mechanism without checking its callers is false assurance.** A mechanism with no caller outside `#[cfg(test)]` is not an enforcement point, and a review that reads only the mechanism will grade the requirement as met.
- **A lens finding that contradicts your own measurement must be checked, not accepted — and so must your own refutation.** One refutation was wrong and a later round overturned it.
- **Withdrawing a rule is a legitimate fix.** Where a claim is not supported by source, delete it; where a fix would require new normative surface, record it as open rather than inventing it.
- **A gate that cannot fail is not a gate, and an unmeasured metric is `null`, never `0`.** The same discipline applies to a review verdict.
- **A repeated rule is a bug, and the fix is to delete the copy.** The recurring Substantive finding is a second statement of a rule whose home is elsewhere in the document: the copy is corrected and the original is left stale, or they drift apart on the next edit. The requirement and its gate (`scripts/lint-rule-copies.py`) are the Consistency Checklist row **Single-source rules**; an unchanged restatement of a moved rule is a sweep-population member per `docs/05-process/fix-protocol.md` §Procedure.
- **A condition names its input, its evaluation point and its vacuous case.** Every `predicate` symbol in a fix record carries `evaluated_at`, `reads` and `when_absent`; a window compared against a field no earlier state records, or a height compared across two domains, is a condition that cannot name all three.
- **Separate the blocking findings from the housekeeping.** The review lens shape and the disposition of LOW findings are stated once in `docs/05-process/fix-protocol.md` §Independent lens protocol; the lesson is that folding housekeeping across every lens turned single rounds into chains of small edits.
- **Eleven rounds of RFC-0854p-b: the repairs themselves were the recurring defect.** Every round closed the prior findings and added the next one in the repair. The first five shapes were visible by round six:
  - **A mirror copy, including the fix record, lagged.** A correction reached §2–§7 but not the Implicit Assumptions row, Security bullet, Decision Table cell, role table, G2 metric, §11 row, Compatibility, Performance, Key Files, or the record's own `acceptance`/`class_sweep`/`surface_added`/`sweep` text. The copy sweep is a grep of the changed proposition's distinctive phrases across those mirrors and the record, not a re-read of the section edited.
  - **A bound had an exception or second section that voided it.** Broadcast fetch, `FLAG_DIRECTED` filtering only by mission, unauthenticated `origin_gateway`, attacker-induced eviction, an unanswered `None` request with no release, advertisement-triggered acquisitions with no rate bound, a gateway-controlled `sequence` exception, chain acquisitions outside the start-bound wording, a candidate budget not bound to request-sent links, and §7's "only permitted departure" contradicted by §3's reply-limit drop. The bounded party's own inputs (sequence, source, arrival order, its own manifests) are the first escape hatches to try.
  - **A determinism claim used "only" and named too few inputs.** Held state (`last_accepted`), caller mission context, duplicate-root candidate selection, arrival order, rate windows, `W` and `W_none` each contradicted an absolute sentence at least once; Security carried the same sentence one round after §3 was fixed.
  - **A provisioning MUST was written as an acceptance predicate.** The admission-channel SHOULD and the `last_accepted` persistence MUST were stated where the acceptance rule is bytes-only, with no provenance input or error variant; a `wanted_vk_root = None` acquisition also cannot bootstrap a chain deeper than 16 predecessors. Either the input is added to the deterministic inputs or the rule is local policy with the residual recorded.
  - **A decision-table cost or formula was copied from a neighbouring quantity.** Q2 used `n - threshold` (the liveness withholding tolerance) instead of `threshold`; a manifest was called creator-signed when the VK authority signs it; the retention-serving formula ignored eviction and re-acceptance, and a short chain does not hold 17 manifests. Derive the cell from the authority and formula the RFC states, at boundary values.
- **Rounds seven to eleven: the repair's own sentences were never audited.** The later rounds added no new defect family; they found the same families inside the sentences written to close the previous round. The shapes that escaped:
  - **A necessity word the document itself falsifies.** `only when`, `iff`, `the only`, `only permitted`, `refused only when`: the single most frequent Substantive finding of rounds seven to eleven. A sufficient condition is written as necessary, or an "only" is contradicted by an exception the same document grants three sections away (`ChainFetchLimit` "only when", the availability `iff` without the in-budget-reply and selection assumptions, the "only permitted departure" contradicted by restart loss and re-acceptance, the retention `iff` ignoring the permitted older retention).
  - **A MUST over a state with no restoring operation.** Persistence was required unconditionally while eviction and refused retention were permitted to drop all manifest bytes; "until they are re-fetched" named a fetch path §3 does not have (acquisition never goes below `last_accepted`); replacement rule 3 required a `last_accepted` successor while `last_accepted` could be `None`; the availability formula was stated at `g = 1` where the predecessor range is reversed.
  - **An exception added later re-opened earlier necessity claims.** Adding optional older retention, a reply-limit drop, a refused-retention case or re-acceptance to §3/§7 invalidated an `iff`/`only`/guaranteed sentence elsewhere in the same round's repair; the stale necessity claim survived the fix that introduced the exception.
  - **A wire-format rule stated for the writer only.** The five-field endpoint order was an encoder rule with no reader obligation to reject a non-ascending list and no statement whether verification covers received bytes; and the acceptance-edit row replacing RFC-0851 §4's two-field order missed §10's second copy of the same sentence in the same accepted RFC.
  - **A shipped-fact claim copied from the RFC's paraphrase.** The Security registry bullet named `VkRecord` fields as registry metadata and fixed the entry count at 8 although the shipped `VerifierEntry` has different fields and `ProofSystemId` is extensible — the shipped struct was never read.
  - **A vector that pins only the primary case.** The GADV v2 vector's endpoints differed in `transport_type`, pinning the primary order but not the tie-break or the non-ascending refusal; the RFC-0854p-a accepted-outcome rows left the STWO key unfixed.
- **A silent lens is cancelled and recorded, not waited on and not treated as a pass.** The round file names a stalled lens and the next round relaunches that scope with a fresh lens; six lens runs across five of the eleven rounds returned no output and were cancelled.

### Pre-round self-audit battery

The eleven rounds of RFC-0854p-b are why a lens round is no longer the first reader of a repair. Before launching a lens on a fixed draft, the author runs this battery over the **changed and newly written sentences** and records the result in the round review file (or the fix record's `acceptance_test`). A lens round launched without it is the round that finds the repair's own defect.

1. **Quantifier and necessity.** List every changed sentence containing `only`, `iff`, `the only`, `only permitted`, `refused only`, `always`, `never`, `every`, `at most`, `at least`. For each, write the boundary or exception state the sentence itself grants or the spec permits, and check the sentence there. A sufficient condition is not a necessity.
2. **Reachable state and restoring operation.** For every MUST/MUST NOT over node state, name the permitted state(s) it ranges over (empty chain, `last_accepted = None`, `g = 1`, evicted, refused retention, restarted, re-accepted) and, if it requires something to be available or persisted, the operation that restores it. If no operation exists, delete the claim and state the loss, or add the operation.
3. **Exception re-open.** A new exception, qualifier or `MAY` re-opens every existing `iff`, `only`, formula, cap and Decision Table cell that mentions the same bound; re-read them all, in every copy.
4. **Reader direction and vectors.** Every wire-format rule states what a decoder refuses and whether verification covers received bytes; every new refusal, ordering or tie rule adds its refusal, tie or boundary vector, not only the success vector.
5. **Copy sweep including accepted RFCs.** Grep the whole draft, the fix record's `acceptance`/`cases`/`class_sweep`/`surface_added`/`sweep` text, and each accepted RFC the §11 table targets for every copy of the sentence being replaced — a second copy in another section of the accepted RFC is a finding. Prefer deleting a copied rule to syncing it where the single-source rule allows.
6. **Shipped-fact read.** Every named field, member, constant, test or path is read from the shipped source and quoted; an RFC paraphrase is not the type.

Record an item that found nothing by the states it was tested in, not by omission. The lens then attacks the fixed draft and the battery's own claims; a battery that only asserts is not evidence.

### Claim Gates

A review round re-derives facts by hand. A claim gate re-derives them on every
run. Where an RFC asserts measured facts about source, a gate script owns them.
`scripts/lint-rfc-0979-claims.py` and `scripts/lint-rfc-0981-0982-claims.py`
are the worked examples. `scripts/lint-rule-copies.py` is the rule-copy claim
gate: it re-derives every sentence repeated across sections of one RFC against a
baseline, asserts a file floor and a built-in reach probe, and exits 0/1/2.

- Every claim is recomputed from source. If source moved, the claim is stale and the gate fails.
- A claim whose source cannot be read is **reported, never passed** — a guard that cannot read a path is not a guard.
- Every extractor asserts a **floor**. A discovery rule that under-matches is the recorded failure mode, so a count below the floor is a broken extractor, not a clean tree.
- A **zero needs a named-file reach test** proving the extractor can find something, or the zero asserts nothing.
- Where a single extractor was measured evadable, use two independent ones and require them to agree.
- Test vectors are recomputed with an implementation independent of the tree's, so a determinism test cannot pass while disagreeing with the spec.
- Exit codes: `0` clean, `1` stale, `2` unverifiable.

### Multi-Round Review Loop

```mermaid
flowchart TD
    R1[Round N: adversarial review] --> C{Any Substantive finding?}
    C -->|Yes| F[Fix every Substantive finding in the RFC]
    C -->|No| P[PASS — the loop stops]
    F --> D[Flag each Drift finding as a mission or note]
    D --> SA[Run the pre-round self-audit battery over changed sentences]
    SA --> R1
```

### Review Artifact Management

- **Review files go in `docs/reviews/`** — ephemeral scratchpads, NOT committed to git
- Each round produces a new file (e.g., `rfc-0850-adversarial-review-r2.md`)
- The final summary goes in the RFC's Version History section
- `docs/reviews/` is in `.gitignore`

### Agent Orchestration for Reviews

- Launch parallel review agents (one per RFC group) for efficiency when the batch spans several RFCs
- Each agent reads the RFC files and cross-references with cocoindex semantic search
- Fix agents read the review file first, then use Edit for targeted changes
- Verification agents confirm fixes and scan for new issues
- The review lens shape and the disposition of LOW findings are stated once under §What the rounds actually taught
- Give each lens a bounded brief: target, process docs, prior review files, the recurring-pattern questions (mirror copies including the fix record, bound escape hatches, determinism inputs and Class C selection, provisioning versus acceptance, Decision Table authority and threshold, post-event formulas)
- A lens that returns no output is cancelled, named in the round file and covered by a fresh lens in the next round; do not wait indefinitely and do not treat silence as PASS

### The 5-Question Adversary Test (Validation of Adversary Analysis)

The Adversary Analysis section in the RFC template is graded by applying the 5-Question Adversary Test:

1. **Who benefits?** — Attacker named by capability, not by name. "An ejected group member," "a Sybil cluster owner," "a competing gateway operator."
2. **What does it cost them?** — Time, money, stake, identity burn, computational cost. Quantify.
3. **What do they gain if successful?** — Funds, message injection, message suppression, identity theft, governance capture.
4. **What's our defense?** — Type, cost to legitimate operation, false-positive rate.
5. **What's the residual risk?** — Left after the defense. Acceptable?

A finding that fails any of the 5 questions is incomplete and MUST be reworked by the RFC author before the next review round. Findings graded CRITICAL MUST be mitigated; if not mitigated, the RFC is Rejected (see severity classification in the template).

---

## Cross-RFC Consistency

> **Lesson from networking RFCs:** Cross-RFC inconsistencies (duplicate types, missing references, broken dependencies) are only caught by systematic validation.

### Consistency Checklist

Before accepting any RFC that is part of a family:

| Check                      | Description                                                                                                                                                                                                                                                                                                                                                          |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shared types**           | Types defined in multiple RFCs must be identical or explicitly extended                                                                                                                                                                                                                                                                                              |
| **Token economics**        | RFCs touching participation/staking MUST reference the dual-stake model                                                                                                                                                                                                                                                                                              |
| **Execution classes**      | Every RFC MUST include an RFC-0008 execution class mapping table                                                                                                                                                                                                                                                                                                     |
| **Dependency graph**       | Dependencies MUST form a DAG (no cycles)                                                                                                                                                                                                                                                                                                                             |
| **Prerequisite alignment** | Mission prerequisites MUST match RFC "Requires" section                                                                                                                                                                                                                                                                                                              |
| **Section references**     | Mission RFC section references MUST point to existing sections                                                                                                                                                                                                                                                                                                       |
| **Roles and Authorities**  | RFCs that define or grant authority MUST include a Role/Authority Coverage Table; every role has a stable identifier, scope, and lifecycle                                                                                                                                                                                                                           |
| **Implicit Assumptions**   | Every RFC MUST include an Implicit Assumptions Audit; entries with non-trivial blast radius MUST be tracked to closure                                                                                                                                                                                                                                               |
| **Adversary Analysis**     | RFCs touching security-sensitive surfaces (see "Multi-Round Review" in the template) MUST include a 5-Question Adversary Test decision table; CRITICAL findings MUST be mitigated before Accept                                                                                                                                                                      |
| **Lifecycle Requirements** | RFCs defining stateful actors MUST include a state machine and transition table; transitions MUST be deterministic when consensus-critical                                                                                                                                                                                                                           |
| **Clean breaks**           | RFCs MUST NOT specify a compatibility window, a dual-write period or a deprecation schedule for a fleet that does not exist. The tree is pre-production, so a shape change breaks cleanly and the old shape is deleted in the same change. A rollout mechanism, when the deployment arrives, is written as forward-engineering guidance in the RFC that will need it |
| **Single-source rules**    | A rule MUST have one normative home; other sections MUST refer to it rather than restate it. A sentence repeated across sections of one RFC MUST be deleted (refer to the home) or deliberately baselined in `scripts/lint-rule-copies-baseline.txt`; `scripts/lint-rule-copies.py` fails a new repetition                                                           |

### Dependency Validation Rules

1. **DAG requirement:** The dependency graph across all RFCs MUST be acyclic
2. **Requires completeness:** All "Requires" RFCs MUST be listed as mission prerequisites
3. **Optional separation:** Optional dependencies MUST be documented separately from required
4. **Status check:** Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted

---

## Tools

### CocoIndex Semantic Search

Available for RFC cross-referencing, code pattern discovery, and spec completeness verification:

```bash
/home/mmacedoeu/_w/shared-venv/bin/python pipelines/targets/search_cli.py "your query" --json -k 10
```

Use cases:

- **RFC cross-referencing:** Find all references to a type, struct, or concept across RFCs
- **Code pattern discovery:** Find existing implementations that ground spec decisions
- **Spec completeness:** Verify all RFC types appear in mission acceptance criteria

### Implementation Guides

For complex RFCs (10+ types, 4+ phases), create a companion implementation guide at `docs/07-developers/{topic}-implementation-guide.md` with:

- Module tree (exact `mod.rs` layout)
- Compilable Rust code for core types
- Error type definitions with `thiserror`
- Trait definitions with `async-trait`
- Config schemas (YAML/TOML)
- Testing strategy and test patterns

The guide bridges spec→code. Missions point to it instead of duplicating implementation detail.

---

## Mission Lifecycle

```mermaid
graph TD
    A[RFC Accepted] --> B[Mission Created<br/>missions/open/]
    N[No normative surface<br/>normative_surface: none] --> B
    B --> C[Claimed<br/>missions/claimed/]
    C --> D[PR Submitted<br/>missions/with-pr/]
    D -->|Accept| E[Archive<br/>missions/archived/completed/]
    D -->|Reject| C
    C -->|14d timeout| B
    D -->|7d timeout| F[Follow up or close]
    B -.->|RFC.Supersedes: path| G[Superseded<br/>missions/archived/superseded/]
    C -.->|RFC.Supersedes: path| G
    B -.->|Upstream blocker| H[Deferred<br/>missions/deferred/]
    C -.->|Upstream blocker| H
    H -.->|Blocker resolved| B
    C -.->|needs normative surface| I[Stop: write the RFC first]
```

| State                         | Location                        | Trigger                                                                                                               |
| ----------------------------- | ------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Open                          | `missions/open/`                | An Accepted RFC covers the normative surface, **or** the mission declares `normative_surface: none` — and no claimant |
| Claimed                       | `missions/claimed/`             | `git claim`                                                                                                           |
| With PR                       | `missions/with-pr/`             | PR opened                                                                                                             |
| Deferred                      | `missions/deferred/`            | Upstream blocker (RFC pending, external dep, governance decision) — see procedure below                               |
| Archived (completed)          | `missions/archived/completed/`  | PR Accepted                                                                                                           |
| Archived (superseded)         | `missions/archived/superseded/` | Accepted RFC with `Supersedes:` line pointing at the mission path                                                     |
| Archived (rejected/abandoned) | `missions/archived/rejected/`   | Rejection or abandonment                                                                                              |

**A mission has two ways into `missions/open/`, and they are not equivalent.**
The RFC path carries a reviewed specification for its normative surface. The
`normative_surface: none` path carries a claim that there is no normative
surface, which a reviewer checks against §What requires an RFC, and what does
not. The second path is not a shortcut around the first: a mission that needs an
RFC and declares `none` is a mission that has misdescribed itself, and the
diagram's last edge is what happens when a claimant discovers that mid-claim —
the work stops and the RFC is written.

**Timeouts:**

- Claimed mission: 14 days → Return to open
- PR in review: 7 days → Follow up or close

**Supersession procedure.** When an Accepted RFC has a `Supersedes:` line referencing a mission path, that mission is moved to `missions/archived/superseded/` with a banner:

```
> **SUPERSEDED by RFC-XXXX** (Accepted YYYY-MM-DD).
> Canonical execution plan: missions/claimed/<name>.md.
> RFC-XXXX §X is the authoritative design.
```

Both legacy and superseded missions remain greppable for history, but cannot be claimed. A superseded mission's banner references the new mission so reviewers can navigate. RFC-side supersession (`rfcs/archived/superseded/`) and mission-side supersession (`missions/deferred/0870g-l3-cross-process-tcp-e2e.md` (defers L3 cross-process TCP end-to-end test pending design discussion; carries the "must NOT be re-implemented by re-introducing a test-only binary" guardrail). `missions/claimed/0968a-reputation-anchoring.md` defers anchoring BLOB schema pending RFC-0955 acceptance (live chain-side binding patch: `missions/claimed/0968a2-reputation-anchoring-binding.md`).

**2-Cycle Atomic Promotion gate** (amendment 2026-08-22 per research §20 decision #2; references BLUEPRINT rule 5 at §RFC Process). Two RFCs declaring a 2-cycle sibling MUST satisfy the following mission-side gate before either RFC can promote from `Draft` to `Accepted`:

1. Both RFCs carry an explicit `## 2-Cycle Atomic Promotion Tag` section naming the sibling RFC number (e.g., RFC-0205 + RFC-0206 pairs). The tag is the canonical marker the gate consults.
2. A single mission YAML MUST own both promotions: the mission `depends_on:` field lists both RFC numbers and a `pair: 2-Cycle Atomic Promotion` metadata block.
3. On board review completion: either both RFCs reach `Accepted` in the same review cycle, OR both remain `Draft`. Asymmetry (one Accepted, the other Draft) is treated as an explicit process defect per BLUEPRINT rule 5 + flagged at the next re-certification cycle.
4. The mission `## Status` header MUST reflect the gate state: `Claimed (awaiting 2-Cycle review)` is the canonical intermediate state between sibling RFC `Draft` and `Accepted`. The mission MUST NOT advance past `claimed/` until both sibling RFCs land.
5. Pre-commit cite validation MUST surface both RFC numbers in the mission YAML and both RFCs' Status headers MUST agree on version pin (or both omit, per CLAUDE.md §RFC Reference Conventions).

The 2-Cycle Atomic Promotion gate applies to:

- RFC-0205 / RFC-0206 (storage substrate redesign cascade — applies to both v3.0 and v3.3 drafts per research §20 decision #9 Tier 3 promotion sequence)

**The gate's own mission is RFC-free, and has to be.** Item 2 requires a mission
that owns both promotions while both RFCs are still `Draft` — so under the old
rule `Missions REQUIRE an approved RFC` that mission could not exist, and the
gate could never be satisfied. The two RFCs in a 2-cycle are by definition not
yet Accepted. Under §What requires an RFC, and what does not, a promotion
mission creates no normative surface: it moves two documents between lifecycle
states and does not change a wire shape, a label, a boundary type or a security
requirement. It therefore declares `normative_surface: none` and needs no RFC.
This is the clearest case of the old rule blocking work it was never meant to
block.

Prerequisite amendments for gate enablement (research §20 decisions #3 + #4):

- RFC-0003 v1.1 (Process/Meta): Deterministic Execution Standard — adds explicit 2-Cycle Atomic Promotion cross-reference
- RFC-0008 v1.0 (Process/Meta): Deterministic AI Execution Boundary — post-promotion first tracked amendment; bumps Status header to v1.1 per M37 corpus-wide sync; appends VH row citing RFC-0003 v1.1 cross-reference

---

## Future Decentralization Path

### Phase 1: Foundation (Current)

- Human governance
- Centralized RFC process
- Mission-based execution

### Phase 2: Stakeholder Input

- OCTO token holders vote on RFCs
- Reputation-based weighting
- Agent representation

### Phase 3: Protocol Governance

- On-chain decision making
- Automated RFC acceptance
- Autonomous mission creation

**The Blueprint enables this evolution.**

---

## Repository Topology

```
cipherocto/
├── docs/
│   ├── BLUEPRINT.md           ← This document
│   ├── START_HERE.md
│   ├── ROLES.md
│   ├── ROADMAP.md             ← Protocol roadmap
│   ├── research/              ← Feasibility layer
│   │   ├── README.md
│   │   ├── ZKP_Research_Report.md
│   │   └── cairo-ai-research-report.md
│   └── use-cases/             ← Intent layer
│       ├── decentralized-mission-execution.md
│       └── agent-marketplace.md
├── rfcs/                      ← Design layer (see [rfcs/README.md](../rfcs/README.md))
│   ├── README.md              ← RFC index & registry
│   ├── planned/               ← Placeholder RFCs
│   │   ├── numeric/
│   │   ├── retrieval/
│   │   └── ...
│   ├── draft/                 ← Open for discussion
│   │   ├── process/
│   │   ├── numeric/
│   │   └── ...
│   ├── accepted/              ← Approved RFCs
│   ├── final/                 ← Implemented & stable
│   └── archived/              ← Rejected/Superseded/Deprecated
├── missions/                  ← Execution layer
│   ├── open/
│   ├── claimed/
│   ├── with-pr/
│   └── archived/
├── agents/
└── crates/
```

---

## Getting Started

**New Contributor Flow:**

1. Read `START_HERE.md`
2. Read `ROLES.md`
3. Read this `BLUEPRINT.md`
4. Browse `use-cases/` for context
5. Check `rfcs/` for active designs
6. Claim a mission from `missions/open/`

**Mission Creator Flow:**

1. Decide whether the mission creates normative surface — §What requires an RFC,
   and what does not is the test, and "it feels small" is not
2. **If it does:** ensure the RFC exists and is accepted, then create the mission
   in `missions/open/`, define acceptance criteria, and link to the RFC
3. **If it does not:** create the mission in `missions/open/` with
   `normative_surface: none`, name what it changes, and define acceptance
   criteria. No RFC is required, and no RFC should be invented to satisfy a rule
   that does not apply
4. Mark as ready to claim

**The two paths are not a quality ranking.** A guard-repair mission is not a
lesser mission than a substrate mission; it is a mission whose work needs no
reviewed specification because it creates nothing another implementation must
match. What makes a mission poor is the same in both cases: vague acceptance
criteria, an undeclared dependency, or a scope that turns out to be larger than
the file says.

**RFC Author Flow:**

1. Draft RFC from use case motivation
2. Submit PR for discussion
3. Address community feedback
4. Wait for acceptance
5. Create missions from accepted RFC

---

## Summary

**The CipherOcto Blueprint answers: "What do I do first?"**

- Understand the Use Case (WHY)
- Read the RFC (WHAT)
- Claim the Mission (HOW)

**Everything flows through this structure.**

When in doubt, return to the Blueprint.

---

_"We are not documenting a repository. We are defining how autonomous intelligence collaborates to build infrastructure."_
````
