---
title: "RFC-0985: The Configuration Carrier"
status: Draft
version: 0.1.0
created: 2026-12-11
updated: 2026-12-11
authors:
  - CipherOcto Core Team
related:
  - RFC-0984 (Networking): The Epoch Retention Policy Seam
  - RFC-0983 (Networking): Authorized Writes to a DID Document
  - RFC-0979 (Networking): Operational Key Derivation From a Root Identity Key
  - RFC-0855 (Networking): Mission Overlay Networks
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0858 (Networking): Onion Relay Routing
---

# RFC-0985: The Configuration Carrier

## Status

Draft (2026-12-11), v0.1.0.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

Specify the **carrier** that holds a chain's configuration, the **payload** a
governance proposal carries, the **executor** that applies an approved payload,
the **narrowing rule** that bounds mission-scoped settings, and the **retained
record** that makes an epoch history checkable.

RFC-0984 selects a retention policy through `ChainId → binding regime →
EpochRetentionPolicyId` and calls the chain the agreed namespace. RFC-0979
derives an operational key whose admission depends on a retention record whose
unit is undefined. Both reach a decision that must be **carried by an artifact**.
This RFC specifies those artifacts.

The design follows four invariants that six external systems arrived at
independently, surveyed in
`docs/research/2026-12-11-genesis-configuration-and-governance-amendment-precedents.md`:

1. A privileged write is refused unless the caller's authority matches a value
   fixed at genesis.
2. A proposal's identity is a hash over everything that determines its outcome.
3. An approved decision is applied at a declared boundary, by an executor that
   holds no independent power.
4. A retained history commits to its own past, so a rewrite is detectable rather
   than invisible.

**Nothing in this RFC describes the tree's current behaviour.** It specifies
surfaces the tree intends to have. Where a section says an artifact does not
exist in code, that is the current status of the implementation, not a
limitation of the specification.

## Dependencies

| RFC      | Relationship                                                                                                       |
| -------- | ------------------------------------------------------------------------------------------------------------------ |
| RFC-0853 | §1.1 is the normative extract-and-expand primitive; §3 owns the `ocrypt:identity:v1` domain.                       |
| RFC-0855 | §2.1 owns `mission_hash`; §2.2 owns `MissionDescriptor`; §3.3 owns mission genesis. This RFC amends §2.1's inputs. |
| RFC-0858 | §4.1 owns the family table an amendment must extend for RFC-0979's label.                                          |
| RFC-0975 | `IdentityProof`, `ProofPurpose`, `request_context`, `resolve_actor` — the authorization substrate this RFC reuses. |
| RFC-0978 | The apply contract: a reader's resolution must be a pure function of agreed state.                                 |
| RFC-0979 | The derivation whose label needs a table row, and whose `revoked_at` unit this RFC defines.                        |
| RFC-0983 | The root-key-authorized write at the storage boundary; this RFC's ledger writes go through it.                     |
| RFC-0984 | The retention policy seam this RFC binds at genesis and records against.                                           |

## Design Goals

1. **Configuration is state, and state is agreed.** A setting that two readers
   could resolve differently is a divergence hazard, not a preference.
2. **One fixed root, parametrized below it.** The chain is the root; what a chain
   configures is parametrized; a third party extends policies, never regimes.
3. **No new authority.** Every privileged write in this RFC routes through an
   authority the tree already has — a root key over a DID document, or a
   governance model the chain names.
4. **No parallel abstraction.** Every type composes an existing primitive:
   `ChainId`, `GovernanceModelId`, `EpochRetentionPolicyId`, `ScopeKind`,
   `IdentityProof`, `ChainEpochSource`.
5. **A gap is specified, not reported.** Where this RFC names something the tree
   does not implement, it specifies the surface and names the amendment or
   mission that lands it.

## Motivation

### Four decisions with no carrier

| Decision                                | Where it is made today             | Carrier today |
| --------------------------------------- | ---------------------------------- | ------------- |
| Which retention regime a chain runs     | RFC-0984 §Selection                | none          |
| What a governance decision changes      | `DecisionType::PolicyModification` | none          |
| What applies an approved decision       | `ProposalState::Executed`          | none          |
| What a retained epoch record commits to | RFC-0984's `APPEND_ONLY_LEDGER`    | none          |

`GovernanceProposal` has no payload field. `ProposalState::Executed` is
reachable by `can_transition_to` and has no caller outside `#[cfg(test)]`.
`RFC_CHAIN_NAMESPACES` holds one namespace and no configuration. A search for
`chain_genesis`, `ChainGenesis` and `ChainConfig` across `crates/` returns
nothing.

Each of those is current status. This RFC is the specification that fills them.

### Why one RFC and not four

The four invariants are one mechanism. Without an authority fixed at genesis, a
payload's identity is meaningless — a payload approved by the wrong party is
still a payload. Without a payload committed into the identity, an executor
cannot distinguish an approved payload from a substituted one. Without an
executor, the authority check is never reached by a governance decision. Without
a chained record, an applied amendment is indistinguishable from a rewritten
one. Splitting them produces four half-mechanisms, each unusable alone.

## Roles and Authorities

| Role                | Holds                                                                 | Cannot                                                                |
| ------------------- | --------------------------------------------------------------------- | --------------------------------------------------------------------- |
| Genesis author      | The initial `ChainGenesis`, bound once                                | Amend params after genesis                                            |
| Amendment authority | The identity whose root key signs a params amendment                  | Apply an amendment without the executor                               |
| Governance model    | Approval of a payload-carrying proposal                               | Write params directly                                                 |
| Executor            | The transition `Approved → Executed` and the call into the write path | Hold a key, or apply a payload the proposal's identity does not cover |
| Mission creator     | A `MissionParams` at mission creation                                 | Widen a chain-fixed bound                                             |

**The executor is deliberately powerless.** It holds no key and no stored
permission. It is the only caller of the amendment write path, and it can act
only on a proposal in `Approved` whose re-derived identity matches its stored
fields.

## Specification

### System Architecture

```mermaid
graph TB
    G[ChainGenesis<br/>params + authority, bound once] --> A[ActiveParams]
    P[Proposal with payload<br/>id = hash over outcome inputs] --> V[Voting]
    V -->|approved| X[Executor<br/>re-derives id, checks thresholds]
    X -->|payload kind registry| W[amend_params<br/>authority checked, whole value]
    W --> Q[PendingParams<br/>applies at an epoch boundary]
    Q -->|epoch boundary| A
    A --> R[Regime + policy resolution<br/>RFC-0984]
    R --> B[Storage boundary]
    B --> L[Epoch retention record<br/>chains to its predecessor]
    M[MissionParams at creation] -->|narrowing only| A
```

### C1 — the params carrier and the genesis binding

```rust
/// The closed set of regimes, as RFC-0984 allocates them.
pub enum BindingRegime {
    /// The chain names one policy. No per-document choice.
    ChainFixed,
    /// The document names the policy; the id is in the signed body.
    DocumentNamed,
    /// The document names a scope; governance maps scope to policy.
    ScopeMapped,
}

/// The bounds a mission may narrow and never widen.
pub struct MissionBounds {
    /// The weakest retention policy a mission may select.
    pub min_retention_policy: EpochRetentionPolicyId,
    /// The largest participant count a mission may set. Zero means unlimited.
    pub max_participants: u32,
    /// The longest lifetime a mission may set, in epochs. Zero means permanent.
    pub max_ttl_epochs: u64,
    /// The governance models a mission may choose among.
    pub permitted_governance_models: Vec<GovernanceModelId>,
}

/// A chain's configuration. Replaced whole, never patched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainParams {
    /// Which regime resolves the retention policy.
    pub retention_regime: BindingRegime,
    /// The policy named by the chain. Consulted under `ChainFixed`.
    pub retention_policy: EpochRetentionPolicyId,
    /// The governance model whose approval the executor requires.
    pub governance_model: GovernanceModelId,
    /// The epoch length this chain reads.
    pub epoch_length_ms: u64,
    /// Epochs between an amendment's approval and its application. At least 1.
    pub amendment_delay_epochs: u64,
    /// What a mission may narrow.
    pub mission_bounds: MissionBounds,
}

/// Who may amend a chain's params, and under whose approval.
pub struct AmendmentAuthority {
    /// The identity whose root key signs a params amendment.
    pub authority_did: String,
    /// The governance model that must approve the proposal carrying it.
    pub governance_model: GovernanceModelId,
}

/// The one binding that introduces a chain's configuration.
pub struct ChainGenesis {
    /// The chain this configuration belongs to.
    pub chain_id: ChainId,
    /// The epoch at which the chain begins. Never `RESERVED_EPOCH`.
    pub genesis_epoch: u64,
    /// The initial configuration.
    pub params: ChainParams,
    /// The only authority permitted to amend it.
    pub amendment_authority: AmendmentAuthority,
}
```

**C1.1 — whole-value replacement.** An amendment supplies the complete
`ChainParams`. There is no delta form. A delta form makes the post-state a
function of the pre-state the reader happens to hold, which is exactly the
divergence RFC-0978 classes HIGH.

**C1.2 — validation before storage.** `ChainParams::validate` MUST run before a
genesis binding or an amendment is stored, and MUST refuse:

| Condition                                                   | Refusal                       |
| ----------------------------------------------------------- | ----------------------------- |
| `genesis_epoch == RESERVED_EPOCH`                           | `ReservedEpoch`               |
| `epoch_length_ms == 0`                                      | `ZeroEpochLength`             |
| `amendment_delay_epochs == 0`                               | `ZeroAmendmentDelay`          |
| a canonical id outside its allocated band                   | `UnallocatedId`               |
| `min_retention_policy` weaker than `retention_policy`       | `MissionBoundBelowFloor`      |
| `permitted_governance_models` empty, or missing the chain's | `GovernanceModelNotPermitted` |
| `retention_regime` inconsistent with `retention_policy`     | `RegimePolicyMismatch`        |

**C1.3 — the regime and the policy agree.** `ChainFixed` names a policy in
`retention_policy` and the id MUST be registered. `DocumentNamed` and
`ScopeMapped` leave the choice to the document, and `retention_policy` then
names the **floor** a document may not go below. A floor is a bound, not a
default: a document that names nothing under `DocumentNamed` is refused, because
a missing field is not a choice.

**C1.4 — genesis is the only entry.** A chain's params enter the tree only
through `ChainGenesis`. There is no default params value, no implicit binding
and no environment override. A chain with no genesis record is **unconfigured**
and refuses writes (§C11).

### C2 — the amendment write path

```rust
pub struct PendingAmendment {
    /// The complete replacement params.
    pub params: ChainParams,
    /// The epoch in which the amendment was accepted.
    pub proposed_at_epoch: u64,
    /// The epoch at which it becomes active.
    pub applies_at_epoch: u64,
    /// The proposal whose payload produced it.
    pub proposal_id: [u8; 32],
}

/// Why a replacement value was refused. Carried inside `Invalid`.
pub enum ParamsViolation {
    /// The genesis epoch is the reserved zero.
    ReservedEpoch,
    /// An epoch length of zero has no boundary to apply at.
    ZeroEpochLength,
    /// A zero delay would apply an amendment in the epoch it was accepted.
    ZeroAmendmentDelay,
    /// A canonical id outside its allocated band.
    UnallocatedId,
    /// The mission floor is weaker than the chain's own policy.
    MissionBoundBelowFloor,
    /// The permitted governance models omit the chain's own, or are empty.
    GovernanceModelNotPermitted,
    /// The regime and the named policy disagree.
    RegimePolicyMismatch,
}

pub enum ChainConfigError {
    /// No genesis record binds this chain.
    UnconfiguredChain { chain: ChainId },
    /// The caller's authority does not match the stored one.
    InvalidAuthority,
    /// The proof did not verify against the authority's root key.
    ProofRejected,
    /// The replacement value failed `validate`.
    Invalid(ParamsViolation),
    /// The proposal identity does not cover this payload.
    PayloadNotCovered,
    /// A pending amendment is already scheduled for that epoch.
    AmendmentConflict { epoch: u64 },
    /// The requested epoch is not at least `proposed_at_epoch + delay`.
    DelayNotElapsed { earliest: u64, requested: u64 },
}
```

**C2.1 — the authority check is at the write, not at the caller.** The
amendment path MUST verify the caller's authority against the stored
`AmendmentAuthority` itself, using RFC-0975's `resolve_actor` over a purpose and
context this RFC allocates:

| Allocation | Value                                  |
| ---------- | -------------------------------------- |
| Purpose    | `chain-params-amendment/v1`            |
| Domain     | `cipherocto/chain-params-amendment/v1` |

The proof is made by the **root** key of `authority_did`, for the same reason
RFC-0983 gives: an operational key is exactly what a compromised node yields.

**C2.2 — the context binds the replacement value.** The proof's context is
`request_context(CHAIN_PARAMS_AMENDMENT_DOMAIN, dcs(ChainParams))`. The context
therefore commits to the whole replacement value, and a payload substituted
after approval does not verify.

**C2.3 — the write does not apply.** `amend_params` returns a
`PendingAmendment` and stores it. The active params do not change until the epoch
boundary in §C3. A write path that applied immediately would make configuration
non-constant across an interval.

### C3 — the pending/active pair and the epoch boundary

```rust
pub struct ChainConfig {
    /// The configuration in force for the current epoch.
    pub active: ChainParams,
    /// Amendments awaiting their boundary, ascending by epoch, at most two.
    pub pending: Vec<PendingAmendment>,
}
```

**C3.1 — an amendment applies at an epoch boundary.** `applies_at_epoch` MUST be
at least `proposed_at_epoch + amendment_delay_epochs`, and
`amendment_delay_epochs` is at least 1. Every reader in the interval between
proposal and application sees one configuration. This is the property that makes
"configured at genesis, changed by governance" true of an **interval** rather
than of an instant.

**C3.2 — at most two pending entries, folded in order.** Two amendments accepted
in the same epoch fold into one entry, in acceptance order, and the later
replacement wins. A third pending entry is refused with `AmendmentConflict`. The
bound keeps the state a reader must hold small and makes the fold deterministic.

**C3.3 — the boundary is the chain's epoch, not a wall clock.** The transition is
driven by `ChainEpochSource`'s epoch index. A wall-clock boundary would make two
readers disagree for reasons no entry explains.

### C4 — the proposal payload and the derived identity

```rust
/// Which applier handles a payload body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PayloadKind(pub u16);

impl PayloadKind {
    /// Replace a chain's params.
    pub const CHAIN_PARAMS: Self = Self(0x0001);
    /// First allocated extension slot.
    pub const FIRST_EXTENSION: u16 = 0x0100;
}

/// What a proposal decides. A typed discriminator plus opaque bytes, so a new
/// kind is a registration rather than a central enum edit.
pub struct ProposalPayload {
    /// Which applier handles `body`.
    pub kind: PayloadKind,
    /// The payload, DCS-encoded, interpreted only by the registered applier.
    pub body: Vec<u8>,
}
```

The band layout follows `octo-scope::ScopeKind` and RFC-0984's
`EpochRetentionPolicyId`: canonical `0x0001..=0x00FF` allocated by RFC,
extension `0x0100..=0xFFFF` a third party's.

**C4.1 — the proposal identity covers every input that determines the outcome.**

```rust
pub fn proposal_id(
    decision: DecisionType,
    payload: &ProposalPayload,
    voting_opens_at_millis: u64,
    voting_closes_at_millis: u64,
    quorum_bps: u32,
    approval_bps: u32,
) -> [u8; 32] {
    // BLAKE3-256( PROPOSAL_ID_DOMAIN ‖ dcs(struct of the six fields) )
}
```

`PROPOSAL_ID_DOMAIN` is `cipherocto/governance-proposal-id/v1`. The six fields
are serialized as one DCS struct in declaration order, so field boundaries are
encoded and no two distinct field tuples share a preimage.

The thresholds are in the identity because they change what approval **means**:
a payload approved at one quorum is a different decision from the same payload
approved at another. Excluding them from the identity while storing them beside
the proposal is the defect that made a shipped governance system widen its
derivation and then assert its storage against it.

**C4.2 — `proposal_id` stops being a counter.** It is derived, not assigned. Two
proposals with identical content are the same proposal; the same content cannot
be re-proposed under a fresh id to reset a tally.

**C4.3 — the storage is checked against the derivation.** A conformance test
MUST construct proposals, store them, and assert that every stored id equals
`proposal_id` over its stored fields. Storage that is trusted rather than checked
is how a derivation and its records drift apart.

### C5 — the executor

```rust
/// What an applier did. Returned rather than stored, so the executor's caller
/// learns the scheduled boundary without reading the config back.
pub struct AppliedAmendment {
    /// The proposal whose payload was applied.
    pub proposal_id: [u8; 32],
    /// The epoch at which the change becomes active.
    pub applies_at_epoch: u64,
    /// Which applier handled it.
    pub kind: PayloadKind,
}

/// Why a mission's settings were refused.
pub enum MissionConfigError {
    /// The mission's policy is weaker than the chain's floor.
    WidensRetentionFloor,
    /// The mission's participant ceiling exceeds the chain's bound.
    WidensParticipantBound,
    /// The mission's lifetime exceeds the chain's bound.
    WidensLifetime,
    /// The mission's governance model is not one the chain permits.
    GovernanceModelNotPermitted,
}

pub trait PayloadApplier: Send + Sync {
    /// The kind this applier answers to.
    fn kind(&self) -> PayloadKind;

    /// Apply the payload. Called only by the executor.
    fn apply(
        &self,
        payload: &ProposalPayload,
        proposal_id: &[u8; 32],
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError>;
}

pub trait ProposalExecutor: Send + Sync {
    /// Transition an approved proposal to `Executed`, applying its payload.
    fn execute(
        &self,
        proposal: &GovernanceProposal,
        payload: &ProposalPayload,
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError>;
}
```

**C5.1 — the executor re-derives before it applies.** `execute` MUST recompute
`proposal_id` over the proposal's stored fields and the supplied payload, and
MUST refuse with `PayloadNotCovered` on a mismatch. An executor handed an
approved id and a different payload is the substitution this rule prevents.

**C5.2 — the preconditions are the ones the tree already has.** `execute` MUST
require `ProposalState::Approved`, a closed voting window, and
`is_quorum_met` and `is_approval_met` over the tallies and the policy in force.
It adds no new condition and no new tally.

**C5.3 — the executor introduces no authority.** It calls the applier, and the
applier for `PayloadKind::CHAIN_PARAMS` calls `amend_params` — which performs
its own authority check (§C2.1). A payload that reaches the params store without
a valid authority proof is refused there, not here.

**C5.4 — execution queues, it does not activate.** `execute` produces a
`PendingAmendment` and transitions the proposal to `Executed`. The params change
at the epoch boundary (§C3). A proposal that has executed is fully accounted for:
the pending entry is its record.

### C6 — mission-scoped settings narrow, never widen

```rust
/// The settings a mission fixes at creation.
pub struct MissionParams {
    /// The retention policy this mission runs. At or above the chain's floor.
    pub retention_policy: EpochRetentionPolicyId,
    /// The participant ceiling. At or below the chain's bound.
    pub max_participants: u32,
    /// The lifetime in epochs. At or below the chain's bound.
    pub ttl_epochs: u64,
    /// The governance model. One the chain permits.
    pub governance_model: GovernanceModelId,
}

impl MissionParams {
    /// Refuse any value that widens a chain-fixed bound.
    pub fn validate_against(&self, bounds: &MissionBounds) -> Result<(), MissionConfigError>;
}
```

**C6.1 — the rule.** A mission-scoped setting MAY narrow a chain-level bound and
MUST NOT widen one. `validate_against` refuses:

| Condition                                                                | Refusal                       |
| ------------------------------------------------------------------------ | ----------------------------- |
| `retention_policy` weaker than `min_retention_policy`                    | `WidensRetentionFloor`        |
| `max_participants` above `max_participants` when the chain's is non-zero | `WidensParticipantBound`      |
| `ttl_epochs` above `max_ttl_epochs` when the chain's is non-zero         | `WidensLifetime`              |
| `governance_model` not in `permitted_governance_models`                  | `GovernanceModelNotPermitted` |

**C6.2 — why the exception exists.** Some missions are short-lived, and
requiring a governance amendment per mission would make a mission whose lifetime
is shorter than an amendment delay unimplementable. The exception is a
**narrowing**, so it cannot be used to escape a governance decision: a mission
can be stricter than the chain, never more permissive.

**C6.3 — the carrier already exists.** RFC-0855 §2.2's `MissionDescriptor`
carries `governance_model`, `cryptographic_suite`, `max_participants`,
`min_participants`, `ttl_epochs` and `flags`, with a fixed canonical
serialization order. `MissionParams` names the subset this RFC bounds and MUST
NOT introduce a parallel descriptor. A mission's settings live in the descriptor
RFC-0855 already specifies.

**C6.4 — a mission cannot change a chain-fixed setting.** Under `ChainFixed`, a
mission does not select a retention policy at all: the chain names it, and
`min_retention_policy` equals it. A mission that wants a different policy is a
request for a chain amendment.

### C7 — the retention record chains to its predecessor

```rust
/// One retained fact about one identity at one epoch.
pub struct EpochRetentionRecord {
    /// The identity the record is about, canonical wire form.
    pub identity: String,
    /// The epoch this record covers. Never `RESERVED_EPOCH`.
    pub epoch: u64,
    /// The hash of the predecessor record for this identity.
    pub previous: [u8; 32],
    /// The retained fact, DCS-encoded.
    pub body: Vec<u8>,
}

/// A record plus the root key's signature over it.
pub struct SignedEpochRecord {
    /// The record.
    pub record: EpochRetentionRecord,
    /// The root key's signature, per RFC-0983's authorized write.
    pub signature: Vec<u8>,
}

/// Proof that a prefix of an identity's records was not rewritten.
pub struct ConsistencyProof {
    /// The earlier record's epoch.
    pub first: u64,
    /// The later record's epoch.
    pub second: u64,
    /// The Merkle path. Empty when `first == second`.
    pub path: Vec<[u8; 32]>,
}
```

**C7.1 — the first record's predecessor is a defined constant.** The genesis
record's `previous` is `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ identity)` rather
than zero, so a chain that starts mid-history is distinguishable from a chain
whose first record was dropped.

**C7.2 — verification order is fixed.** A verifier MUST check the signature
first and the linkage second. A record whose linkage is valid and whose signature
is not is a record anyone could have written.

**C7.3 — the trivial consistency case is an empty path, not an error.** When
`first == second`, the proof is empty and the result is a defined outcome. An
empty path is what a correct proof looks like for a prefix of length equal to the
whole.

**C7.4 — the ledger's writer is not a second authority.** `APPEND_ONLY_LEDGER`'s
records are written through RFC-0983's authorized write, authorized by the
identity's **root** key. This answers RFC-0984's Q4: whoever holds the ledger
does not decide what it contains, because a record that does not verify against
the root key is refused at the storage boundary.

**C7.5 — the chain's own gap is declared, not implied.** A writer that rewrites
the whole chain from genesis and re-signs every record produces a chain that
verifies. RFC-0984's `RetentionGap` gains a variant for it:

```rust
pub enum RetentionGap {
    /// Reuse of an epoch the retained record no longer holds.
    EvictedEpochReuse,
    /// Loss of the retained record itself — a storage reset.
    RecordLoss,
    /// A holder that under-declares its own epoch history.
    HolderMisreporting,
    /// A whole chain rewritten and re-signed from genesis.
    WholeChainRewrite,
}
```

**C7.6 — a regime transition does not erase what precedes it.** A transition is
a governance act, and it is recorded as an entry in the same chain. A chain that
moves from `APPEND_ONLY_LEDGER` to `METHOD_SET_ONLY` keeps every record written
before the transition; what changes is what **new** writes must do. This answers
RFC-0984's Q2: the ledger is still consulted for epochs before the transition,
because a chained record remains verifiable regardless of the policy in force
when it was written.

### C8 — the unit of `revoked_at` is an epoch

RFC-0979's Q2 asks what unit `revoked_at` carries, and records that until an RFC
defines it, a verifier cannot decide whether a signature was valid when it was
made. This RFC defines it.

**C8.1 — the unit.** `revoked_at` is an **epoch index**, not a wall-clock
instant. `RESERVED_EPOCH` MUST be refused as a value; it is the tree's reserved
zero, not "never revoked", and an absent revocation is `None`.

**C8.2 — why not a timestamp.** A single stamp cannot bound the interval in
which a key was valid, which is why the equivalent external specification
requires a **pair** of document-version metadata properties rather than one. The
tree's epoch is an index with a bounded real-time window, so an epoch is
placeable without being a clock reading — and RFC-0984's determinism rule
forbids a retention decision from reading a clock.

**C8.3 — the validity rule.** A signature made by a method that has since been
revoked is valid **iff** the key's epoch is strictly less than `revoked_at`.

This is decidable without a document version, because RFC-0979's derivation
binds `key_epoch` into the operational key itself: a signature by the
operational key of epoch _e_ is identifiable as epoch _e_. The verifier
compares two integers.

**C8.4 — revocation is not retroactive.** A signature valid when it was made
stays valid. This is the position the external specification states normatively,
and it is what makes RFC-0984's `METHOD_SET_ONLY` a complete policy rather than a
weaker compromise: absence from the latest document is the universal revocation
mechanism, and the retained record exists to answer the _earlier_ question, not
to undo it.

### C9 — an extension policy's strength is recorded, not trusted

RFC-0984's Q3 asks whether a third party's extension policy may declare
strength, because R5's downgrade floor built on unreviewed claims is only as good
as the claims.

**C9.1 — an extension id has no canonical strength.** The registry records an
extension policy's declared strength, and the floor compares **canonical**
strengths only.

**C9.2 — moving to an extension id is treated as a downgrade.** A document
moving from a canonical policy that declares `EnforcementClass::Refuses` to an
extension id MUST be refused with `RetentionDowngrade`, whatever strength the
extension declares. An unreviewed claim cannot raise a floor.

**C9.3 — moving from an extension id to a canonical one is always permitted.**
The floor constrains weakening, not strengthening.

### C10 — the scope kind an identity needs

RFC-0984's Q5 asks whether `SCOPE_MAPPED` needs a new scope kind, because a DID
identity is none of `MISSION`, `DOMAIN` or `SHARD`, and an extension-range scope
kind is not agreed state.

**C10.1 — a canonical kind is allocated.** `octo-scope::ScopeKind` gains
`IDENTITY = 0x0004`, in the canonical band. An identity-scoped policy mapping is
then agreed state, and RFC-0984's §R4 constraint — an extension-range id may not
refuse — applies to scope kinds exactly as it applies to policy ids.

**C10.2 — the subject is the identity's canonical hash.** `ScopeId::new(ScopeKind::IDENTITY, hash)`
where `hash` is the identity's canonical hash, so two readers derive the same
scope from the same identity.

**C10.3 — this is an amendment to `octo-scope`'s canonical band**, which is code
plus a declared allocation. It lands as a mission, not as an edit to an RFC.

### C11 — an unconfigured chain refuses

RFC-0984's Q1 asks whether an unconfigured chain should bind a default regime or
refuse writes until a regime is bound, and records that a default is still a
choice a reader may mistake for a recommendation.

**C11.1 — an unconfigured chain refuses writes.** The refusal is
`ChainConfigError::UnconfiguredChain`. Every surveyed precedent refuses rather
than defaults: a privileged parameter update from a non-authority fails, and
there is no direct path to it at all.

**C11.2 — genesis names the regime.** The default _binding_ is removed; the
built-in _policies_ remain. Shipping four canonical policies is a toolbox;
binding one to a chain is configuration, and configuration belongs at genesis.

**C11.3 — the refusal is surfaced at genesis, not at first write.** A chain
whose genesis material omits a regime is a configuration error at the point
where the tree says configuration belongs.

## Determinism Requirements

1. `amend_params` MUST be a pure function of the stored authority, the supplied
   replacement value, the proof, and the current epoch. No wall clock, no
   randomness.
2. The epoch boundary MUST come from `ChainEpochSource`'s epoch index. Two
   readers at the same epoch MUST see the same active params.
3. `proposal_id` MUST be a pure function of its six arguments, and the fold in
   §C3.2 MUST be by acceptance order, which is the order the pending list holds.
4. `validate_against` MUST be a pure function of `MissionParams` and
   `MissionBounds`. A mission's settings MUST NOT be resolved by arrival order.
5. A record's `previous` MUST be the hash of the record at the immediately
   preceding epoch for that identity, or the genesis constant when there is none.

## Error Handling

| Condition                                    | Refusal                    | Fail-closed |
| -------------------------------------------- | -------------------------- | ----------- |
| no genesis record for the chain              | `UnconfiguredChain`        | yes         |
| caller is not the stored authority           | `InvalidAuthority`         | yes         |
| proof does not verify                        | `ProofRejected`            | yes         |
| replacement value fails validation           | `Invalid(ParamsViolation)` | yes         |
| payload not covered by the proposal identity | `PayloadNotCovered`        | yes         |
| a third pending amendment                    | `AmendmentConflict`        | yes         |
| boundary earlier than the delay permits      | `DelayNotElapsed`          | yes         |
| a mission widens a bound                     | the `MissionConfigError`   | yes         |
| an extension id reached by a downgrade       | `RetentionDowngrade`       | yes         |

Every refusal is fail-closed. An unconfigured chain, an unknown policy id and an
unverifiable proof are all refusals rather than defaults, because a default is a
choice made on a reader's behalf by whoever wrote the fallback.

## Implicit Assumptions Audit

| Assumption                                                   | Where relied upon | Blast radius if false                                                   | Status                                                                                    |
| ------------------------------------------------------------ | ----------------- | ----------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| A chain's genesis is agreed by every node in it              | §C1, §C3          | two readers hold different params; RFC-0978 classes it HIGH             | Enforced by construction: params are keyed by `ChainId`, which already keys registry rows |
| The amendment authority's root key is not compromised        | §C2               | params can be rewritten by an attacker                                  | Inherited from RFC-0983; the mitigation is root-key custody, not a protocol rule          |
| An epoch index is agreed and monotone                        | §C3, §C8          | a boundary fires at different times; revocation compares across readers | `ChainEpochSource` is the tree's epoch substrate; a reader that cannot resolve it refuses |
| A proposal's stored fields are those that were voted on      | §C4               | an executor applies a payload nobody approved                           | Enforced by §C4.3's storage-against-derivation check, which is a test, not a convention   |
| A ledger holder does not rewrite and re-sign the whole chain | §C7               | the chaining guarantee is weaker than it reads                          | Declared as `RetentionGap::WholeChainRewrite` rather than left implied                    |
| A mission's descriptor is the one RFC-0855 specifies         | §C6               | two parallel mission carriers                                           | Enforced by §C6.3: `MissionParams` names a subset, it does not replace the descriptor     |

## Security Considerations

**A payload substituted after approval.** The proposal identity covers the
payload, and the executor re-derives it (§C5.1). A substituted payload fails the
re-derivation before any applier sees it.

**An amendment applied by the wrong party.** The authority check is at the write
(§C2.1) and uses a root-key proof, so a compromised node's operational key
cannot amend a chain's params.

**An amendment that takes effect immediately.** Refused by construction: the
write returns a pending entry and the boundary is at least one epoch away
(§C3.1). A reader in the interval sees one configuration.

**A mission used to escape a governance decision.** Refused by §C6.1: a mission
may narrow a bound and never widen one, and under `ChainFixed` it does not select
a policy at all.

**A rewritten history.** The chain commits each record to its predecessor, so a
rewrite of any earlier record invalidates every later one. A rewrite of the
**whole** chain is not detectable from the chain alone, and §C7.5 declares that
gap rather than implying a guarantee.

**A revoked key's old signature.** Valid by §C8.4, deliberately. Revocation
nullifies future use, not past use, and the epoch comparison makes the boundary
decidable.

## Adversary Analysis

| Adversary                            | Capability                         | What stops it                                                                                   |
| ------------------------------------ | ---------------------------------- | ----------------------------------------------------------------------------------------------- |
| Compromised node                     | holds an operational key           | §C2.1 requires the root key; an operational key cannot amend params                             |
| Malicious governance majority        | approves any payload               | bounded by `MissionBounds` and by the delay; cannot widen a chain-fixed bound                   |
| Executor operator                    | controls the executor              | holds no key; re-derives identity; cannot apply an unapproved payload                           |
| Ledger holder                        | controls ledger storage            | records verify against the root key at the storage boundary (§C7.4)                             |
| Chain participant with a stale epoch | reads params one epoch behind      | the boundary is deterministic from the epoch index; a stale reader is detectable, not divergent |
| Whole-chain rewriter                 | rewrites and re-signs every record | not stopped by the chain; declared as `RetentionGap::WholeChainRewrite`                         |

## Economic Analysis

This RFC adds no token, no fee and no stake. Its cost is state: a chain holds one
active params value and at most two pending entries, and an identity's retention
ledger holds one record per epoch it retains. The ledger's growth is the
retention policy's cost, which is why `METHOD_SET_ONLY` exists and why RFC-0984
declares it honestly rather than treating it as a failure.

## Compatibility

The tree is pre-production, so every change here is a **clean break**:

| Change                                     | Break                                                                     |
| ------------------------------------------ | ------------------------------------------------------------------------- |
| `proposal_id` becomes a derived `[u8; 32]` | a monotonic `u64` counter is deleted in the same change                   |
| `GovernanceProposal` gains a payload       | a proposal without one is not constructible                               |
| An unconfigured chain refuses              | RFC-0984's default binding is deleted in the same change                  |
| `RetentionGap` gains a variant             | the enum is not `#[non_exhaustive]`; the variant lands with the amendment |
| `ScopeKind::IDENTITY` is allocated         | the canonical band's upper bound moves from `0x0003` to `0x0004`          |

No compatibility window, no dual-write period, no dated retirement. A wire shape
that must change under a deployed fleet gets a new kind id then, by the RFC that
introduces it.

## Test Vectors

**TV-0985-1 — proposal identity.** Inputs are fixed test values, not
production values. `PROPOSAL_ID_DOMAIN` is
`cipherocto/governance-proposal-id/v1` (35 bytes).

```text
decision                = PolicyModification (0x0005)
payload.kind            = 0x0001
payload.body            = 0x00 (empty, for the vector only)
voting_opens_at_millis  = 1_700_000_000_000
voting_closes_at_millis = 1_700_086_400_000
quorum_bps              = 3333
approval_bps            = 6667
```

The expected digest is **outstanding**. The DCS encoding of the six-field struct
must be pinned against an independent DCS implementation before this vector is
claimed, for the same reason RFC-0983's document-body vector is outstanding: a
vector computed only by the implementation that defines the encoding verifies
nothing. The vector's **inputs and field order are normative now**; its digest
is not yet.

**TV-0985-2 — the trivial consistency proof.** `first == second` yields an empty
`path`. This is a definitional vector and holds by §C7.3.

## Alternatives Considered

**A params struct per module, as Cosmos does.** Rejected as a shape for this
tree: the tree's configuration surfaces are few and the per-module keeper pattern
brings an address-based authority the tree does not have. The transferable parts
— authority fixed at genesis, checked at the write, whole-value replacement — are
adopted in §C1 and §C2.

**Node-local configuration.** Rejected outright, as RFC-0984 already rejected it:
two readers resolving differently hold different state, and RFC-0978 classes an
unrecoverable divergence as HIGH.

**A default regime for an unconfigured chain.** Rejected in §C11. Every surveyed
precedent refuses rather than defaults, and a default binding is a choice made on
a reader's behalf.

**A payload as opaque calldata.** Rejected. An opaque call makes a proposal's
effect unreviewable without a chain to simulate it against. A typed
`PayloadKind` plus a registered applier keeps the effect reviewable and keeps the
kind set open.

**A central enum of payload kinds.** Rejected under the extension-over-
enumeration principle: a typed discriminator with an extension band lets a third
party add a payload kind without a central edit.

**Storing the approved payload separately from the proposal.** Rejected: the
payload is part of the proposal's identity (§C4.1), so a separate store is a
second thing that must be kept consistent, and the executor's re-derivation would
be checking a join.

**Making the executor an authority.** Rejected. An executor that holds its own
permission is a second authority beside the root key, and the whole point of
routing the write through `amend_params` is that it is not.

## Implementation Phases

| Phase | Scope                                                                                |
| ----- | ------------------------------------------------------------------------------------ |
| 1     | `ChainParams`, `ChainGenesis`, `validate`, the unconfigured-chain refusal            |
| 2     | `ProposalPayload`, the derived `proposal_id`, the storage-against-derivation test    |
| 3     | `PendingAmendment`, the active/pending pair, the epoch boundary                      |
| 4     | `PayloadApplier` registry, `ProposalExecutor`, the `Approved → Executed` transition  |
| 5     | `MissionParams`, `MissionBounds`, `validate_against`                                 |
| 6     | `EpochRetentionRecord`, `SignedEpochRecord`, `ConsistencyProof`, `WholeChainRewrite` |
| 7     | `ScopeKind::IDENTITY`, and the `revoked_at` epoch unit on `VerificationMethod`       |

Each phase is one claimable mission. Phase 2 changes a type every governance
caller reads, so it lands with its own conformance test in the same change.

## Key Files to Modify

| Path                                          | Change                                        |
| --------------------------------------------- | --------------------------------------------- |
| `crates/octo-ident/src/chain.rs`              | genesis binding alongside the namespace table |
| `crates/octo-governance-core/src/proposal.rs` | the payload field and the derived identity    |
| `crates/octo-governance/src/`                 | the executor and the applier registry         |
| `crates/octo-network/src/mon/governance.rs`   | the `Approved → Executed` caller              |
| `crates/octo-scope/src/lib.rs`                | `ScopeKind::IDENTITY`                         |
| `crates/octo-ident/src/rich_document.rs`      | `revoked_at` becomes an epoch index           |

## Future Work

- **The RFC-0858 family-table row.** RFC-0979's label `ocrypt:identity:v1:operational`
  is absent from RFC-0858 §4.1's table, and RFC-0853 §10 is unambiguous that no
  derivation may run through the extract-and-expand primitive unless its label is
  in that table. An amendment adds the row and settles RFC-0858's own wording
  tension between its two scoping sentences. The row's content is specified by
  RFC-0979's derivation; this RFC does not restate it.
- **The RFC-0855 `mission_hash` amendment.** RFC-0855 §2.1 derives `mission_hash`
  from `creator_peer_id ‖ creation_epoch ‖ genesis_nonce` alone, while §2.2's
  descriptor carries `governance_model`, `cryptographic_suite`, `ttl_epochs`,
  `flags`, `max_participants` and `min_participants`. Two missions with the same
  creator, epoch and nonce but different settings collide. The amendment widens
  the derivation to cover every descriptor field that determines what the mission
  is, excluding `descriptor_version` (optimistic concurrency) and `mission_root`
  (derived after genesis).
- **A second chain namespace.** Nothing here assumes one chain, and nothing here
  makes a second chain easy: `RFC_CHAIN_NAMESPACES` is an RFC allocation.
- **Cross-chain params migration.** Out of scope; a chain's params are its own.

## Rationale

**Why the chain is the root and not a governance contract.** A chain is already
the agreed namespace in this substrate — `ChainId` keys the registry's rows —
so making it the configuration root stops the regress without inventing a new
root. Parametrizing below a fixed root is the same resolution RFC-0984 reached
for policy selection.

**Why mission settings are a narrowing.** The exception exists because some
missions are shorter-lived than an amendment delay. Making the exception a
narrowing means it cannot be used to escape a governance decision, so the
exception's convenience costs no security.

**Why the executor holds nothing.** An executor that holds its own permission is
a second authority. Routing every payload through the authority-checked write
path means a compromised executor can do exactly what a compromised governance
majority can do, and nothing more.

**Why `revoked_at` is an epoch.** A timestamp cannot bound an interval, and a
retention decision that read a clock would make two readers disagree for reasons
no entry explains. The epoch is placeable, agreed, and monotone.

**Why the outstanding vector is recorded as outstanding.** A vector computed only
by the implementation that defines the encoding verifies nothing. Recording the
inputs as normative and the digest as outstanding is more useful than a digest
nobody can check.

## Open Questions

**Q1 — the `MissionBounds` band's interaction with `DOCUMENT_NAMED`.** §C6.4 says
a mission does not select a policy under `ChainFixed`. Under `DocumentNamed` the
document names the policy and the chain's `retention_policy` is a floor. A
mission's `MissionParams.retention_policy` is then redundant with the document's
field, and two fields naming one policy is a divergence surface. This RFC does
not say which one wins.

**Q2 — whether the executor may execute a proposal whose payload kind is
unregistered.** §C5 dispatches through the applier registry, and an unregistered
kind has no applier. The refusal is `UnknownPayloadKind`, which is
fail-closed — but a governance decision that can never be applied is a decision
the chain accepted and cannot honour, and this RFC does not say whether an
unregistered kind should be refused at **proposal** time instead.

**Q3 — the retention ledger's location.** §C7.4 routes writes through RFC-0983's
authorized write, which fixes the authority. It does not fix where the ledger
lives: in the identity's storage, beside it, or in a chain-level store. The
policy's contract does not depend on the answer, and the answer is a deployment
choice this RFC does not make.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-11 | Initial draft. Specifies the params carrier and genesis binding, the authority-checked amendment write, the pending/active pair with an epoch boundary, the payload-carrying proposal with a derived identity, the executor, the mission narrowing rule, the chained retention record with a consistency proof, the epoch unit of `revoked_at`, the extension-strength rule, the identity scope kind, and the unconfigured-chain refusal. Answers RFC-0984's Q1 to Q5 and RFC-0979's Q2. |

## Related RFCs

| RFC      | Relationship                                                                                      |
| -------- | ------------------------------------------------------------------------------------------------- |
| RFC-0853 | The primitive, and the tree-wide exhaustiveness clause that makes RFC-0979's label a missing row. |
| RFC-0855 | `MissionDescriptor` is the mission carrier; `mission_hash` needs the widening amendment.          |
| RFC-0858 | The family table the label amendment extends.                                                     |
| RFC-0975 | The proof substrate every privileged write here reuses.                                           |
| RFC-0978 | The apply contract that makes a non-agreed configuration a divergence.                            |
| RFC-0979 | The derivation whose label needs a row, and whose Q2 this RFC answers.                            |
| RFC-0983 | The authorized write this RFC's ledger records go through.                                        |
| RFC-0984 | The seam this RFC binds at genesis and records against; its Q1 to Q5 are answered here.           |
