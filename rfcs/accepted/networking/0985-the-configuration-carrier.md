---
title: "RFC-0985: The Configuration Carrier"
status: Accepted
version: 0.7.1
created: 2026-12-11
updated: 2026-12-18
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

Accepted (2026-12-16), v0.7.1.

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

The design follows four invariants, surveyed across six external systems, four
of which arrived at the four invariants independently, in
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

| RFC      | Relationship                                                                                                                                                                                                                                      |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0853 | §1.1 is the normative extract-and-expand primitive. §Test Vector 1: Identity Derivation owns the `ocrypt:identity:v1` domain — **not §3**, which declares the `OverlayIdentity` struct and no derivation.                                         |
| RFC-0855 | §2.1 owns `mission_hash`; §2.2 owns `MissionDescriptor`; §3.3 owns mission genesis. RFC-0855 v1.3.0 amends §2.1 and §2.2 to add `retention_policy` to the descriptor and widen `mission_hash` over the descriptor settings (§C6.3, §Future Work). |
| RFC-0858 | §4.1 owns the ORR family table. RFC-0979's Q1 records that the table's scope is settled in RFC-0858 v1.113.0 as RFC-0858's own labelled derivations, and thirteen labels in the tree sit outside it.                                              |
| RFC-0975 | `resolve_actor` — the key-holder proof verification this RFC's §C2.2 reuses.                                                                                                                                                                      |
| RFC-0976 | `IdentityProof` and `ProofPurpose`. An earlier revision of this table attributed both to RFC-0975, where neither appears.                                                                                                                         |
| RFC-0978 | The apply contract: a reader's resolution must be a pure function of agreed state.                                                                                                                                                                |
| RFC-0979 | The derivation whose admissibility RFC-0979's Q1 settles (narrow scope) and whose `revoked_at` unit this RFC defines (§C8).                                                                                                                       |
| RFC-0983 | The root-key-authorized write at the storage boundary; this RFC's ledger writes go through it. It also declares `request_context`, which no Accepted RFC owns — see below.                                                                        |
| RFC-0984 | The retention policy seam this RFC binds at genesis and records against.                                                                                                                                                                          |

**`request_context` has no Accepted RFC.** This RFC and RFC-0983 both cite it as
existing substrate, and it is implemented at
`crates/octo-ident/src/derived_identity.rs:323`. **No Accepted RFC specifies it.**
An implementation reading only the Accepted set cannot build it, and §C2.2's
context construction would be unverifiable against any accepted text. RFC-0983
§Algorithms specifies the construction and its collision property; that
specification should be promoted or an Accepted RFC should adopt it. This RFC
records the gap rather than quietly depending on a Draft.

**Undeclared dependencies, added.** RFC-0126 (the DCS encoding §C4.1's preimage
uses), RFC-0009 (the algorithm registry a proof's algorithm dispatches through),
and RFC-0984's `RetentionStrength` are all relied upon and were absent from an
earlier revision of this table. RFC-0984's `RetentionStrength` is named in
§C1.2, §C6.1 and §C9. RFC-0855p-b is listed as optional: it is referenced only
through RFC-0855's mission surface, and this RFC does not read it directly.

### Requires / Optional

**Required** — this RFC cannot be implemented without them.

| RFC      | What is required                                                                |
| -------- | ------------------------------------------------------------------------------- |
| RFC-0853 | §1.1's extract-and-expand primitive, used by RFC-0979's derivation              |
| RFC-0975 | `resolve_actor`, for §C2.2's proof verification                                 |
| RFC-0976 | `IdentityProof` and `ProofPurpose`                                              |
| RFC-0978 | the apply contract §Determinism Requirements relies on                          |
| RFC-0979 | the derivation, and the `revoked_at` unit §C8 defines                           |
| RFC-0983 | the authorized write §C7.4 routes ledger records through, and `request_context` |
| RFC-0984 | the regime set, the policy id namespace and `RetentionStrength`                 |
| RFC-0855 | `MissionDescriptor` and `mission_hash`, which §C6 narrows                       |
| RFC-0126 | the DCS encoding §C4.1's preimage is built from                                 |
| RFC-0009 | the algorithm registry a proof's algorithm dispatches through                   |
| RFC-0010 | the canonical DID form §C7's `identity` field carries                           |
| RFC-0137 | the amendment that deletes RFC-0009's restatement of that payload               |

**Optional** — this RFC composes them where present and does not require them.

| RFC         | What is used where present                                                           |
| ----------- | ------------------------------------------------------------------------------------ |
| RFC-0858    | §4.1's salt rule and family table. §C1.6's `blocks_per_epoch` does not depend on it. |
| RFC-0855p-b | referenced by RFC-0855's mission surface; not read directly by this RFC              |

**The 2-cycle with RFC-0984.** RFC-0984 depends on this RFC's `ChainGenesis` to
bind a regime to a chain (§Selection), and this RFC depends on RFC-0984's regime
set and `RetentionStrength`. That is a genuine cycle and it is deliberate: the
two are one mechanism split across two documents. §2-Cycle Atomic Promotion Tag
states the exemption.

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
`RFC_CHAIN_NAMESPACES` holds the chain-namespace tags and no configuration. A search for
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

### Role/Authority Coverage Table

| Role                | Identifier                             | Authority scope                     | Lifecycle                                                                            | Source/Ref     |
| ------------------- | -------------------------------------- | ----------------------------------- | ------------------------------------------------------------------------------------ | -------------- |
| Genesis author      | the `ChainGenesis` value itself        | bind once, at genesis               | one-shot; a second binding for the same chain is not a transition this RFC specifies | §C1.4, §C11    |
| Amendment authority | `AmendmentAuthority::authority_did`    | sign a params amendment             | key-bound; a rotated root is a different identity                                    | §C1.5, §C2.1   |
| Governance model    | `AmendmentAuthority::governance_model` | approve a payload-carrying proposal | genesis-fixed; **not amendable** (§C1.5.1)                                           | §C1.5, §C2.2.1 |
| Executor            | the `ProposalExecutor` instance        | none — it verifies and transitions  | stateless with justification: a validating function                                  | §C5            |
| Mission creator     | the mission's descriptor               | narrow a chain bound, at creation   | one-shot per mission; a change is a new mission                                      | §C6            |
| Params store        | the store keyed by `ChainId`           | none — it stores and refuses        | stateful, single-writer                                                              | §C2, §C3       |

**Two rows are "none — it verifies".** The executor and the params store both
hold no authority of their own; they are the two places a refusal is produced.
An implementation MUST NOT give either a stored permission, because a stored
permission at a verification point is a second authority.

### Role transitions

| Transition               | Trigger                                      | Deterministic? | Side effects                                    | Signing requirement                    |
| ------------------------ | -------------------------------------------- | -------------- | ----------------------------------------------- | -------------------------------------- |
| Chain becomes configured | a `ChainGenesis` is bound                    | yes            | the active params are set; pending is empty     | none — genesis material is not a write |
| Proposal is approved     | the governance model reaches its thresholds  | yes            | the proposal's state becomes `Approved`         | the model's own signing                |
| Proposal executes        | the executor re-derives the identity (§C5.1) | yes            | a `PendingAmendment` is stored                  | root key, at the write (§C2.1)         |
| Pending applies          | the chain's epoch reaches `applies_at_epoch` | yes            | active params are replaced; the entry is pruned | already discharged                     |
| Mission is created       | a `MissionParams` passes `validate_against`  | yes            | the mission's settings are fixed                | the mission's own signing              |

**There is no transition that amends `AmendmentAuthority`.** §C1.5.1 states why:
an amendment that could change who approves amendments is a bootstrapping
escape, so the authority is genesis-fixed and `amend_params` refuses to write it.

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
///
/// `#[repr(u8)]` with the explicit 1-based discriminants RFC-0984 §Selection
/// allocates, which §C4.1.3 pins as the DCS enum tags inside the
/// amendment-context preimage. The two declarations are identical.
#[repr(u8)]
pub enum BindingRegime {
    /// The chain names one policy. No per-document choice.
    ChainFixed = 1,
    /// The document names the policy; the id is in the signed body.
    DocumentNamed = 2,
    /// The document names a scope; governance maps scope to policy.
    ScopeMapped = 3,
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
    /// The policy each identity scope resolves to. Consulted under
    /// `ScopeMapped` — the document names a scope and this map says which
    /// policy that scope carries. Keyed by the identity's scope (§C10.2) and
    /// published by governance through the chain's amendment path (§C10.4).
    /// A scope **absent** from this map resolves to nothing, and a write
    /// naming an absent scope is refused rather than defaulted (§C10.4).
    pub retention_scope_policy: BTreeMap<ScopeId, EpochRetentionPolicyId>,
    /// The governance model whose approval the executor requires. MUST equal
    /// `AmendmentAuthority::governance_model`, which is the authoritative one
    /// (§C1.5). Present here so a reader holding only the params can see it.
    pub governance_model: GovernanceModelId,
    /// The number of finalized blocks one epoch spans. **This is the parameter
    /// that produces the epoch index** — `ChainEpochSource` divides the finalized
    /// height by it. At least 1.
    pub blocks_per_epoch: u64,
    /// The chain's **declared** epoch duration in milliseconds. A rendering hint
    /// only: it does NOT produce the epoch index and MUST NOT be used to derive
    /// one. See §C1.6.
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
    /// The governance model that must approve the proposal carrying it. **This
    /// is the authoritative field**, it is fixed at genesis, and it is NOT
    /// amendable (§C1.5).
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

/// The inputs `ChainParams::validate` reads. Carrying them in one value keeps
/// validation a pure function and gives the genesis-time `genesis_epoch` and
/// authority a defined source instead of ambient state.
pub struct ParamsValidationContext<'a> {
    /// The chain's genesis epoch: at a genesis binding, the
    /// `ChainGenesis.genesis_epoch` being bound; on an amendment, the stored
    /// genesis epoch.
    pub genesis_epoch: u64,
    /// The authority the check runs against: the authority being bound at
    /// genesis, or the stored authority on an amendment.
    pub authority: &'a AmendmentAuthority,
    /// A frozen view of the retention-policy registry (RFC-0984 §R4), taken
    /// before the call. Validation never reads the live registry.
    pub retention_registry: &'a EpochRetentionPolicySnapshot,
}

impl ChainParams {
    /// Validate the replacement value against the full context. Refuses the
    /// conditions in the §C1.2 table.
    pub fn validate(&self, ctx: &ParamsValidationContext<'_>) -> Result<(), ParamsViolation>;
}
```

**C1.1 — whole-value replacement.** An amendment supplies the complete
`ChainParams`. There is no delta form. A delta form makes the post-state a
function of the pre-state the reader happens to hold, which is exactly the
divergence RFC-0978 classes HIGH.

**C1.2 — validation before storage.** `ChainParams::validate` MUST run before a
genesis binding or an amendment is stored, validates the receiver `self`
against the `ParamsValidationContext` declared in §C1, and reads no ambient
state beyond those two values. The context's
`genesis_epoch` is `ChainGenesis.genesis_epoch` at a genesis binding and the
stored genesis epoch on an amendment; its `authority` is the authority being
bound at genesis and the stored authority on an amendment; its
`retention_registry` is the frozen `EpochRetentionPolicySnapshot` (RFC-0984
§R4). It MUST refuse:

| Condition                                                                                               | Refusal                       |
| ------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `ctx.genesis_epoch == RESERVED_EPOCH`                                                                   | `ReservedEpoch`               |
| `blocks_per_epoch == 0`                                                                                 | `ZeroBlocksPerEpoch`          |
| `epoch_length_ms == 0`                                                                                  | `ZeroEpochLength`             |
| `amendment_delay_epochs == 0`                                                                           | `ZeroAmendmentDelay`          |
| a canonical id outside its allocated band                                                               | `UnallocatedId`               |
| `strength(min_retention_policy)` below `strength(retention_policy)`                                     | `MissionBoundBelowFloor`      |
| `min_retention_policy` an extension id, so its strength is unknown (§C9)                                | `MissionBoundBelowFloor`      |
| the chain's `retention_policy` an extension id, so the chain's floor has no comparable strength (§C9.1) | `ChainPolicyNotCanonical`     |
| `permitted_governance_models` empty, or missing the chain's                                             | `GovernanceModelNotPermitted` |
| `governance_model` not equal to `ctx.authority.governance_model` (§C1.5)                                | `AuthorityModelMismatch`      |
| a scope key in `retention_scope_policy` that is not an `IDENTITY` scope (§C10.2)                        | `UnallocatedScopeKind`        |
| a policy id in `retention_scope_policy` outside its allocated band                                      | `UnallocatedId`               |

**The chain's own policy must be a canonical id.** The chain's floor is
`min_retention_policy`, and the floor is compared against the chain's
`retention_policy`: the chain states the weakest policy a mission may not go
below, and that comparison needs both sides to have a canonical strength. An
extension id has none (§C9.1), so a chain whose own policy is an extension id
has a floor no reader can evaluate, and two implementations could land
different outcomes on the same params. The amendment is therefore refused
before storage, with `ChainPolicyNotCanonical`.

This is a refusal of the chain's **configuration**, and it is not §C9.2's
refusal. §C9.2 refuses a document that moves to an extension id; this refuses
a chain that names one. RFC-0984 §R5 says a rule refusing a chain-level
weakening belongs at `amend_params` or at `ChainParams` validation rather than
at a per-write comparison, and this is that rule. It refuses only the
extension-id case, because that is the case where the floor is unevaluable: a
transition between two canonical ids is a governance act that §C7.6 sanctions,
and §C9.3 still permits a chain to move from an extension id back to a
canonical one.

**The strength comparison uses `RetentionStrength` and never the id.** RFC-0984
§R2 declares the ordered enum and requires `strength()` on every policy; the ids
are in design order, not strength order, so comparing them would invert the
floor for `MARK_AND_REPORT` against `APPEND_ONLY_LEDGER`.

**C1.3 — the regime and the policy agree.** `ChainFixed` names a policy in
`retention_policy` and the id MUST be registered. `DocumentNamed` and
`ScopeMapped` leave the choice to the document, and `retention_policy` then
names the **floor** a document may not go below. The floor is enforced on
every write, including a first write: under `DocumentNamed` the registry's
`resolve_for_document` refuses an incoming resolved policy with lower
`RetentionStrength` than the floor with
`RetentionSelectionError::BelowChainFloor`, and under `ScopeMapped` the storage
boundary enforces the same comparison over the active `retention_scope_policy`
mapping and raises the same refusal (RFC-0984 §R4, §R5). A floor is a bound,
not a default: a document that names nothing under `DocumentNamed` is refused
with `RetentionSelectionError::InvalidSelection`, because a missing field is
not a choice. Under `ScopeMapped` the document names a **scope**, and the
scope's policy is read from `retention_scope_policy` (§C10.4); a scope absent
from that map resolves to nothing and the write is refused for the same reason
a missing field is refused. The document field that carries the id or scope,
its DCS encoding and the regime shape rule are RFC-0984 §R6.

**C1.4 — genesis is the only entry.** A chain's params enter the tree only
through `ChainGenesis`. There is no default params value, no implicit binding
and no environment override. A chain with no genesis record is **unconfigured**
and refuses writes (§C11).

**C1.4.1 — a chain's configuration is its own.** The store is keyed by
`ChainId`, so every piece of state — the bound genesis, the active params, the
pending amendments and the `retention_scope_policy` mapping — belongs to exactly
one chain. Two configured chains hold independent state: a configuration read
for one chain never returns another's, and a chain with no genesis record
refuses with `UnconfiguredChain` even when another chain is configured. The
properties that follow are requirements, not conveniences:

- **A document write resolves only its chain's params.** The admission boundary
  takes the `ChainId` the document names and reads that chain's active params
  under §C10.4. A scope present in another chain's `retention_scope_policy`
  mapping and absent from this chain's is refused `ScopeNotMapped`; the other
  chain's mapping is never consulted.
- **An amendment names one chain and reaches only it.** `amend_params` is
  looked up under the `ChainId` in the request, so an amendment naming one chain
  cannot amend another. A proposal naming a different chain is refused
  `ChainMismatch` (§C2.2), and a proof made over one chain's amendment context
  is refused `ProofRejected` (§C2.5) at the other chain's write.
- **Genesis is one-shot per chain.** Binding a second genesis to a configured
  chain is refused `AlreadyBound`; binding a genesis to a different chain is a
  separate one-shot binding and does not disturb the first.

RFC-0010's namespace table allocates the chain literals — `cipherocto-mainnet`
and, since RFC-0010 v1.8, `cipherocto-testnet` — and fixes no configuration of
its own; this section is what binds each one to its own genesis and params.

**C1.4.2 — cross-chain params migration is an amendment to the destination
chain, not a protocol operation.** There is no migration payload, no migration
write path, and no source-chain authority over a destination chain. A chain's
params are its own (§C1.4.1), so moving configuration values from one chain to
another is an ordinary amendment to the **destination** chain through §C2's
write path and §C5's executor. The properties a migration needs are the
destination's existing rules, not new ones:

| Property           | Which rule fixes it                                                                                                                                                                           |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| authority          | the destination's genesis-fixed `AmendmentAuthority::authority_did` and `governance_model` (§C2.1, §C1.5); the source chain's authority is not consulted and does not qualify                 |
| provenance         | the `GovernanceProposal`'s `chain_id` names the destination and its payload is the canonical `ChainParams` body (§C2.4); a proposal naming another chain is refused `ChainMismatch` (§C2.2.1) |
| proof context      | the root-key proof is over the destination's `amendment_context(destination, proposal_id, params)` (§C2.1); a proof made over the source chain's context is refused `ProofRejected` (§C2.5)   |
| epoch boundary     | the destination's active `amendment_delay_epochs` and its `applies_at_epoch` (§C3.1); a boundary earlier than `proposed_at_epoch + delay` is refused `DelayNotElapsed`                        |
| conflict           | the destination's pending list: at most two entries and one per `applies_at_epoch`, a second refused `AmendmentConflict` (§C3.2)                                                              |
| absent destination | a destination with no genesis record refuses `UnconfiguredChain` (§C11.1), even when the source chain is configured                                                                           |
| isolation          | the write reads and mutates only the destination's `ChainId`-keyed state (§C1.4.1); the source chain and every third chain are unchanged                                                      |

RFC-0985 defines no `PayloadKind` for migration and no call that writes to two
chains. An implementation MUST NOT add a cross-chain write path or let a source
chain's proposal, authority or proof satisfy the destination's write; the only
path is §C2 `amend_params` — or the §C5 executor calling it — on the
destination `ChainId`.

**C1.5 — one governance model approves amendments, and it is not amendable.**
An earlier revision left `ChainParams::governance_model` and
`AmendmentAuthority::governance_model` as two fields naming the approving model
with no rule relating them, so a reader could not tell which one the executor
consults and an amendment could change the model that approves amendments.

| Field                                  | Role                                                                                                               |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `AmendmentAuthority::governance_model` | **authoritative.** The executor requires an `Approved` proposal under this model (§C2.2.1, §C5). Fixed at genesis. |
| `ChainParams::governance_model`        | a **restatement** of the same value, so a reader holding only the params can see it. MUST equal the authority's.   |

`ChainParams::validate` refuses a mismatch with `AuthorityModelMismatch`, and
the check runs against `ctx.authority` — the authority being bound at genesis,
or the stored authority on an amendment — so an amendment cannot set them
apart.

**C1.5.1 — why the authority's model is not amendable.** If it were, a proposal
approved under model A could amend the chain so that model B approves every
future amendment. A one-time majority under a permissive model would then
permanently replace the model that constrains it, which is a bootstrapping
escape rather than a configuration change. Making the field genesis-fixed means
an amendment can change **what the chain does** and never **who may change it**.
An implementation MUST NOT allow `amend_params` to write
`AmendmentAuthority::governance_model`, and MUST refuse rather than ignore an
attempt.

**C1.6 — `blocks_per_epoch` produces the epoch index; `epoch_length_ms` does
not.** An earlier revision carried only `epoch_length_ms` and described it as
"the epoch length this chain reads". That is not the parameter that produces the
index. `octo-time`'s `ChainEpochSource` (`crates/octo-time/src/epoch.rs:307`)
derives an epoch by dividing the **finalized block height** by
**`blocks_per_epoch`**, and its own constructor documents the millisecond
argument as a check-only value: _"`block_time_ms` is the chain's **declared**
block time. It is used only to check the schedule against the caller's minimum;
the source never reads a clock and never uses it to derive an epoch."_

| Field              | Role                                                                                                         |
| ------------------ | ------------------------------------------------------------------------------------------------------------ |
| `blocks_per_epoch` | **authoritative.** The divisor the epoch index is computed from. At least 1; `ZeroBlocksPerEpoch` otherwise. |
| `epoch_length_ms`  | a **declared rendering hint** for a human reading a duration. Non-zero, and otherwise unchecked.             |

An implementation MUST NOT derive an epoch index from `epoch_length_ms`, MUST
NOT use it to decide a boundary, and MUST NOT refuse a write because it
disagrees with the observed epoch rate. **No consistency check between the two
is specified, because none is computable**: `ChainParams` does not carry a block
time, so `blocks_per_epoch × block_time` cannot be compared to
`epoch_length_ms` here. An implementation that added such a check would be
inventing a block time this RFC does not specify.

**The index this produces is agreed, but it is not monotone.** `ChainEpochSource`
declares `monotonic: false` — _"A reorg can lower the finalized height, so the
epoch can go backwards. The registry's fence is what refuses that."_
(`crates/octo-time/src/epoch.rs:392-394`) — and the constructor's
`max_reorg_depth` parameter bounds how deep a reorg may roll back before it is
refused outright (`:288-301`). §C3.1.1 states the boundary rule that follows,
and §C8.3's validity comparison reads the same index and inherits the same
fence. An earlier revision of this section quoted the constructor's doc comment
at length and omitted this caveat.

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
    /// The `ctx.genesis_epoch` is the reserved zero.
    ReservedEpoch,
    /// An epoch length of zero has no boundary to apply at. `epoch_length_ms` is
    /// a rendering hint and not the epoch's divisor — see §C1.6.
    ZeroEpochLength,
    /// A zero divisor would make the epoch index undefined. The authoritative
    /// epoch parameter is `blocks_per_epoch`, not `epoch_length_ms` (§C1.6).
    ZeroBlocksPerEpoch,
    /// The params' restated model differs from the authority's (§C1.5).
    AuthorityModelMismatch,
    /// A zero delay would apply an amendment in the epoch it was accepted.
    ZeroAmendmentDelay,
    /// A canonical id outside its allocated band.
    UnallocatedId,
    /// The mission floor is weaker than the chain's own policy.
    MissionBoundBelowFloor,
    /// The permitted governance models omit the chain's own, or are empty.
    GovernanceModelNotPermitted,
    /// A scope key in the scope-to-policy map is not an `IDENTITY` scope.
    UnallocatedScopeKind,
    /// The chain's own `retention_policy` is not a canonical id, so the
    /// chain's floor has no comparable strength (§C1.2, §C9.1).
    ChainPolicyNotCanonical,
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
    /// No proposal in `Approved` state carries this payload.
    NoApprovedProposal,
    /// The proposal names a different chain than the one being amended.
    ChainMismatch,
    /// A `PayloadKind::CHAIN_PARAMS` proposal body is not the canonical
    /// `ChainParams` DCS encoding of §C4.1.3.2 (§C2.4).
    InvalidPayloadBody { kind: PayloadKind },
    /// A pending amendment already exists for `epoch`, or the pending list
    /// already holds its two-entry bound. One variant, two causes, both refusals
    /// about the same resource (§C3.2).
    AmendmentConflict { epoch: u64 },
    /// The requested epoch is not at least `proposed_at_epoch + delay`.
    DelayNotElapsed { earliest: u64, requested: u64 },
    /// The payload names a kind with no registered applier (§C5.1).
    UnknownPayloadKind { kind: PayloadKind },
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

**C2.2 — the context binds the chain, the proposal and the replacement value.**
An earlier revision bound the context to `dcs(ChainParams)` alone. That is
insufficient in three ways the round-1 review found: `ChainParams` carries no
`chain_id`, so a proof replayed against any chain whose `AmendmentAuthority` is
the same DID; nothing bound the proof to a proposal, so the authority's root key
alone could amend params with no governance approval; and nothing bound it to an
epoch, so an old proof could resurrect a superseded value. The context is
therefore:

```text
amendment_context(chain, proposal_id, params) =
    request_context(CHAIN_PARAMS_AMENDMENT_DOMAIN,
                    dcs(struct { chain_id, proposal_id, params }))
```

**The context struct has its own field ids, pinned here.** An earlier revision
borrowed "the same pinned field ids as §C4.1.3", which has no id for
`proposal_id` or `params` — so the borrowed table could not encode this struct.
The context struct's ids and encodings are:

| Field         | Field id | DCS encoding                                                      |
| ------------- | -------- | ----------------------------------------------------------------- |
| `chain_id`    | `1`      | STRING — the `ChainId`'s inner literal, UTF-8, `u32_be` length    |
| `proposal_id` | `2`      | BYTES — the 32-byte derived identity, `u32_be` length prefix      |
| `params`      | `3`      | the `ChainParams` struct of §C1, encoded per §C4.1.3.2's id table |

A proof is now valid for one chain, one proposal and one replacement value.

**C2.2.1 — the write requires an approved proposal.** `amend_params` MUST refuse
with `NoApprovedProposal` unless a proposal in `ProposalState::Approved` carries
this exact payload under the derived identity of §C4.1. The Roles table's
"Cannot apply without the executor" was previously unenforced, because §C2
required only a root-key proof and nothing else — governance was advisory and
the authority's key alone was sufficient. The executor is now the only caller
that can satisfy this precondition, which is what §C5.3 means by the executor
introducing no authority of its own. §C5.4 fixes the order that makes it
reachable: `execute` calls `amend_params` before transitioning the proposal to
`Executed`.

**C2.2.2 — the epoch is not in the context, and must not be.** Binding the
current epoch into the proof would let an approval lapse, which would make a
decision's validity depend on when its executor ran. The replay protection is
the proposal's own **terminal `ProposalState::Executed`** — `Executed` is a
terminal state (`crates/octo-governance-core/src/proposal.rs:58`, and
`is_terminal` at `:95-97`), so a proposal that has executed can never return to
`Approved` and its payload can never be applied a second time.

An earlier revision named "the pending entry it produces" as the replay
protection. **That is withdrawn.** A passed `applies_at_epoch` is exactly when
§C3.2.4 prunes the entry and frees the slot, so the pending entry stops
existing at the moment the protection would be needed. The pending entry is the
proposal's _record_; the terminal state is its _protection_.

**C2.3 — the write does not apply.** `amend_params` returns a
`PendingAmendment` and stores it. The active params do not change until the epoch
boundary in §C3. A write path that applied immediately would make configuration
non-constant across an interval.

**C2.4 — the `PayloadKind::CHAIN_PARAMS` body is the canonical `ChainParams`
DCS encoding.** The body MUST be exactly the `ChainParams` struct encoded per
§C4.1.3.2 — the same byte string the amendment context hashes — with no prefix,
suffix, wrapper or alternative encoding. A body that does not decode canonically
(a bad field id, short input, a trailing byte, an invalid enum tag, or a
non-canonical ordering such as duplicate or out-of-order scope entries) MUST be
refused with `ChainConfigError::InvalidPayloadBody { kind: PayloadKind::CHAIN_PARAMS }`.
It is not `PayloadNotCovered`, which names a proposal identity that disagrees
with a proposal's stored fields, and not `Invalid(ParamsViolation)`, which is
about a decoded value failing validation. An earlier revision left this body
unallocated, so an implementation chose its own encoding and mapped decode
failure to `PayloadNotCovered`; this section withdraws that gap.

**C2.5 — a proof context bound to another chain is `ProofRejected`.** An
earlier revision allocated `ChainConfigError::ProofChainMismatch`, but the
`IdentityProof` carrier carries only an algorithm and a signature and no context
digest, so a verifier cannot separate "another chain" from any other failed
verification and an implementation never fabricated the variant. **The variant
is withdrawn from §C2.** A proof made for a different chain's amendment context
MUST be refused with `ChainConfigError::ProofRejected`; reaching the
distinction needs a proof carrier that carries the context, which is a separate
amendment.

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

**C3.1.1 — the epoch index is monotone only up to a declared reorg depth, and a
regression is refused rather than absorbed.** `ChainEpochSource` declares
`monotonic: false` (`crates/octo-time/src/epoch.rs:392-394`: _"A reorg can lower
the finalized height, so the epoch can go backwards. The registry's fence is
what refuses that."_), and the constructor's `max_reorg_depth` bounds how deep a
reorg may be before it is refused outright (`:288-301`). The epoch is therefore
**agreed, and monotone only up to the chain's declared reorg depth** — not
monotone.

The rule this RFC adds at the boundary:

| Situation                                                                          | What an implementation MUST do                                                                      |
| ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| the observed epoch is below the highest epoch already read                         | refuse the read; the epoch registry's fence is the enforcement point, not this RFC's boundary       |
| the observed epoch is below an entry's `applies_at_epoch` after that entry applied | refuse; an applied entry is never un-applied, and §C3.2.4's prune is not reversed                   |
| the observed epoch regresses but stays at or above the high-water mark's fence     | nothing — the fence has already refused the regression, so the boundary sees a non-decreasing epoch |

An implementation MUST NOT re-apply an entry whose boundary has already passed
because the epoch went backwards. `active` is a function of the **highest**
epoch at which the configuration was resolved, and a reader that resolves a
lower epoch MUST refuse rather than rewind. §C8.3's validity comparison reads the
same epoch index and inherits the same fence.

**C3.1.2 — with no `EpochSource` injected, the boundary resolves at the chain's
genesis epoch.** A retention boundary that must read the current epoch and has
no injected `EpochSource` uses the bound `ChainGenesis::genesis_epoch` — the
chain's declared first epoch — and an unconfigured chain refuses with
`ChainConfigError::UnconfiguredChain`. It MUST NOT read a wall clock and MUST NOT
default to `0` or to a regime. An injected `EpochSource` is read directly at the
identity's `ScopeKind::IDENTITY` scope; the fallback is only for absence of a
source, and it changes neither the regime the active params names nor the
no-clock rule of §C3.3.

**C3.2 — at most one pending entry per `applies_at_epoch`, and at most two
entries overall.** An earlier revision said two amendments accepted in the same
epoch "fold into one entry, in acceptance order, and the later replacement
wins", and described `AmendmentConflict` in three different places as three
different things — a pending entry already scheduled for that epoch, a third
pending entry, and a third pending amendment. **The fold is withdrawn.** Three
rules replace it, and each has one meaning:

| Rule   | Statement                                                                                                                                                                                                                    |
| ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C3.2.1 | A pending entry is **keyed by `applies_at_epoch`**, and at most one entry may exist for a given epoch. A second amendment targeting an epoch that already has a pending entry is refused with `AmendmentConflict { epoch }`. |
| C3.2.2 | `pending` is ordered ascending by `applies_at_epoch`. Because at most one entry exists per epoch, the order is **total and tie-free**, so no secondary key is needed and no reader can sort it two ways.                     |
| C3.2.3 | The list holds **at most two** entries. A third is refused with `AmendmentConflict { epoch }` naming the epoch it asked for.                                                                                                 |

**Why the fold was withdrawn rather than specified.** A fold needs a rule for
which of two entries wins, and "acceptance order" and "the later replacement
wins" are different orderings — the first is by arrival, the second by content
position, and nothing in the struct recorded arrival. `PendingAmendment` carries
`proposal_id`, but a derived identity is a **content** identity: two proposals
with the same payload derive the same id, so it cannot order them either. The
rule that removes the ambiguity is to refuse the second rather than merge it, and
the cost is that two amendments cannot share a boundary — which governance can
avoid by scheduling the second a later epoch, and which is a smaller cost than a
boundary whose outcome depends on an order no field records.

**C3.2.4 — the prune rule.** An entry is removed at the boundary where it
applies, and its `params` become `active`. An implementation MUST NOT retain an
entry past its `applies_at_epoch`, and MUST NOT apply an entry before it. Because
C3.1 makes `applies_at_epoch >= proposed_at_epoch + amendment_delay_epochs` with
a delay of at least 1, an entry is always strictly in the future when it is
written, so the prune rule never has to decide what to do with an entry that is
already due.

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
`EpochRetentionPolicyId`: canonical `0x0001..=0x0004` allocated by RFC, reserved
`0x0005..=0x00FF`, extension `0x0100..=0xFFFF` a third party's.

**C4.1 — the proposal identity covers every input that determines the outcome.**

```rust
/// Every field the identity covers, and every field a stored proposal MUST
/// therefore carry. The two lists are the same list: an input that is hashed
/// but not stored cannot be re-derived, and an input that is stored but not
/// hashed can be changed without changing the identity.
pub struct ProposalIdentityInput<'a> {
    /// The chain whose params this proposal would amend.
    pub chain_id: &'a ChainId,
    /// The node that proposed it.
    pub issuer: &'a str,
    /// What kind of decision this is.
    pub decision: DecisionType,
    /// What it decides.
    pub payload: &'a ProposalPayload,
    /// The governance model that will judge it.
    pub governance_model: GovernanceModelId,
    /// The quorum in force, in basis points.
    pub quorum_bps: u32,
    /// The approval threshold in force, in basis points.
    pub approval_bps: u32,
    /// The voting window.
    pub voting_opens_at_millis: u64,
    /// The voting window.
    pub voting_closes_at_millis: u64,
    /// The emergency authority in force. Hashed because it can authorize an
    /// outcome — see §C4.1.2.
    pub emergency_authority: EmergencyAuthority,
}

pub fn proposal_id(input: &ProposalIdentityInput<'_>) -> [u8; 32] {
    // BLAKE3-256( PROPOSAL_ID_DOMAIN ‖ dcs(struct of the ten fields) )
}
```

`PROPOSAL_ID_DOMAIN` is `cipherocto/governance-proposal-id/v1` — **36 bytes**,
not 35 as an earlier revision of this section stated. The ten fields are
serialized as one DCS struct in declaration order, so field boundaries are
encoded and no two distinct field tuples share a preimage.

**C4.1.1 — the thresholds are stored on the proposal, not only hashed.** An
earlier revision hashed `quorum_bps` and `approval_bps` while they live in
`GovernancePolicy` and not on `GovernanceProposal`. That made §C4.3's
storage-against-derivation test and §C5.1's re-derivation **unsatisfiable**: the
executor cannot recompute an identity from fields the proposal does not carry.
`GovernanceProposal` therefore gains `chain_id`, `payload`, `governance_model`,
`quorum_bps`, `approval_bps` and `emergency_authority`, snapshotted at proposal
time. The proposal becomes self-contained, which is what a re-derivation check
needs.

**The snapshot is the source §C5.2 consults.** `quorum_bps`, `approval_bps` and
`emergency_authority` are snapshotted onto the proposal at proposal time and
never re-read from the policy in force at execution time. §C5.2 therefore
evaluates the thresholds against **the proposal's own snapshot**, not against
`GovernancePolicy` as it stands when `execute` runs. An earlier revision left two
sources — §C4.1.1's snapshot and §C5.2's "the policy in force" — with no
precedence; the snapshot wins, because a threshold that changed between proposal
and execution would make an approved proposal fail its own precondition.

**C4.1.2 — the model and the emergency authority are in the identity because they
can change the outcome.** An earlier revision said "`is_quorum_met` and
`is_approval_met` consume the model, the thresholds and the emergency authority".
**That is false of the tree today.** Each reads exactly one field —
`is_quorum_met` reads `policy.quorum_bps` and `is_approval_met` reads
`policy.approval_bps` (`crates/octo-network/src/mon/governance.rs:249-257`) —
and neither reads `policy.model` nor `policy.emergency_authority`.

This RFC specifies the intended state: both functions **will** consume the model
and the emergency authority, and the preimage covers both so that the identity
stays outcome-complete when they do. The model and the authority are in the
preimage now, while only the two basis-point fields decide, because a field that
sits in `GovernancePolicy` (`crates/octo-governance-core/src/policy.rs:11-23`)
but is absent from the preimage is a latent replay vector: the moment any
implementation reads it, one `proposal_id` covers two different outcomes. A
preimage that omitted the model would let the same payload be re-proposed under
a different model and receive the same id — §C4.2's guarantee, defeated.

**C4.1.3 — the DCS field ids and the value encodings are pinned.** RFC-0126
§Part 3: Deterministic Canonical Serialization (DCS) encodes a struct as
`u32_be(field_id) ‖ value` per field, so the **field ids are part of the
preimage**. They are therefore fixed here and MUST NOT be chosen by the
implementation. RFC-0126's §Fixed-Width Unsigned Integers (u16, u32, u64) supplies
the integer primitives; every field's encoding below names one of them or one of
the existing composite rules:

| Field                     | Field id | DCS encoding                                                                     |
| ------------------------- | -------- | -------------------------------------------------------------------------------- |
| `chain_id`                | `1`      | STRING — `ChainId`'s inner literal, UTF-8, `u32_be` byte-length prefix           |
| `issuer`                  | `2`      | STRING — UTF-8, `u32_be` byte-length prefix                                      |
| `decision`                | `3`      | enum — 1-byte tag, empty payload, per the `DecisionType` mapping below           |
| `payload`                 | `4`      | the `ProposalPayload` struct, encoded per §C4.1.3.1                              |
| `governance_model`        | `5`      | `u16` — `GovernanceModelId`'s inner value, big-endian, 2 bytes, no length prefix |
| `quorum_bps`              | `6`      | `u32` — big-endian, 4 bytes, no length prefix                                    |
| `approval_bps`            | `7`      | `u32` — big-endian, 4 bytes, no length prefix                                    |
| `voting_opens_at_millis`  | `8`      | `u64` — big-endian, 8 bytes, no length prefix                                    |
| `voting_closes_at_millis` | `9`      | `u64` — big-endian, 8 bytes, no length prefix                                    |
| `emergency_authority`     | `10`     | enum — 1-byte tag, empty payload, per the `EmergencyAuthority` mapping below     |

**C4.1.3.1 — `ProposalPayload`'s own field ids.** `payload` is a nested struct,
so its ids are part of the preimage too and are pinned separately:

| Field  | Field id | DCS encoding                                             |
| ------ | -------- | -------------------------------------------------------- |
| `kind` | `1`      | `u16` — `PayloadKind`'s inner value, big-endian, 2 bytes |
| `body` | `2`      | BYTES — `u32_be` length prefix, then the raw body        |

**C4.1.3.2 — `ChainParams`' own field ids.** `ChainParams` is hashed into the
§C2.2 amendment context, so its ids are pinned too. `MissionBounds` is nested
inside it and has its own table.

| Field                    | Field id | DCS encoding                                                                            |
| ------------------------ | -------- | --------------------------------------------------------------------------------------- |
| `retention_regime`       | `1`      | enum — 1-byte tag, empty payload, per the `BindingRegime` mapping                       |
| `retention_policy`       | `2`      | `u16` — `EpochRetentionPolicyId`'s inner value, big-endian                              |
| `retention_scope_policy` | `3`      | DVEC of `ScopePolicyEntry` structs, ascending by encoded `ScopeId` key, per §C4.1.3.2.1 |
| `governance_model`       | `4`      | `u16` — `GovernanceModelId`'s inner value, big-endian                                   |
| `blocks_per_epoch`       | `5`      | `u64` — big-endian, 8 bytes                                                             |
| `epoch_length_ms`        | `6`      | `u64` — big-endian, 8 bytes                                                             |
| `amendment_delay_epochs` | `7`      | `u64` — big-endian, 8 bytes                                                             |
| `mission_bounds`         | `8`      | the `MissionBounds` struct, encoded per §C4.1.3.3                                       |

**C4.1.3.2.1 — `retention_scope_policy` has no DCS map type, so its encoding is
pinned here.** `ChainParams.retention_scope_policy` is a
`BTreeMap<ScopeId, EpochRetentionPolicyId>`; RFC-0126 DCS defines DVEC and no map
encoding. Field `3` is therefore encoded as a DVEC — `u32_be(count)` followed by
one `ScopePolicyEntry` per entry — with entries in **ascending lexicographic
order of their encoded `ScopeId` key** so the byte string is canonical. The
entry and key tables are:

| Type               | Field     | Field id | DCS encoding                                               |
| ------------------ | --------- | -------- | ---------------------------------------------------------- |
| `ScopePolicyEntry` | `scope`   | `1`      | the `ScopeId` struct of the next two rows                  |
| `ScopePolicyEntry` | `policy`  | `2`      | `u16` — `EpochRetentionPolicyId`'s inner value, big-endian |
| `ScopeId`          | `kind`    | `1`      | `u16` — `ScopeKind`'s inner value, big-endian              |
| `ScopeId`          | `subject` | `2`      | BYTES — `u32_be(32)` then the 32 bytes                     |

Duplicate keys are unrepresentable in a `BTreeMap`, and §C1.2 refuses a scope
key that is not an `IDENTITY` scope and a mapped policy id outside its
allocated band. The amendment context of §C2.2 hashes `dcs(ChainParams)` through
this table, so two different mappings cannot share a preimage.

**C4.1.3.3 — `MissionBounds`' own field ids.**

| Field                         | Field id | DCS encoding                                               |
| ----------------------------- | -------- | ---------------------------------------------------------- |
| `min_retention_policy`        | `1`      | `u16` — `EpochRetentionPolicyId`'s inner value, big-endian |
| `max_participants`            | `2`      | `u32` — big-endian, 4 bytes                                |
| `max_ttl_epochs`              | `3`      | `u64` — big-endian, 8 bytes                                |
| `permitted_governance_models` | `4`      | DVEC — `u32_be` element count, then one `u16` per element  |

**The enum tag mappings.** DCS encodes a fieldless enum as a **1-byte tag with an
empty payload** (`RFC-0126` §Enum), so a tag mapping is part of the preimage and
is pinned here. An earlier revision pinned `DecisionType` 0-based
(`Admission=0 … ParticipantExpulsion=6`), transcribed from the source's own doc
comment — **which is wrong**. The landed discriminants at
`crates/octo-governance-core/src/proposal.rs:77-89` are **1-based**:

| `DecisionType`         | Tag | Landed discriminant |
| ---------------------- | --- | ------------------- |
| `Admission`            | `1` | `0x0001`            |
| `RoleAssignment`       | `2` | `0x0002`            |
| `TopologyChange`       | `3` | `0x0003`            |
| `MissionTermination`   | `4` | `0x0004`            |
| `PolicyModification`   | `5` | `0x0005`            |
| `EmergencyRekey`       | `6` | `0x0006`            |
| `ParticipantExpulsion` | `7` | `0x0007`            |

`EmergencyAuthority` is `#[repr(u16)]` and 1-based as well
(`crates/octo-governance-core/src/policy.rs:82-89`): `Coordinator=1`, `Quorum=2`,
`None=3`.

`BindingRegime` has no landed declaration in `crates/` today, but RFC-0984
§Selection allocates the closed set with `#[repr(u8)]` and explicit
discriminants `ChainFixed = 1`, `DocumentNamed = 2`, `ScopeMapped = 3`, and
states that its declaration is normative for both documents. §C1 restates that
declaration identically. The tags are therefore **RFC-0984's allocation**, not a
second allocation in this RFC.

Two implementations that chose field ids, value encodings or enum tags
independently would derive different ids for identical proposals and pass §C4.3
locally while failing against each other.

**C4.2 — `proposal_id` stops being a counter.** It is derived, not assigned. Two
proposals with identical content are the same proposal; the same content cannot
be re-proposed under a fresh id to reset a tally.

**C4.3 — the storage is checked against the derivation.** A conformance test
MUST construct proposals, store them, and assert that every stored id equals
`proposal_id` over its stored fields. Storage that is trusted rather than checked
is how a derivation and its records drift apart.

**C4.4 — the superseded derivation is deleted in the same change.**
`governance_proposal_canonical_bytes` (domain
`cipherocto/governance/proposal/v1`, a serde-JSON preimage) has a non-test caller
and would otherwise be a second identity for one proposal. Design Goal 4 forbids
parallel abstractions, and this RFC's identity is the one that carries the
payload. The JSON helper is deleted with its callers migrated in the same change,
which the tree permits because nothing is deployed.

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
    /// Under `ChainFixed`, the mission's `retention_policy` is not the chain's
    /// own. A mismatch, not a widening: there is no choice to make (§C6.4).
    ChainFixedPolicyMismatch { chain: ChainId, mission: MissionId },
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
Dispatch is by `payload.kind` through the applier registry; a payload whose
kind has no registered applier MUST be refused with
`ChainConfigError::UnknownPayloadKind { kind }` rather than ignored.

**C5.2 — the preconditions are the ones the tree already has.** `execute` MUST
require `ProposalState::Approved`, and `is_quorum_met` and `is_approval_met` over the
tallies. It adds no new condition and no new tally. **An earlier revision also
required "a closed voting window".** That precondition is withdrawn, and the
withdrawal rests on one argument: a separate window check invites an executor to
compare `voting_closes_at_millis` against its own wall clock, which would let two
executors holding identical state at the same epoch reach different outcomes —
the divergence Design Goal 1 exists to prevent.

An earlier revision of this paragraph also claimed the window "has closed by
construction" because a proposal reaches `Approved` only by leaving `Voting`.
**This RFC does not rest the withdrawal on that claim.**
`crates/octo-governance-core/src/proposal.rs:34` documents the transition as
"quorum reached + approval threshold met" with no window condition, while the
variant doc at `:53` says "Voting closed, approval threshold met". The source
disagrees with itself, so the wall-clock argument stands alone.

**Which policy the two checks read.** They read **the proposal's own snapshot**
(§C4.1.1) — `quorum_bps`, `approval_bps` and `emergency_authority` as they
stood at proposal time — and MUST NOT read `GovernancePolicy` as it stands when
`execute` runs. An earlier revision said "the policy in force", which named a
second source for the same two fields with no precedence rule; a threshold that
changed between proposal and execution would make an approved proposal fail its
own precondition, and the proposal would carry an identity covering thresholds
it was not judged against.

`is_quorum_met` and `is_approval_met` read one field each today
(`crates/octo-network/src/mon/governance.rs:249-257`); §C4.1.2 states the
intended state in which they also read the model and the emergency authority.
Until they do, `execute` still consults the snapshot, so the identity and the
precondition agree on one set of values.

**C5.3 — the executor introduces no authority.** It calls the applier, and the
applier for `PayloadKind::CHAIN_PARAMS` calls `amend_params` — which performs
its own authority check (§C2.1). A payload that reaches the params store without
a valid authority proof is refused there, not here.

**C5.4 — execution queues, it does not activate, and it transitions second.**
`execute` calls the payload's applier — which reaches `amend_params`, whose
precondition is `ProposalState::Approved` (§C2.2.1) — **while the proposal is
still `Approved`**, and transitions the proposal to `Executed` only after the
applier returns `Ok`. A failed applier leaves the proposal `Approved`; the call
and the transition happen in one serialized operation so no second executor can
observe `Approved` between them. An earlier revision stated both effects without
an order, which made the `NoApprovedProposal` precondition unsatisfiable if the
transition ran first and left an `Approved` proposal re-executable if it ran
later. The params change at the epoch boundary (§C3). A proposal that has
executed is fully accounted for: the pending entry is its record.

**C5.5 — authority and the retention snapshot are request-scoped inputs of the
applier, and the executor holds none of its own.** The §C5 trait signatures
carry neither a proof nor a retention snapshot, and this is the specified shape
rather than an omission: a caller constructs the `PayloadApplier` for one
request with the caller's `AmendmentAuthorization` and a frozen
`EpochRetentionPolicySnapshot`, then hands it to the executor. The
authorization is verified by `amend_params` itself (§C2.1, §C5.3); the executor
reads no authority and performs no privileged effect, so it cannot widen the
caller's authority by construction. A future trait signature that carried the
proof and snapshot would be a separate amendment.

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
    ///
    /// The chain's regime and the chain's own `retention_policy` are **explicit
    /// parameters**, not ambient registry state. §C6.4's `ChainFixed` rule
    /// cannot be expressed from `MissionParams` and `MissionBounds` alone —
    /// `MissionBounds` carries the floor and neither the regime nor the chain's
    /// policy — so an earlier revision's two-parameter signature left the rule
    /// with no input to read. A caller that cannot supply the regime cannot call
    /// this function, which is the property §C6.4 needs.
    pub fn validate_against(
        &self,
        bounds: &MissionBounds,
        regime: BindingRegime,
        chain_retention_policy: EpochRetentionPolicyId,
        chain: ChainId,
        mission: MissionId,
    ) -> Result<(), MissionConfigError>;
}
```

**C6.1 — the rule.** A mission-scoped setting MAY narrow a chain-level bound and
MUST NOT widen one.

**The comparator is `RetentionStrength`, and only `RetentionStrength`.**
RFC-0984 §R2 declares it and requires every policy to return it from
`strength()`. An implementation MUST NOT compare `EpochRetentionPolicyId`
values: the ids are allocated in design order, which is not strength order, and
`MARK_AND_REPORT` (`0x0004`) carries a higher id than `APPEND_ONLY_LEDGER`
(`0x0003`) while never refusing an evaluated write. A floor built on the id order runs backwards.

`validate_against` refuses:

| Condition                                                                                                         | Refusal                       |
| ----------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `strength(retention_policy)` below `strength(min_retention_policy)`                                               | `WidensRetentionFloor`        |
| under `DocumentNamed` or `ScopeMapped`, `strength(retention_policy)` unknown — an extension id, per §C9           | `WidensRetentionFloor`        |
| the chain bounds participants (non-zero) and the mission asks for `0`, which RFC-0855 §2.2 reads as **unlimited** | `WidensParticipantBound`      |
| the chain bounds lifetime (non-zero) and the mission asks for `0`, which RFC-0855 §2.2 reads as **permanent**     | `WidensLifetime`              |
| `max_participants` above the chain's, when the chain's is non-zero                                                | `WidensParticipantBound`      |
| `ttl_epochs` above the chain's, when the chain's is non-zero                                                      | `WidensLifetime`              |
| `governance_model` not in `permitted_governance_models`                                                           | `GovernanceModelNotPermitted` |
| under `ChainFixed`, `retention_policy` is not the chain's own (§C6.4)                                             | `ChainFixedPolicyMismatch`    |

**The unknown-strength row is scoped to the regimes in which a mission
chooses.** Under `ChainFixed` a mission restates the chain's policy rather than
choosing one (§C6.4), and §C1.2 requires that policy to be a canonical id, so
the mission's restatement is canonical and this row does not fire there. A
`ChainFixed` mission that names an extension id is a **mismatch**, and
§C6.4's `ChainFixedPolicyMismatch` refuses it. Two rows of this table state
one mechanism, and they must not answer for different regimes.

**Zero is the widening, and the earlier table tested the wrong side.** An earlier
revision of this table refused only a mission value _above_ the chain's bound.
RFC-0855 §2.2 defines `0` as unlimited participants and permanent lifetime, so
on a chain bounded to `{max_participants: 10, max_ttl_epochs: 100}` a mission of
`{0, 0}` passed both checks and produced an unlimited, permanent mission — the
widening §C6.2 says the narrowing rule cannot express. The guard is now on the
chain's side being bounded, and `0` from a mission on a bounded chain is a
widening whatever its numeric relationship to the bound.

A chain whose own bound is `0` has no bound to widen, so a mission of `0` is
permitted there — the two zeros agree.

**C6.2 — why the exception exists.** Some missions are short-lived, and
requiring a governance amendment per mission would make a mission whose lifetime
is shorter than an amendment delay unimplementable. The exception is a
**narrowing**, so it cannot be used to escape a governance decision: a mission
can be stricter than the chain, never more permissive.

**C6.3 — the carrier already exists, and the one field it lacks has a named
amendment.** RFC-0855 §2.2's `MissionDescriptor` carries `governance_model`,
`cryptographic_suite`, `max_participants`, `min_participants`, `ttl_epochs` and
`flags`, with a fixed canonical serialization order:
`mission_id, descriptor_version, mission_type, creation_epoch, governance_model,
cryptographic_suite, mission_root, max_participants, min_participants, ttl_epochs,
flags`. `MissionParams` names the subset this RFC bounds and MUST NOT introduce a
parallel descriptor. A mission's settings live in the descriptor RFC-0855
already specifies.

**Three of `MissionParams`' four fields were descriptor fields; `retention_policy`
was not.** An earlier revision noted that RFC-0855 §2.2's canonical serialization
order had no retention field, so the mandatory `retention_policy` of §C6.4 had no
specified carrier and `MissionParams` would have been a parallel carrier for
exactly the field §C6.4 makes mandatory. The RFC-0855 v1.3.0 amendment closes
that.

**The specified solution, named and landed.** RFC-0855 v1.3.0 amends §2.2 to add
a `retention_policy: u16` field to `MissionDescriptor`, appended after `flags` in
the canonical serialization order, and widens RFC-0855 §2.1's `mission_hash`
derivation to cover it and the other descriptor settings. The mission that landed
it is `missions/archived/completed/0855-mission-descriptor-carries-a-retention-policy.md` —
claimed 2026-12-17.

**Why the amendment landed in RFC-0855 and not here.** Widening `mission_hash`
changes a hash that every mission-holding component computes. That is a
wire-shape change to an Accepted RFC and belongs in its own change with its own
review, not inside this Draft's fix pass. §Future Work had already recorded the
need to widen `mission_hash` for the other descriptor fields, so the amendment
RFC-0855 v1.3.0 landed is the same change with one more field.

**`MissionParams` is not a second carrier.** It is a transient validation view
over the descriptor: `retention_policy` is read from the amended descriptor
field (`MissionParams::from_descriptor`), and an implementation that cannot
produce that field refuses mission creation rather than accept a `MissionParams`
whose `retention_policy` has no serialized home.

**C6.4 — under `ChainFixed` a mission restates the chain's policy, and does not
choose one.** An earlier revision said "a mission does not select a retention
policy at all", which contradicts the type: `MissionParams.retention_policy` is a
mandatory, non-optional field, so every mission names a policy whether or not it
has a choice. The reconciliation rule is:

| Regime                         | What `MissionParams.retention_policy` means                                                   | Refusal if it disagrees                       |
| ------------------------------ | --------------------------------------------------------------------------------------------- | --------------------------------------------- |
| `ChainFixed`                   | a **restatement** of the chain's `retention_policy`. It is not a choice and is not consulted. | `ChainFixedPolicyMismatch { chain, mission }` |
| `DocumentNamed`, `ScopeMapped` | a real choice, at or above the chain's `min_retention_policy` floor (§C6.1)                   | `WidensRetentionFloor`                        |

**A mission that restates a policy it does not choose is still required to
restate it correctly.** Without that rule a mission under `ChainFixed` could
declare a policy above the floor — passing §C6.1's strength check — while the
chain's policy is what actually runs. The mission's descriptor would then say one
thing and the enforcement another, and a reader auditing the descriptor would be
reading a value that has no effect. The refusal closes that, and it is a
**mismatch** refusal rather than a widening one: under `ChainFixed` there is no
floor to widen because there is no choice to make.

A mission that wants a different policy under `ChainFixed` is a request for a
chain amendment, and §C6.1 cannot express it.

### C7 — the retention record chains to its predecessor

```rust
/// One retained fact about one identity at one epoch.
pub struct EpochRetentionRecord {
    /// The identity the record is about, in the RFC-0010 canonical DID form.
    /// RFC-0010 §`mint` owns that string; this field carries it verbatim and
    /// applies no further normalisation.
    pub identity: String,
    /// The epoch this record covers. Never `RESERVED_EPOCH`.
    pub epoch: u64,
    /// `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(EpochRetentionRecord_{i-1}))`,
    /// or the §C7.1 genesis constant when this identity has no predecessor.
    pub previous: [u8; 32],
    /// The retained fact, DCS-encoded.
    pub body: Vec<u8>,
}

/// A record plus the root key's signature over it.
pub struct SignedEpochRecord {
    /// The record.
    pub record: EpochRetentionRecord,
    /// The root key's signature over `RETENTION_RECORD_SIGNATURE_DOMAIN ‖
    /// dcs(EpochRetentionRecord)` (§C7.4), authorized by RFC-0983's write.
    pub signature: Vec<u8>,
}

/// A Merkle **inclusion** proof: the record at `epoch` is a leaf of the tree
/// whose root is `root`.
///
/// An earlier revision's doc claimed this "proves a prefix of an identity's
/// records was not rewritten". **It does not, and this revision withdraws the
/// claim.** A prefix-consistency proof needs a second root and a tree size; the
/// fields below carry neither, and §C7.1.2 verifies single-leaf inclusion only.
/// Truncation and whole-chain rewrite remain declared gaps (§C7.1.1, §C7.5).
///
/// An earlier revision carried only the path and two epoch numbers, which no
/// verifier can check — there is nothing to recompute a root from and no way
/// to know which side each sibling sits on.
pub struct ConsistencyProof {
    /// The epoch of the record this proof includes.
    pub epoch: u64,
    /// The root the leaf is proved against. A verifier recomputes it.
    pub root: [u8; 32],
    /// The leaf at `epoch`. A verifier MUST recompute this from the record and
    /// refuse a proof whose leaf does not match the record it was handed.
    pub leaf: [u8; 32],
    /// The sibling path from `leaf` to `root`, bottom level first.
    pub path: Vec<[u8; 32]>,
    /// One bit per path step, bottom level first: `false` means the sibling is
    /// on the **right** (the running hash is the left child), `true` means the
    /// sibling is on the **left**. Its length MUST equal `path.len()`. Without
    /// it the path has two readings at every level and a verifier accepts a
    /// proof for the wrong leaf. **The leaf's index is `position_bits` read
    /// least-significant bit first**, because step 0 is the bottom level.
    pub position_bits: Vec<bool>,
    /// The node-hash domain, carried so a proof cannot be verified under a
    /// different node construction. A verifier MUST refuse any proof whose
    /// value is not byte-equal to `RETENTION_NODE_DOMAIN` (§C7.1.2) — the field
    /// exists to detect a mismatched construction, never to let a caller choose
    /// one.
    pub node_domain: Vec<u8>,
}
```

**C7.1 — the first record's predecessor is a defined constant, and it does not
detect truncation.** The genesis record's `previous` is
`BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs_string(identity))` rather than zero, so
a chain that claims to start at genesis is distinguishable from a chain whose
earliest record links to a predecessor the verifier cannot see.
`dcs_string(identity)` is the field's own RFC-0126 §String encoding —
`u32_be(utf8_bytes.len()) ‖ utf8_bytes`, the length prefix counting **bytes**,
not characters — and it is the encoding §C7.1.2's field-id table gives field id
`1`. The `identity` string itself is the RFC-0010 canonical DID form, which
RFC-0010 §Algorithms `mint` defines, carried verbatim with no further
normalisation. RFC-0137 §Amendment 1 deletes RFC-0009's DID-format bullet,
which named the raw 32 bytes, and replaces it with a citation of that same
definition, so RFC-0009 states no payload once a human promotes the amendment;
the two forms have the same shape and draw their lengths from the same range,
which RFC-0873 §The DID string forms states and this document does not restate
— a range whose low end the tree's own renderer reaches for an all-zero payload
(`crates/octo-ident/src/lib.rs`, which says so) — so a DID read from a record
cannot be told from the bytes or from the length which convention it follows,
and the field names the convention rather than the shape. An implementation
MUST NOT hash the bare UTF-8 bytes of `identity`, and MUST NOT append a
separator, a suffix or any further field: the preimage is exactly
`RETENTION_CHAIN_DOMAIN` followed by that one encoding.

**Every other record's `previous` is
`BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(EpochRetentionRecord_{i-1}))`** — the
chain domain concatenated with the predecessor's **whole DCS encoding**, which
is the encoding §C7.1.2's field-id table determines. `i-1` denotes **the
retained record with the greatest `epoch` strictly less than this record's
`epoch`** for that identity — not the record at epoch `e-1`, which need not
exist when retention is non-contiguous. The genesis constant is used only when
the identity holds no retained record with a lower epoch. It is never a hash of
that encoding, and it is never the §C7.1.2 leaf. A link is therefore
domain-separated from a Merkle leaf, so a leaf hash can never be substituted
for a link and a link can never be substituted for a leaf.
`RETENTION_CHAIN_DOMAIN` is declared in §C7.1.2's domain table; an
implementation MUST NOT compute `previous` under any other construction.

An earlier revision said this makes "a chain that starts mid-history
distinguishable from a chain whose first record was dropped". **It does not.**
The constant is a function of the identity alone — it commits to no epoch, no
record count and no head — so a writer who truncates a chain and re-signs the
new earliest record against the same constant produces a chain that verifies.
The constant distinguishes an **absent predecessor** from a **present one**; it
cannot distinguish an honest start from a truncation.

**C7.1.1 — truncation is a declared gap, and the surface that closes it is
specified.** Detecting truncation requires an anchor the ledger writer does not
control: a published head, a consensus-committed root, or a witness that signed
the prefix. This RFC specifies the anchor **surface** and names the mission that
will land it; it does not specify the anchor's storage or its publication
cadence, and an implementation MUST NOT claim that chaining detects truncation
today.

What chaining does detect is **rewrite of an earlier record** — because the later
record's `previous` then names a hash that no longer exists. It does not detect
**removal of a suffix**, which is `RetentionGap::RecordLoss` at the head and
`WholeChainRewrite` (§C7.5) at the root.

**The anchor surface this RFC specifies.**

```rust
/// A commitment to an identity's ledger head, made by a party the ledger
/// writer does not control. The value that closes §C7.1.1's truncation gap and
/// §C7.5's whole-chain-rewrite gap.
pub struct RetentionAnchor {
    /// The identity whose ledger this anchors, in the RFC-0010 canonical DID
    /// form.
    pub identity: String,
    /// The highest epoch the anchor commits to.
    pub head_epoch: u64,
    /// The §C7.1 link hash of the record at `head_epoch` — the same
    /// `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(EpochRetentionRecord))`
    /// construction a chain link uses. Because each record's `previous` names
    /// its predecessor's link hash, committing to the head record's hash
    /// commits to the whole written prefix by induction.
    pub head_record_hash: [u8; 32],
    /// The number of records the **full written prefix** holds, including
    /// records the retention policy has since pruned. Pruning removes records
    /// from the presented ledger; it never changes this count.
    pub record_count: u64,
    /// The Merkle root over the **full written prefix**, in the §C7.1.2
    /// construction, over every record ever written for this identity at its
    /// original index — not over the presented set.
    pub root: [u8; 32],
    /// The witness's signature over the five fields above, under
    /// `RETENTION_ANCHOR_DOMAIN` and the DCS struct whose field-id table is
    /// pinned in §C7.1.2. The witness is the chain's governance authority or
    /// a consensus-committed publisher — never the ledger holder, or the
    /// anchor is not an anchor.
    pub witness_signature: Vec<u8>,
}
```

**The anchor's signed message.** `witness_signature` MUST verify over
`RETENTION_ANCHOR_DOMAIN ‖ dcs(anchor_fields)`, where the domain is the table
entry in §C7.1.2 and `anchor_fields` is the DCS struct over the five fields
below. No suffix, separator or length prefix is added around the domain, and
the field order is the declaration order above.

| Field              | Field id | DCS encoding                                      |
| ------------------ | -------- | ------------------------------------------------- |
| `identity`         | `1`      | STRING — UTF-8, `u32_be` byte-length prefix       |
| `head_epoch`       | `2`      | `u64` — big-endian, 8 bytes                       |
| `head_record_hash` | `3`      | BYTES — `u32_be` length prefix, then the 32 bytes |
| `record_count`     | `4`      | `u64` — big-endian, 8 bytes                       |
| `root`             | `5`      | BYTES — `u32_be` length prefix, then the 32 bytes |

A verifier MUST refuse an anchor whose `witness_signature` does not verify over
that exact preimage, and two implementations MUST NOT choose different field ids
or encodings for the signed fields.

**The anchor commits to the full written prefix, not to the presented set.**
`record_count` and `root` are computed over every record ever written for that
identity, including records the retention policy has since pruned. Pruning
removes records from the presented ledger; it never changes the anchor.

A verifier holding an anchor and a presented ledger MUST:

- refuse unless the presented head record's §C7.1 link hash equals
  `head_record_hash` and its `epoch` equals `head_epoch`;
- refuse a presented record whose `previous` names a predecessor the presented
  ledger does not hold, **unless** that record is the earliest presented record
  and a §C7.1.2 `ConsistencyProof` shows it is included in the anchor's `root`
  at its original index;
- refuse a presented ledger holding fewer records than `record_count` when no
  such inclusion proof is supplied.

**An earlier revision required the presented ledger's recomputed root to equal
the anchor's and its `record_count` to be at least the anchor's.** That refused
every legitimately pruned ledger, because pruning changes both — while §Lifecycle
makes pruning the normal exit of the `Chained` state and §Economic Analysis says
the ledger holds one record per epoch it retains. The rule above separates the
two cases: **truncation removes records from the newest end and changes the
head, so `head_epoch` and `head_record_hash` fail; a policy prune removes from
the oldest end and leaves the head intact, so an inclusion proof against the
anchor's `root` still verifies.** `ConsistencyProof` is what makes the second
case checkable, and this is the anchor-root use it previously lacked.

**The mission that lands it**, named per Design Goal 5:
`missions/archived/completed/0985-the-retention-anchor.md` — claimed 2026-12-17. It
carried the anchor's publication cadence, its witness set and its storage
location, which this RFC deliberately does not choose, and it has landed the
witness-signed path.

**The witness set, cadence and storage the mission chose.** The witness is the
chain's governance authority fixed at genesis —
`ChainGenesis::amendment_authority.authority_did` (§C1) — whose root public key
is read from that identity's DID document in the registry; the authority MUST
NOT be the identity whose ledger is anchored, and a supplied witness whose DID
is not the authority is refused before the anchor signature is verified. An
anchor may be published at most once per identity per chain epoch and its
`head_epoch` MUST NOT exceed the current epoch; it is computed over the full
written prefix, so a policy prune never changes its five signed fields. Anchors
persist beside the ledger, keyed by the identity's canonical hash and
`published_at_epoch` (migrations `v025` and `v026`; the presented ledger and the
full written prefix stay distinct, and a policy prune marks rows pruned rather
than deleting them). The witness-signed path detects truncation and
`WholeChainRewrite` when an anchor exists and verifies; a deployment that
publishes no anchor keeps both gaps.

**C7.1.2 — `ConsistencyProof` is verifiable, or it is not a proof.** An earlier
revision added `root`, `leaf`, `path`, `position_bits` and `node_domain` while
specifying neither the leaf construction nor the node-combination rule, and
while leaving `node_domain`'s role — prefix, key or suffix — unstated. Two
implementations therefore produce two roots for the same record set. The
construction is pinned here.

**The domains.**

| Constant                            | Value                                      | Length   |
| ----------------------------------- | ------------------------------------------ | -------- |
| `RETENTION_LEAF_DOMAIN`             | `cipherocto/retention-leaf/v1`             | 28 bytes |
| `RETENTION_NODE_DOMAIN`             | `cipherocto/retention-node/v1`             | 28 bytes |
| `RETENTION_CHAIN_DOMAIN`            | `cipherocto/retention-chain/v1`            | 29 bytes |
| `RETENTION_ANCHOR_DOMAIN`           | `cipherocto/retention-anchor/v1`           | 30 bytes |
| `RETENTION_RECORD_SIGNATURE_DOMAIN` | `cipherocto/retention-record-signature/v1` | 40 bytes |

**The record's own field ids**, so `dcs(EpochRetentionRecord)` is determined:

| Field      | Field id | DCS encoding                                      |
| ---------- | -------- | ------------------------------------------------- |
| `identity` | `1`      | STRING — UTF-8, `u32_be` byte-length prefix       |
| `epoch`    | `2`      | `u64` — big-endian, 8 bytes                       |
| `previous` | `3`      | BYTES — `u32_be` length prefix, then the 32 bytes |
| `body`     | `4`      | BYTES — `u32_be` length prefix, then the raw body |

**The leaf.**

```text
leaf_i = BLAKE3-256( RETENTION_LEAF_DOMAIN ‖ dcs(EpochRetentionRecord_i) )
```

`RETENTION_LEAF_DOMAIN` is a **prefix**; `dcs(EpochRetentionRecord_i)` is the
whole record encoding, never a hash of it. A record's encoding is never empty,
so the **empty leaf** `BLAKE3-256(RETENTION_LEAF_DOMAIN)` — the domain with no
record appended — is a preimage no record can produce.

**The tree.** The identity's records are the leaves, **ascending by `epoch`**,
at indices `0..n-1`. The leaf array is padded to the next power of two with the
empty leaf above, so the tree is complete and every path has exactly
`log2(padded_count)` steps.

**The node.**

```text
node = BLAKE3-256( node_domain ‖ left ‖ right )
```

`node_domain` is a **prefix**, `left` and `right` are the two 32-byte child
hashes in **index order** — the child with the lower index is always `left` —
and there is no suffix, no length field and no separator. `node_domain` MUST be
`RETENTION_NODE_DOMAIN`; a proof carrying any other value MUST be refused.

**The fold.** Start with `h = leaf`, then for step `k` from `0` (bottom) upward:

```text
position_bits[k] == false  →  h = BLAKE3-256( node_domain ‖ h ‖ path[k] )
position_bits[k] == true   →  h = BLAKE3-256( node_domain ‖ path[k] ‖ h )
```

The result MUST equal `root`.

**The verification rules.** A verifier MUST recompute `leaf` from the record at
`epoch`, fold `path` upward using `position_bits` and `RETENTION_NODE_DOMAIN`, and
refuse unless the result equals `root`. A proof whose
`position_bits.len() != path.len()` MUST be refused rather than truncated. A
proof whose `node_domain` is not byte-equal to `RETENTION_NODE_DOMAIN` MUST be
refused. An implementation MUST NOT accept a proof it cannot recompute, and MUST
NOT treat a `ConsistencyProof` that omits any of the six fields above as a
proof.

**C7.2 — verification order is fixed.** A verifier MUST check the signature
first and the linkage second. A record whose linkage is valid and whose signature
is not is a record anyone could have written.

**C7.3 — the trivial case is an empty path, not an error.** When the tree holds
exactly one record, `path` and `position_bits` are empty, `leaf` is that
record's own hash and `root` equals it. An empty path is what a correct proof
looks like for a one-leaf tree. An implementation MUST NOT treat the empty path
as a missing proof.

**C7.4 — the ledger's writer is not a second authority, and the record's
signature preimage is allocated.** `APPEND_ONLY_LEDGER`'s records are written
through RFC-0983's authorized write, authorized by the identity's **root** key.
This answers RFC-0984's Q4: whoever holds the ledger does not decide what it
contains, because a record that does not verify against the root key is refused
at the storage boundary.

`SignedEpochRecord::signature` is the root key's signature over the raw
preimage

```text
RETENTION_RECORD_SIGNATURE_DOMAIN ‖ dcs(EpochRetentionRecord)
```

where `RETENTION_RECORD_SIGNATURE_DOMAIN` is
`cipherocto/retention-record-signature/v1` (40 bytes). The domain is a prefix
with no separator, suffix or length field, and the signature is made over that
preimage directly under the root key — not a hash of it — exactly as
`verify_signed_epoch_record` checks it. The prefix is distinct from
`RETENTION_LEAF_DOMAIN`, `RETENTION_NODE_DOMAIN`, `RETENTION_CHAIN_DOMAIN` and
`RETENTION_ANCHOR_DOMAIN`, so a signed record cannot be mistaken for a link,
leaf or anchor preimage. An implementation MUST NOT substitute another domain
or hash the preimage before signing. An earlier revision allocates only the
authority and leaves the preimage unstated; this paragraph closes that gap.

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

**The specified solution is §C7.1.1's `RetentionAnchor`, and it is the same one.**
A whole-chain rewrite changes `root` and `record_count`, and a witness the ledger
holder does not control signed the original values. Declaring the gap without
naming what closes it would be an observation rather than a finding, so this RFC
names it: `WholeChainRewrite` is closed by a `RetentionAnchor` whose witness is
not the ledger holder, landed by the same mission
`missions/archived/completed/0985-the-retention-anchor.md` that §C7.1.1 names. That mission
has landed the witness-signed path: a whole-chain rewrite re-signed from genesis
changes `root` and `head_record_hash` and fails against an anchor signed by the
chain's governance authority. A deployment that publishes no anchor retains the
gap.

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
tree's epoch is an index rather than a clock reading, and RFC-0984's determinism
rule forbids a retention decision from reading a clock. (`ChainEpochSource`
declares `RealTimeRelation::None`, so an epoch index carries no wall-clock
meaning at all — an earlier revision of this paragraph said it carried "a bounded
real-time window", which is false of that source.)

**C8.3 — the validity rule.** A signature made by a method that has since been
revoked is valid **iff** the method's published epoch is strictly less than
`revoked_at`.

**The epoch is published, not recovered.** An earlier revision of this section
claimed the rule is decidable from the key alone, because RFC-0979's derivation
"binds `key_epoch` into the operational key" and a signature by the key of epoch
_e_ "is identifiable as epoch _e_". **That is false.** `key_epoch` is an HKDF
input alongside the root **private** key, and the expand destroys it: neither the
32-byte seed nor the public key derived from it carries an epoch, and a verifier
cannot test candidate epochs without the root private key. RFC-0979's R3 says the
opposite, and RFC-0983 §W6 exists precisely because of it.

The epoch therefore travels in **agreed state**, not in the key: RFC-0983 §W6
requires a derived method to publish `derivation: Some(OperationalKeyProvenance {
purpose, key_epoch })`. The verifier resolves the signing key to its published
method, reads `derivation.key_epoch`, and compares it to `revoked_at`. Both
values come from the signed document, so neither is a caller's claim.

**C8.3.1 — a method with no provenance is undecidable, not valid.** A method
carrying `derivation: None` was not produced by RFC-0979's derivation, so no
epoch exists to compare. A verifier MUST report that as undecidable rather than
treating it as valid-when-made: a rule that defaulted the unknown case to
"valid" would let a revoked key's holder simply omit the provenance. The
implementation returns a three-valued outcome — valid-when-made, revoked, or
undecidable — and never a boolean over an unknown epoch.

**C8.3.2 — the caller does not supply the epoch.** An API that took the signing
epoch as an argument would be an unauthenticated claim a holder of a revoked key
could choose freely. The comparison reads `self.derivation.key_epoch` only.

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

**C9.1 — an extension id has no canonical strength.** An extension policy
declares a strength through RFC-0984's required `strength()` method, which is
reachable on the policy the registry holds. That declaration is **not** a
canonical strength, and the floor compares **canonical** strengths only. An
implementation MUST NOT add a stored strength column, a side table, or any second
place a strength is read from: the method is the declaration, and a second
reading of it is a second place for the two to disagree.

**C9.1.1 — what "canonical strength" means.** The canonical strengths are the
`RetentionStrength` values that RFC-0984's four canonical ids declare in §R3.
An extension id has no canonical strength because no RFC reviewed what it
delivers, so a reader cannot check its claim against anything. `RetentionStrength`
is therefore an ordered enum over **how much reuse a policy can detect**, and the
floor compares two canonical policies' values — never an extension's.

**C9.1.2 — the registry does not validate a declaration against behaviour.** No
mechanism checks that an extension policy's `strength()` matches what its `admit`
does. This is the same shape as RFC-0984's `does_not_protect_against`: the
registry checks the declaration, not the behaviour. An honest-looking false
declaration passes, and that is why the declaration is not honoured.

**C9.2 — moving to an extension id is refused, in the regimes where a document chooses its own policy.** Under `DocumentNamed` and `ScopeMapped`, a document whose selection resolves to an extension id MUST be refused with `RetentionSelectionError::ExtensionPolicyNotSelectable { policy }` (RFC-0984 §R4), whatever strength the extension declares — whether or not it has a stored predecessor, and whether the document carries the id directly or through a scope the chain maps to it. No canonical strength exists for either side of a comparison, so the refusal is not `RetentionDowngrade`; it is raised by RFC-0984's registry under `DocumentNamed` and by the storage boundary under `ScopeMapped`. An unreviewed claim cannot raise a floor. No chain floor can be evaluated against a policy that has no canonical strength (§C9.1).

**C9.2.1 — under `ChainFixed` no party raises the per-write refusal.** The move to an extension id would be the chain's, not a document's, and RFC-0984 §R5's floor is vacuous by construction because both ids are the chain's. §C7.6 sanctions a transition between two canonical ids and states what protects the records written before it. The chain's own **configuration**, however, refuses an extension id: §C1.2 refuses a chain policy that is not a canonical id with `ChainPolicyNotCanonical` before it can be stored, because the chain's floor is compared against it and an extension id has no canonical strength. An implementation MUST NOT apply §C9.2's per-write refusal under `ChainFixed`; the configuration refusal is independent and means the transition to an extension id cannot land.

**C9.3 — moving from an extension id to a canonical one is always permitted.**
The floor constrains weakening, not strengthening.

### C10 — the scope kind an identity needs

RFC-0984's Q5 asks whether `ScopeMapped` needs a new scope kind, because a DID
identity is none of `MISSION`, `DOMAIN` or `SHARD`, and an extension-range scope
kind is not agreed state.

**C10.1 — a canonical kind is allocated, and it has landed.** `octo-scope::ScopeKind`
gains `IDENTITY = 0x0004`, in the canonical band. An identity-scoped policy
mapping is then agreed state, and RFC-0984's §R4 constraint — an extension-range
id may not refuse — applies to scope kinds exactly as it applies to policy ids.

**C10.2 — the subject is the identity's canonical hash.** `ScopeId::new(ScopeKind::IDENTITY, hash)`
where `hash` is the identity's canonical hash, so two readers derive the same
scope from the same identity.

**C10.3 — this is an amendment to `octo-scope`'s canonical band, and it is no
longer outstanding.** An earlier revision said it "lands as a mission, not as an
edit to an RFC", which described it as future work. It landed: `ScopeKind::IDENTITY`
is `ScopeKind(0x0004)` at `crates/octo-scope/src/lib.rs:64`, `is_canonical` is
`0x0001..=0x0004` at `:71-72`, and `FIRST_EXTENSION` remains `0x0100` at `:67`.
The reserved band therefore starts at `0x0005`, which is what RFC-0984's
Motivation table now says.

What remains outstanding is **not** the allocation. It is that no code outside
`#[cfg(test)]` constructs a `ScopeId` with this kind, so the mapping from an
identity to a policy is specified and unexercised. That is a wiring gap, and it
belongs in the mission that wires `ScopeMapped`, not in this section.

**C10.4 — the scope-to-policy mapping is chain configuration, with a carrier,
an authority and one epoch.** RFC-0984's floor applies under `ScopeMapped`:
the document names a scope, and the floor compares the policies the two
scopes resolve to. **A rule whose enforcement point does not exist is a gap
the RFC must close, not one it may defer** (`docs/BLUEPRINT.md` §When a
requirement has no carrier). An earlier revision of RFC-0984 declared this gap
and named a mission to close it; the mission was never filed and the carrier,
the authority and the epoch binding were never stated. **This section states
all three.**

| Property  | What it is                                                                                                                                                                                                   |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Carrier   | `ChainParams.retention_scope_policy`, a map from an identity's scope (§C10.2) to the policy that scope carries                                                                                               |
| Authority | the chain's amendment path — the authority's root key over the proposal, the governance model of §C1.5, and `amendment_delay_epochs` (§C3.1). Governance publishes the mapping; the ledger holder never does |
| Epoch     | the **active** params at the current epoch. Both sides of any comparison resolve against **one** read of that mapping, so they cannot disagree                                                               |

**Why chain configuration and not the policy registry.** RFC-0984's registry
holds `BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>` and
nothing else (§R4), so it holds no mapping and cannot resolve a scope. The
chain's configuration is where the tree already keeps chain-wide policy
configuration, and putting the mapping there supplies the authority and the
epoch binding from machinery that already exists rather than inventing a new
write path for it.

**One read, both sides.** A verifier or a boundary resolving a scope reads the
**active** `ChainParams` at the current epoch and resolves every scope it
needs from that one map. §C3.1.1's fence refuses a lower epoch rather than
rewinding, so the map is a function of the highest epoch at which the
configuration was resolved. An implementation MUST NOT resolve one side of a
comparison at a different epoch, or against a different mapping, from the
other side.

**A scope absent from the mapping resolves to nothing, and the write is
refused.** A missing mapping is not a weaker policy and not a default. The
refusal is fail-closed, because a default is a choice made on a reader's
behalf by whoever wrote the fallback.

**The mapping is chain-wide, so it grows with the identities that use
`ScopeMapped`.** Each amendment replaces the whole `ChainParams` (§C1.1), so a
chain carrying many identities carries many entries. That is the cost of
holding the mapping in agreed configuration rather than in a registry that
does not exist yet, and it is stated here rather than left implicit.

### C11 — an unconfigured chain refuses

RFC-0984's Q1 asks whether an unconfigured chain should bind a default regime or
refuse writes until a regime is bound, and records that a default is still a
choice a reader may mistake for a recommendation.

**C11.1 — an unconfigured chain refuses writes.** The refusal is
`ChainConfigError::UnconfiguredChain`.

An earlier revision justified this with "every surveyed precedent refuses rather
than defaults". **That overclaim is corrected.** The survey it cites records the
opposite for the default question: Cosmos SDK's genesis is four functions per
module — `DefaultGenesis`, `ValidateGenesis`, `InitGenesis`, `ExportGenesis` —
so a module **does** ship a default genesis, and the research report this RFC
draws on says so in the same document that makes the claim.

**The distinction the overclaim collapsed.** The precedents refuse a **privileged
write from a non-authority**: a Cosmos `MsgUpdateParams` from a non-authority
fails with `ErrInvalidSigner`, and there is no direct CLI path to it. That is a
statement about **who may amend**, and it is the property this RFC's §C2.1
carries. It is not a statement about whether an unconfigured chain gets a
default, and the surveyed systems do not agree on that.

**So the justification is this RFC's own argument, not a precedent.** A default
binding is a choice made on a reader's behalf by whoever wrote the fallback, and
under RFC-0984's regime set a wrong default is a divergence: two nodes given
different genesis material resolve different regimes, and RFC-0978 classes an
unrecoverable divergence HIGH. Refusing is the option whose outcome does not
depend on a value no entry records. An implementation MUST NOT cite precedent as
the reason; the reason is the divergence, and the precedent is at best a
comparable choice made for a comparable reason.

**C11.2 — genesis names the regime.** The default _binding_ is removed; the
built-in _policies_ remain. Shipping four canonical policies is a toolbox;
binding one to a chain is configuration, and configuration belongs at genesis.

**C11.3 — the regime cannot be omitted, and the refusal is at the first write.**
An earlier revision said "the refusal is surfaced at genesis, not at first
write", which described a check that does not exist and cannot fire. `ChainParams`
carries `retention_regime: BindingRegime`, `BindingRegime` is a closed enum with
no unset variant, and `ChainGenesis` carries `params: ChainParams` — so **a
genesis that omits a regime is unrepresentable**, and a genesis-time refusal for
omission is a gate that cannot fail.

The two states that can actually occur, and what refuses each:

| State                                            | Where it is caught                                                               |
| ------------------------------------------------ | -------------------------------------------------------------------------------- |
| a `ChainGenesis` whose params violate `validate` | `ChainParams::validate`, which §C1.2 requires before a genesis binding is stored |
| no `ChainGenesis` record for the chain at all    | the first write, with `UnconfiguredChain` (§C11.1)                               |

**What is not specified, deliberately.** There is no genesis-time validation
entry point in this RFC: `ChainGenesis` is a value, and whether a deployment
validates it at construction or at first use is a wiring choice. An
implementation MUST NOT describe the first-write refusal as a genesis-time check.
The error is real and the boundary is the write.

## Determinism Requirements

1. `amend_params` MUST be a pure function of its **full** input: the stored
   genesis epoch, the stored authority, the authority's **DID document** (which
   §C2.1's `resolve_actor` reads to resolve the root key), the stored **active**
   params, the stored **pending** list, the stored proposal, the supplied
   replacement value, the proof, the current epoch, and **the
   `EpochRetentionPolicySnapshot`** `validate` reads through its
   `ParamsValidationContext` (§C1.2's `UnallocatedId`, `MissionBoundBelowFloor`
   and `ChainPolicyNotCanonical` resolve an id and a strength through RFC-0984's
   open registry, which a third party registers into). No wall clock, no
   randomness. An earlier revision listed only the authority, the value, the
   proof and the epoch — but §C2.2.1 reads the stored proposal, §C3.1 reads
   `amendment_delay_epochs` from the **active** params, and §C3.2 reads the
   **pending** list to decide `AmendmentConflict`; §C1.2's `ReservedEpoch` also
   reads the genesis epoch. A purity claim that omits the inputs it reads is not
   a purity claim.

   **The registry is named as a snapshot, not as ambient state.** RFC-0984 §R1
   makes the registry open, so "the registry" is not a value — an
   `EpochRetentionPolicySnapshot` (RFC-0984 §R4) is. An implementation MUST take
   the snapshot at the call and pass it, and MUST NOT read the registry's
   interior after the call begins. Two readers holding the same inputs MUST
   reach the same outcome.

2. The epoch boundary MUST come from `ChainEpochSource`'s epoch index. Two
   readers at the same epoch MUST see the same active params. The epoch index is
   **not** monotone — `ChainEpochSource` declares `monotonic: false` — so the
   epoch registry's fence is the enforcement point for a regression (§C3.1.1),
   and an implementation MUST NOT treat a regressed epoch as a new, lower
   boundary.
3. `proposal_id` MUST be a pure function of the ten `ProposalIdentityInput`
   fields §C4.1 names, and MUST NOT depend on when it was computed. The pending
   list's order is §C3.2.2's — ascending by `applies_at_epoch`, which is total
   because at most one entry exists per epoch. **There is no fold**, and an
   implementation MUST NOT introduce an acceptance-order sort: no field records
   arrival.
4. `validate_against` MUST be a pure function of `MissionParams`,
   `MissionBounds`, the chain's `BindingRegime`, the chain's
   `retention_policy`, the `ChainId` and the `MissionId` — the six parameters
   its widened signature (§C6) takes. A mission's settings MUST NOT be resolved
   by arrival order, and the function MUST NOT read the retention-policy
   registry or any ambient chain state: both the regime and the chain's policy
   are supplied by the caller, which is what makes §C6.4's `ChainFixed` rule
   checkable at all.
5. A record's `previous` MUST be
   `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(EpochRetentionRecord_{i-1}))` where
   the predecessor is **the retained record with the greatest `epoch` strictly
   less than this record's `epoch`**, or the §C7.1 genesis constant when the
   identity holds no retained record with a lower epoch. The construction is
   fixed: an implementation MUST NOT substitute the §C7.1.2 leaf hash or any
   other digest. An earlier revision said "the record at the immediately
   preceding epoch", which diverges from this rule whenever an identity's
   retained epochs are non-contiguous.
6. **Reading is a function of the epoch, not of arrival.** A reader at epoch `e`
   resolves `active` by applying every pending entry whose `applies_at_epoch <= e`
   in ascending order, starting from the stored active params. Two readers holding
   the same stored state and the same epoch MUST resolve the same params, and an
   implementation MUST NOT resolve them by the order entries were written.

## Error Handling

| Condition                                                                                    | Refusal                                                                | Fail-closed |
| -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- | ----------- |
| no genesis record for the chain                                                              | `UnconfiguredChain`                                                    | yes         |
| caller is not the stored authority                                                           | `InvalidAuthority`                                                     | yes         |
| proof does not verify                                                                        | `ProofRejected`                                                        | yes         |
| replacement value fails validation                                                           | `Invalid(ParamsViolation)`                                             | yes         |
| payload not covered by the proposal identity                                                 | `PayloadNotCovered`                                                    | yes         |
| a second entry for one epoch, or a third pending entry                                       | `AmendmentConflict { epoch }`                                          | yes         |
| boundary earlier than the delay permits                                                      | `DelayNotElapsed`                                                      | yes         |
| a mission widens a bound                                                                     | the `MissionConfigError`                                               | yes         |
| a document's selection resolves to an extension id under `DocumentNamed` or `ScopeMapped`    | `RetentionSelectionError::ExtensionPolicyNotSelectable` (RFC-0984 §R4) | yes         |
| a payload names a kind with no registered applier                                            | `UnknownPayloadKind { kind }`                                          | yes         |
| a document's resolved policy is below the chain floor under `DocumentNamed` or `ScopeMapped` | `RetentionSelectionError::BelowChainFloor` (RFC-0984 §R4)              | yes         |
| a document's `retention_selection` is missing or wrong-shaped for its regime                 | `RetentionSelectionError::InvalidSelection` (RFC-0984 §R4)             | yes         |

**The downgrade refusal is scoped to the regimes where a document chooses its
own policy.** Under `ChainFixed` no party raises §C9.2's per-write refusal,
because RFC-0984 §R5's floor is vacuous by construction there. A chain whose
own `retention_policy` is an extension id is refused at configuration by
§C1.2's `ChainPolicyNotCanonical` before it can be stored, and §C7.6 sanctions
a transition between two canonical ids. §C9.2 applies under `DocumentNamed` and
`ScopeMapped`.

Every refusal is fail-closed. An unconfigured chain, an unknown policy id and an
unverifiable proof are all refusals rather than defaults, because a default is a
choice made on a reader's behalf by whoever wrote the fallback.

## Implicit Assumptions Audit

| Assumption                                                               | Where relied upon | Blast radius if false                                                   | Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------ | ----------------- | ----------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A chain's genesis is agreed by every node in it                          | §C1, §C3          | two readers hold different params; RFC-0978 classes it HIGH             | **Not enforced, and not enforceable by this RFC.** An earlier revision graded this "Enforced by construction: params are keyed by `ChainId`", which overstates the substrate twice. `ChainId` keys the registry's **document rows**; no params store exists, so nothing is keyed by it yet. And the trait's **default** `register_in_chain` ignores its `_chain_id` argument and forwards to `register`, so chain-keying is an implementation property, not a trait guarantee. Agreement on genesis is a deployment property — every node must be given the same `ChainGenesis` — and a node that cannot resolve it refuses with `UnconfiguredChain` (§C11.1). That is a refusal, not an agreement |
| The amendment authority's root key is not compromised                    | §C2               | params can be rewritten by an attacker                                  | Inherited from RFC-0983; the mitigation is root-key custody, not a protocol rule                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| An epoch index is agreed, and monotone only up to a declared reorg depth | §C3, §C8          | a boundary fires at different times; revocation compares across readers | **Not monotone, and the residual is named.** `ChainEpochSource::capabilities` declares `monotonic: false` — _"A reorg can lower the finalized height, so the epoch can go backwards. The registry's fence is what refuses that."_ (`crates/octo-time/src/epoch.rs:392-394`) — and the constructor's `max_reorg_depth` bounds how deep a reorg may be (`:288-301`). The fence is the enforcement point; §C3.1.1 adds the boundary rule. An earlier revision graded this row "monotone" and cited the source as the enforcement, which the source contradicts                                                                                                                                        |
| A proposal's stored fields are those that were voted on                  | §C4               | an executor applies a payload nobody approved                           | **Not enforced, and the residual is named.** §C4.3's storage-against-derivation test asserts only that the stored id equals `proposal_id(stored fields)`; a proposal whose stored fields were never voted on, with a correctly derived id over them, passes. What the check does catch is a stored record that disagrees with its own identity — substitution after storage, not a payload nobody voted on. Closing the assumption needs the voting record to commit to the same fields the proposal stores, which this RFC does not specify                                                                                                                                                       |
| A ledger holder does not rewrite and re-sign the whole chain             | §C7               | the chaining guarantee is weaker than it reads                          | Declared as `RetentionGap::WholeChainRewrite` rather than left implied; closed by §C7.1.1's witness-signed `RetentionAnchor`, landed by `missions/archived/completed/0985-the-retention-anchor.md` when an anchor exists and verifies. A deployment that publishes no anchor retains the gap                                                                                                                                                                                                                                                                                                                                                                                                       |
| A mission's descriptor is the one RFC-0855 specifies                     | §C6               | two parallel mission carriers                                           | **Enforced at the descriptor read.** RFC-0855 v1.3.0's `MissionDescriptor` carries `retention_policy`, and `MissionParams::from_descriptor` reads it from the descriptor, refusing a descriptor that supplies none with `MissionConfigError::MissingRetentionPolicy`. The descriptor remains the one RFC-0855 specifies and this RFC introduces no second carrier type.                                                                                                                                                                                                                                                                                                                            |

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

## RFC-0008 Execution Class Mapping

| Path                                      | Class                             | Reason                                                                                                  |
| ----------------------------------------- | --------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `ChainParams::validate`                   | A — pure                          | a total function of the params and the stored authority; no I/O, no clock                               |
| `proposal_id`                             | A — pure                          | BLAKE3 over a DCS struct of ten fields; deterministic                                                   |
| `MissionParams::validate_against`         | A — pure                          | a function of the mission params, the bounds, the regime, the chain's policy, the chain and the mission |
| `amend_params`'s checks                   | A for the checks, B for the reads | the checks are pure; the authority, the proposal, the active params and the pending list are state      |
| `amend_params`'s persist                  | B — stateful, single-writer       | it appends a pending entry under the params store's lock                                                |
| the epoch boundary                        | B — reads the epoch source        | `ChainEpochSource` is a consensus-derived source; consulting it reclassifies a path out of class A      |
| `ProposalExecutor::execute`               | B — stateful, single-writer       | it transitions `Approved → Executed` and calls the write path                                           |
| `SignedEpochRecord` verification          | A — pure                          | signature and linkage checks over values the caller supplies                                            |
| `ConsistencyProof` verification (§C7.1.2) | A — pure                          | recomputes the leaf and folds the path against the carried root                                         |

**The line that matters.** Every refusal this RFC specifies is reachable from
class A given its inputs, and every state read is named. A path that reads the
pending list, the active params or the epoch source is class B, and an
implementation MUST NOT describe such a path as pure.

## Lifecycle Requirements

The stateful actors are the **chain's configuration** and an **identity's
retention ledger**.

**Chain configuration.**

| State                       | Entered by                     | Exited by                                      | Deterministic? | Signing requirement    |
| --------------------------- | ------------------------------ | ---------------------------------------------- | -------------- | ---------------------- |
| Unconfigured                | —                              | a `ChainGenesis` is bound                      | yes            | none                   |
| Configured, nothing pending | a genesis binding              | an amendment is executed                       | yes            | root key, at the write |
| Configured, pending         | `amend_params` stores an entry | the epoch reaches `applies_at_epoch` (§C3.2.4) | yes            | already discharged     |
| Configured, params replaced | a pending entry applies        | a further amendment is executed                | yes            | already discharged     |

There is no state in which params change without a root-key proof and an
`Approved` proposal, and no state from which an unconfigured chain becomes
configured except a genesis binding.

**An identity's retention ledger.**

| State     | Entered by                                                                                                                                                                                                    | Exited by                                    | Deterministic? | Signing requirement                     |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------- | -------------- | --------------------------------------- |
| No record | —                                                                                                                                                                                                             | a first `SignedEpochRecord`                  | yes            | root key, over the record               |
| Chained   | a record whose `previous` names a present one                                                                                                                                                                 | the record is pruned by the retention policy | yes            | root key, over the record               |
| Pruned    | the retention policy removes the oldest records                                                                                                                                                               | further pruning, or nothing                  | yes            | none — the anchor still commits to them |
| Truncated | the presented head does not match the anchor's `head_epoch` and `head_record_hash`, or a presented record **other than the earliest presented record** names a predecessor the presented ledger does not hold | nothing — the verifier refuses               | yes            | —                                       |

**An earlier revision entered `Truncated` whenever a record's `previous` named
an absent predecessor.** A ledger pruned at its oldest end presents exactly that
shape, so either pruning never happened — contradicting the `Chained` exit and
§Economic Analysis — or every pruned ledger was refused as truncated. `Pruned` is
now its own state, and `Truncated` is the narrower condition §C7.1.1's anchor
rule actually detects, stated in the table above and nowhere restated in other
words: a head mismatch, or a break at a presented record **other than the
earliest presented record**. An earlier revision of this paragraph restated the
table as "a break that is not at the pruned end", which a verifier cannot
evaluate — nothing in its inputs says which end was pruned.

**Truncated is a refusal, not a state a reader can proceed from.** §C7.1
records that the genesis constant does not detect truncation, so a verifier MUST
refuse a chain whose earliest presented record links to a predecessor it cannot
supply, **unless** a §C7.1.2 `ConsistencyProof` shows that record is included in
the anchor's `root` at its original index. The anchor is what supplies the
missing prefix, so a presented ledger shorter than the anchor's `record_count` is
a `Pruned` ledger and not a truncated one. **An earlier revision stated this
refusal unconditionally**, which refused every pruned ledger and contradicted
§C7.1.1's verification rule on the same input.

## Performance Targets

None of this is a hot path. An amendment is a governance act; a retention record
is written once per epoch per identity that retains one.

| Metric                          | Target                                                                                                          | Measured                          |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| `proposal_id` derivation        | one DCS struct of ten fields, one BLAKE3-256                                                                    | `null` — no implementation exists |
| `amend_params` cost             | one Ed25519 verification, one BLAKE3 over the params, reads of the authority, the proposal and the pending list | `null` — no implementation exists |
| Boundary application            | one epoch read, at most two pending entries compared                                                            | `null` — no implementation exists |
| `ConsistencyProof` verification | one leaf recomputation and a fold over `path`                                                                   | `null` — no implementation exists |

**An unmeasured metric is `null`, not zero.** No implementation of this RFC
exists, so no figure here is a measurement. An implementation that fills these in
must measure them rather than assert them.

## Adversarial Review

| Threat                                                             | Impact                                                      | Mitigation                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------------ | ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A compromised node amends params with its operational key          | the chain's configuration is rewritten                      | §C2.1 requires the root key's proof, verified at the write                                                                                                                                                                                                    |
| An old proof is replayed to resurrect a superseded value           | a withdrawn configuration returns                           | §C2.2.2: the proposal's terminal `ProposalState::Executed` — a terminal state cannot return to `Approved`, so its payload can never be applied twice. The pending entry is not the protection: §C3.2.4 prunes it at exactly the epoch the replay would target |
| A proof from one chain amends another                              | cross-chain configuration forgery                           | §C2.2 binds `chain_id` into the context; `ChainMismatch` refuses and §C2.5 refuses a proof bound to another chain as `ProofRejected`                                                                                                                          |
| A payload is substituted after approval                            | the executor applies something nobody voted for             | §C4.1's identity covers the payload; §C5.1 re-derives before any applier sees it                                                                                                                                                                              |
| Two amendments target one epoch                                    | the boundary's outcome depends on an order no field records | §C3.2.1 refuses the second with `AmendmentConflict`                                                                                                                                                                                                           |
| A majority approves a model that replaces the one constraining it  | a one-time majority permanently escapes its own constraint  | §C1.5.1: `AmendmentAuthority::governance_model` is genesis-fixed and not amendable                                                                                                                                                                            |
| A mission declares a policy that is not the one running            | a reader audits a descriptor with no effect                 | §C6.4: under `ChainFixed` the mission restates the chain's policy, and a mismatch is refused                                                                                                                                                                  |
| A mission asks for `0` on a bounded chain                          | an unlimited, permanent mission on a bounded chain          | §C6.1's guard is on the chain's side being bounded, and `0` from a mission is then a widening                                                                                                                                                                 |
| A ledger writer truncates a chain and re-signs the earliest record | a shorter history verifies as a complete one                | **not stopped today.** §C7.1 and §C7.1.1 state that the genesis constant does not detect it; §C7.1.1 specifies the `RetentionAnchor` surface that does, and names the mission that lands it                                                                   |
| A ledger writer rewrites and re-signs every record                 | the chaining guarantee is weaker than it reads              | not stopped today; declared as `RetentionGap::WholeChainRewrite` (§C7.5), closed by the same `RetentionAnchor`                                                                                                                                                |
| A node is given different genesis material than its peers          | two readers resolve different params                        | **not stopped by this RFC.** §Implicit Assumptions records it as a deployment property                                                                                                                                                                        |
| An extension policy claims a strength it does not deliver          | a floor is raised by an unreviewed claim                    | §C9: an extension id has no canonical strength, and moving to one is refused whatever it declares, in the regimes where a document chooses its own policy                                                                                                     |

## Adversary Analysis

| Adversary                            | Capability                         | What stops it                                                                                   |
| ------------------------------------ | ---------------------------------- | ----------------------------------------------------------------------------------------------- |
| Compromised node                     | holds an operational key           | §C2.1 requires the root key; an operational key cannot amend params                             |
| Malicious governance majority        | approves any payload               | bounded by `MissionBounds` and by the delay; cannot widen a chain-fixed bound                   |
| Executor operator                    | controls the executor              | holds no key; re-derives identity; cannot apply an unapproved payload                           |
| Ledger holder                        | controls ledger storage            | records verify against the root key at the storage boundary (§C7.4)                             |
| Chain participant with a stale epoch | reads params one epoch behind      | the boundary is deterministic from the epoch index; a stale reader is detectable, not divergent |
| Whole-chain rewriter                 | rewrites and re-signs every record | not stopped by the chain; declared as `RetentionGap::WholeChainRewrite`                         |

**Decision 1 — an unconfigured chain refuses rather than binding a default.**

1. _Who benefits from breaking it?_ A deployment that wants to start without
   writing genesis material, and an attacker who wants two nodes given different
   material to resolve different regimes.
2. _What does it cost them?_ With a default: nothing — the fallback runs. With a
   refusal: a genesis binding, which is one value per chain.
3. _What do they gain?_ Under a default, a node whose genesis material was
   omitted still writes, under a regime nobody chose. Two such nodes diverge.
4. _What is the defense, and its cost to legitimate operation?_ `UnconfiguredChain`
   at the first write (§C11.1). The cost is that a deployment cannot start
   without genesis material, and that the refusal surfaces at the first write
   rather than at genesis (§C11.3).
5. _What is the residual?_ A node given the **wrong** genesis material still
   writes. Agreement on genesis is a deployment property, and §Implicit
   Assumptions records it as unenforced rather than claiming it is keyed by
   `ChainId`.

**Decision 2 — the amendment authority's governance model is genesis-fixed.**

1. _Who benefits from breaking it?_ A majority that can amend the model
   constraining it, once.
2. _What does it cost them?_ One amendment, approved under the permissive model
   they already control.
3. _What do they gain?_ Every future amendment is judged by a model they chose.
   The constraint that bound them is gone, permanently.
4. _What is the defense, and its cost?_ §C1.5.1: `amend_params` MUST NOT write
   `AmendmentAuthority::governance_model` and refuses an attempt. The cost is
   that changing the approving model requires a new chain, not an amendment.
5. _What is the residual?_ A genesis author chooses the model in the first
   place. That choice is not reviewable by this RFC, and a bad one is not
   correctable by governance.

**Decision 3 — the retention record chains, and the gap is declared rather than
closed.**

1. _Who benefits from breaking it?_ A ledger holder who wants a retired epoch
   re-admitted, and a whole-chain rewriter.
2. _What does it cost them?_ A rewrite of one record breaks every later record's
   `previous`, so they must rewrite the suffix. Rewriting everything costs a
   re-sign of every record.
3. _What do they gain?_ Reuse of a retired epoch that no retained record still
   witnesses.
4. _What is the defense, and its cost?_ Chaining (§C7), root-key authorization
   of each record (§C7.4), and a declared `WholeChainRewrite` gap (§C7.5). The
   cost is one record per epoch per retaining identity, which is why
   `METHOD_SET_ONLY` exists.
5. _What is the residual?_ Truncation (§C7.1.1) and whole-chain rewrite (§C7.5)
   are closed for an identity whose ledger is anchored by the witness-signed
   `RetentionAnchor` path the anchor mission landed
   (`missions/archived/completed/0985-the-retention-anchor.md`, claimed 2026-12-17). A
   deployment that publishes no anchor retains both gaps, and both are stated
   rather than papered over.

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

**TV-0985-1 — proposal identity.** Inputs are fixed test values, chosen for the
vector and not drawn from any deployment. `PROPOSAL_ID_DOMAIN` is
`cipherocto/governance-proposal-id/v1` (**36 bytes**, measured — an earlier
revision of this vector said 35, which §C4.1 already corrected).

**All ten `ProposalIdentityInput` fields are supplied.** An earlier revision
listed six, called itself "the six-field struct", and then claimed its inputs and
field order were normative — a normative input set omitting `chain_id`, `issuer`
and `governance_model` cannot reproduce the preimage. The vector below is a
**complete** preimage, in §C4.1.3's declaration order and field ids:

```text
id  1  chain_id                = "cipherocto-mainnet"
id  2  issuer                  = "did:octo:tv0985-1-issuer"
id  3  decision                = PolicyModification (tag 5 / discriminant 0x0005)
id  4  payload.kind            = 0x0001
       payload.body            = empty (DCS BYTES: u32_be(0), four zero bytes)
id  5  governance_model        = 0x0002   (GovernanceModelId::DAO)
id  6  quorum_bps              = 3333
id  7  approval_bps            = 6667
id  8  voting_opens_at_millis  = 1_700_000_000_000
id  9  voting_closes_at_millis = 1_700_086_400_000
id 10  emergency_authority     = None (tag 3 / discriminant 0x0003)
```

The `decision` tag is **5**, the landed 1-based discriminant of
`PolicyModification` — not the 4 an earlier 0-based pin would have produced
(§C4.1.3).

The expected digest is **`e232b222a555b4cca93b5321034b23c4b95e632f06ea45178604c98de802d260`** (32 bytes, lowercase hex). It is pinned against an independent DCS encoder written from §C4.1.3 and §C4.1.3.1 and RFC-0126 rather than from `octo_determin`; that encoder reproduces the preimage above byte for byte and computes the digest over `PROPOSAL_ID_DOMAIN ‖ preimage` (`crates/octo-governance-core/tests/tv_0985_1_proposal_identity.rs`). The vector is now pinned: its inputs, field ids, field order and digest are normative.

**TV-0985-2 — the trivial inclusion proof.** A tree holding exactly one record
yields an empty `path` and empty `position_bits`, with `root == leaf`. This is a
definitional vector and holds by §C7.3.

## Alternatives Considered

**A params struct per module, as Cosmos does.** Rejected as a shape for this
tree: the tree's configuration surfaces are few and the per-module keeper pattern
brings an address-based authority the tree does not have. The transferable parts
— authority fixed at genesis, checked at the write, whole-value replacement — are
adopted in §C1 and §C2.

**Node-local configuration.** Rejected outright, as RFC-0984 already rejected it:
two readers resolving differently hold different state, and RFC-0978 classes an
unrecoverable divergence as HIGH.

**A default regime for an unconfigured chain.** Rejected in §C11. The reason is
the divergence, not a precedent: a default binding is a choice made on a
reader's behalf, and under RFC-0984's regime set a wrong default is an
unrecoverable divergence that RFC-0978 classes HIGH.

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

None. Every item this RFC registered is closed or settled in this revision:

- **The RFC-0858 family-table scope question.** Resolved: RFC-0858 v1.113.0
  and RFC-0853 v1.7.0 settle the scope as RFC-0858's own labelled derivations —
  every derivation in RFC-0858 that carries a label uses a label from its §4.1
  table and no other, no ORR derivation runs through the primitive unless its
  label is in that table, and the table is not a tree-wide registry. RFC-0979
  Q1 records the decision and the re-run census: 20 resolved labels passed as
  the primitive's salt, 13 outside RFC-0858's table and 7 inside it, none of
  the thirteen an ORR derivation, so no row is required for any of them. The
  `ocrypt:nonce:v1` prohibition binds ORR only, which places
  `octo-network::ocrypt`'s non-test use outside it.
- **The RFC-0855 `mission_hash` amendment.** Landed in RFC-0855 v1.3.0: the
  preimage covers every descriptor field that determines what the mission is —
  `mission_type`, `governance_model`, `cryptographic_suite`, `max_participants`,
  `min_participants`, `ttl_epochs`, `flags` and `retention_policy` — excluding
  `descriptor_version` (optimistic concurrency) and `mission_root` (derived after
  genesis).
- **A second chain namespace.** Allocated and bound: RFC-0010 v1.8 allocates
  `cipherocto-testnet` alongside `cipherocto-mainnet`, with its pinned tag and
  the same `Rfc` classification. The allocation fixes no genesis value,
  authority DID or params; each chain binds its own `ChainGenesis` through
  `ChainConfigStore` keyed by its `ChainId`, and §C1.4.1 makes the two chains'
  genesis, active params, pending amendments and `retention_scope_policy`
  independent of each other.
- **Cross-chain params migration.** Settled as a destination-chain amendment:
  RFC-0985 defines no migration payload, write path or source-chain authority;
  moving a chain's configuration to another chain is an ordinary amendment to
  the destination through §C2 and §C5, inheriting the destination's authority,
  proof context, epoch boundary, conflict rules and refusals (§C1.4.2).

## Rationale

**Why the chain is the root and not a governance contract.** A chain is already
the agreed namespace in this substrate — `ChainId` keys the shipped storage's
document rows, which is an implementation property and not a trait guarantee
(the trait's default `register_in_chain` ignores its `_chain_id` argument) — so
making it the configuration root stops the regress without inventing a new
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
no entry explains. The epoch is placeable and agreed, and **monotone only up to
the chain's declared reorg depth** — `ChainEpochSource` declares
`monotonic: false`, and the epoch registry's fence is what refuses a regression
(§C3.1.1).

**Why the digest was recorded as outstanding, and how it was pinned.** A vector
computed only by the implementation that defines the encoding verifies nothing,
so the inputs were recorded as normative with the digest outstanding until an
independent DCS encoder reproduced the preimage byte for byte and computed the
pinned digest above.

## Open Questions

**Q1 — the `MissionBounds` band's interaction with `DocumentNamed`.** Resolved:
under `DocumentNamed` (and `ScopeMapped`) the document's `retention_selection`
is the policy the retention boundary reads; a mission's
`MissionParams.retention_policy` is a floor-checked declaration, validated per
§C6.4 at or above the chain's `min_retention_policy` floor, and it never
displaces or overrides the document's selection.

**Q2 — whether the executor may execute a proposal whose payload kind is
unregistered.** Resolved: an unregistered payload kind is refused at
**execution** time with `UnknownPayloadKind`, not at proposal time. Proposal
admission does not consult the applier registry, so a proposal carrying an
unregistered kind is accepted by governance and refused, fail-closed, when the
executor dispatches it.

**Q3 — the retention ledger's location.** §C7.4 routes writes through RFC-0983's
authorized write, which fixes the authority. It does not fix where the ledger
lives: in the identity's storage, beside it, or in a chain-level store. The
policy's contract does not depend on the answer, and the answer is a deployment
choice this RFC does not make.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.7.1   | 2026-12-18 | **The mission paths are updated after archival.** The references to the landed retention-anchor and mission-descriptor missions point at `missions/archived/completed/` because those missions closed; no requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.7.0   | 2026-12-18 | (Current) **Future Work is closed to None.** The four registered items are recorded as resolved or landed: the RFC-0858 family-table scope (RFC-0858 v1.113.0, RFC-0853 v1.7.0, RFC-0979 Q1), the RFC-0855 `mission_hash` amendment (RFC-0855 v1.3.0), the second chain namespace (RFC-0010 v1.8, §C1.4.1) and cross-chain params migration (§C1.4.2). No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.6.0   | 2026-12-18 | **Cross-chain params migration is settled as an amendment to the destination chain.** §C1.4.2 states that RFC-0985 defines no migration payload, write path or source-chain authority: moving values from one chain to another is an ordinary amendment to the destination chain through §C2 and §C5, inheriting the destination's genesis-fixed authority and governance model, destination-bound proposal and proof context, epoch boundary, pending-amendment conflict rules, `UnconfiguredChain` for a destination with no genesis record, and per-chain isolation. The §Future Work item is resolved. No existing write path changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.5.0   | 2026-12-18 | **A second chain namespace is allocated and the per-chain isolation rule is stated.** RFC-0010 v1.8 allocates `cipherocto-testnet` as the second RFC-allocated namespace alongside `cipherocto-mainnet`, with its pinned tag and `Rfc` classification, fixing only the literal and tag and not a genesis value or authority DID. §C1.4.1 states that a chain's configuration is its own: genesis, active params, pending amendments and `retention_scope_policy` are keyed by `ChainId`; a document write resolves only its chain's active params (a scope mapped only on another chain is refused `ScopeNotMapped`); an amendment naming one chain cannot amend another (`ChainMismatch`, `ProofRejected`); and genesis is one-shot per chain. The §Motivation current-status sentence and the §Future Work item are updated.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.4.1   | 2026-12-18 | **The RFC-0858 family-table scope question is recorded as resolved.** RFC-0858 v1.113.0 and RFC-0853 v1.7.0 settle the table as RFC-0858's own labelled derivations; RFC-0979 Q1 records the decision and the re-run census of 20 resolved labels (13 outside, 7 inside), with no row required for the thirteen. The `ocrypt:nonce:v1` prohibition is scoped to ORR. Future Work, the Dependencies rows and the Related RFCs rows are updated. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 0.4.0   | 2026-12-18 | **The clarifying amendment decides the carrier's unallocated inputs.** §C7.4 allocates the `SignedEpochRecord` signature preimage and its `RETENTION_RECORD_SIGNATURE_DOMAIN` (40 bytes), and §C7.1.2's domain table adds it. §C2.4 pins the `PayloadKind::CHAIN_PARAMS` proposal body as the canonical `ChainParams` DCS encoding and allocates `ChainConfigError::InvalidPayloadBody { kind }` for a body that does not decode canonically. §C2.5 withdraws `ChainConfigError::ProofChainMismatch`: a proof bound to another chain is `ProofRejected` because the current `IdentityProof` carries no context digest. §C5.5 states that the applier and executor take request-scoped authority and a frozen snapshot at construction and that the executor holds no authority of its own. §C3.1.2 fixes the boundary epoch at `ChainGenesis::genesis_epoch` when no `EpochSource` is injected. Q1 and Q2 are resolved: the document selection is the policy in force under `DocumentNamed` while a mission's field is a floor-checked declaration, and an unregistered payload kind is refused at execution time with `UnknownPayloadKind`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3.9   | 2026-12-18 | **The RFC-0855 amendment wording is corrected to the landed state.** The Dependencies table, §C6.3 and the Related RFCs table now state that RFC-0855 v1.3.0 added `retention_policy` to `MissionDescriptor` and widened `mission_hash` over the descriptor settings, instead of describing the widening as pending in §Future Work. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3.8   | 2026-12-18 | **TV-0985-1's digest is pinned and the anchor mission's choices are recorded.** The proposal-identity digest is `e232b222a555b4cca93b5321034b23c4b95e632f06ea45178604c98de802d260`, computed with an independent DCS encoder that reproduces the §C4.1.3 preimage byte for byte. §C7.1.1 records the witness set the anchor mission chose — the chain's governance authority fixed at genesis, its key read from the registry's DID document, never the ledger holder — the cadence (at most one anchor per identity per chain epoch, `head_epoch` at or below the current epoch, computed over the full written prefix) and the storage (beside the ledger in migrations `v025` and `v026`, with pruning marked rather than deleted). §C7.5 states that the witness-signed path has landed and that a deployment publishing no anchor retains both gaps. §C6.3, §Future Work and the Implicit Assumptions Audit record the RFC-0855 descriptor and `mission_hash` amendment landed in RFC-0855 v1.3.0, and §Rationale keeps the outstanding-digest history in past tense.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.3.7   | 2026-12-17 | **The two mission paths this RFC names moved to `missions/claimed/`.** The RFC-0855 descriptor amendment mission and the retention-anchor mission were claimed by the maintainer on 2026-12-17, so the live references at §C6.3, §C7.1.1, §C7.5 and the Implicit Assumptions Audit name their claimed paths. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.6   | 2026-12-17 | **The two mission carriers this RFC names are filed.** The RFC-0855 descriptor amendment (`missions/open/0855-mission-descriptor-carries-a-retention-policy.md`) and the retention-anchor mission (`missions/open/0985-the-retention-anchor.md`) that §C6.3, §C7.1.1 and §C7.5 name now exist as of 2026-12-17, and the text that called them not yet filed now reads filed. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.5   | 2026-12-16 | **Round-2 review findings are closed.** §C9.2 now names `RetentionSelectionError::ExtensionPolicyNotSelectable { policy }` as the refusal for a document whose selection resolves to an extension id under `DocumentNamed` or `ScopeMapped`, whether or not a stored predecessor exists; the extension refusal no longer names a variant whose `from` and strengths need a predecessor, and the §Error Handling and §Adversarial Review rows follow. `RETENTION_ANCHOR_DOMAIN`'s table length is corrected from 31 to 30 bytes, matching the literal and the other domain rows. §C1.2 says `ChainParams::validate` reads only the receiver `self` and the `ParamsValidationContext`, which is what its table evaluates. Status line and frontmatter name this revision.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.3.4   | 2026-12-16 | **Round-1 review findings are closed.** `ChainParams`' DCS field-id table pins the missing `retention_scope_policy` at field `3`, renumbers the rest and specifies the map's DVEC-of-entries encoding, the `ScopeId` key table and its ascending key order, so the amendment-context preimage has one byte form. `BindingRegime`'s §C1 declaration carries `#[repr(u8)]` with the 1-based discriminants RFC-0984 allocates, and §C4.1.3 attributes the tags to RFC-0984 instead of claiming a second allocation. `ChainParams::validate` takes a declared `ParamsValidationContext` carrying the genesis epoch, the authority to check against and an `EpochRetentionPolicySnapshot`, so the §C1.2 rows are evaluable and the unevaluable `RegimePolicyMismatch` refusal is removed. §C1.3's chain floor is given its enforcement points, inputs and `BelowChainFloor` refusal, on every write including a first write. §C5 adds the `UnknownPayloadKind` variant Q2 names, and §C5.4 orders the applier call before the `Approved → Executed` transition so §C2.2.1's precondition is reachable. `RetentionAnchor`'s `witness_signature` is pinned to five fields with a field-id table and `RETENTION_ANCHOR_DOMAIN`, and §C9.2 scopes the extension refusal to every document choice under the regimes that make one, with the configuration refusal stated consistently. Status line and frontmatter name this revision.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3.3   | 2026-12-11 | **The carrier names the RFC-0010 canonical DID form, and the two forms are told apart by the field they appear in.** §C7's record field, §C7.1's identity-string sentence and §C7.1.1's anchor field each named RFC-0009's DID form, which RFC-0137 replaces with a citation of RFC-0010 §`mint` once a human promotes it; they now name the RFC-0010 canonical form itself, which RFC-0010 §`mint` defines and RFC-0873 elects as the tree's one identity form. §C7.1 gains the sentence that the two forms have the same shape and draw their lengths from the same range, so a DID read from a record cannot be told from the bytes or from the length which convention it follows, and the field names the convention rather than the shape; the range is cited where the section states it. RFC-0137 deletes RFC-0009's restatement of that payload and cites RFC-0010 §`mint` in its place when a human promotes the amendment, and the dependency table gains two rows, the one naming RFC-0010 and the one naming RFC-0137. The genesis constant is computed as `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs_string(identity))`, so its value is a function of the identity string and changes with the form, while the construction it is computed under and the field identifier the encoding gives the `identity` field do not change. The Status line and the frontmatter name this revision, and no other text in this RFC changes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3.2   | 2026-12-11 | **The chain's own policy must be a canonical id, and the mission-side unknown-strength row is scoped.** §C9.2.1 said a chain whose `retention_policy` is amended to an extension id must not be refused for the extension-id downgrade reason, but nothing said whether the amendment itself lands: §C1.2's validation table had no row for a chain policy that is not a canonical id, and its floor comparison is unevaluable against an extension id, so two implementations could land different outcomes on the same params. §C1.2 now refuses it with `ChainPolicyNotCanonical`, which is the rule RFC-0984 §R5 says belongs at `ChainParams` validation rather than at a per-write comparison, and it refuses only the extension-id case: a transition between two canonical ids stays a governance act that §C7.6 sanctions. §C6.1's unknown-strength row is now scoped to `DocumentNamed` and `ScopeMapped`, because under `ChainFixed` a mission restates the chain's policy, which §C1.2 requires to be canonical, and a `ChainFixed` mission naming an extension id is a mismatch refused by §C6.4.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.3.1   | 2026-12-11 | **§C9.2's refusal is scoped to the regimes where a document chooses its own policy.** The v0.3.0 text refused a move to an extension id with `RetentionDowngrade` whatever the regime, while RFC-0984 §R5's per-regime table states that under `ChainFixed` the floor is vacuous by construction and that no party raises it. A chain whose `retention_policy` is amended to an extension id was therefore refused for a reason RFC-0984 §R5 says cannot exist, and §C7.6 sanctions that transition. §C9.2 now applies under `DocumentNamed` and `ScopeMapped`, §C9.2.1 states the `ChainFixed` case, and §Error Handling's row is scoped to match. The §Implicit Assumptions Audit's extension-policy row carried the same unconditional statement and now carries the regimes too.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.0   | 2026-12-11 | **The scope-to-policy mapping is chain configuration, with a carrier, an authority and one epoch.** RFC-0984's floor applies under `ScopeMapped`: the document names a scope, and the floor compares the policies the two scopes resolve to. A rule whose enforcement point does not exist is a gap the RFC must close, not one it may defer (`docs/BLUEPRINT.md` §When a requirement has no carrier), and RFC-0984's earlier deferral to an unfiled mission is withdrawn. `ChainParams` gains `retention_scope_policy`, a map from an identity's scope (§C10.2) to the policy that scope carries. The carrier is the chain's configuration because it supplies the authority and the epoch binding from machinery that already exists: the mapping is published by governance through the amendment path, and both sides of any comparison resolve against one read of the active params at the current epoch, so they cannot disagree. A scope absent from the mapping resolves to nothing and the write is refused, because a missing mapping is not a weaker policy and not a default. `ChainParams::validate` refuses a scope key that is not an `IDENTITY` scope and a mapped policy id outside its allocated band. The mapping is chain-wide, so it grows with the identities that use `ScopeMapped`; that cost is stated rather than left implicit.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.2.9   | 2026-12-11 | **§Lifecycle no longer restates `Truncated` in unevaluable words.** The v0.2.8 table row gave the condition as a break at a presented record other than the earliest presented record, but the paragraph beneath it restated the same condition as "a break that is not at the pruned end". A verifier holding a presented ledger and an anchor has no input saying which end was pruned, so two implementations classify a ledger with a proof for its earliest record differently. The paragraph now restates the table's condition and records why the earlier wording was withdrawn.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.2.8   | 2026-12-11 | **Three review findings on the v0.2.6 and v0.2.7 fixes are closed.** §Lifecycle's paragraph beneath the retention-ledger table still carried the unconditional MUST refusing a chain whose earliest presented record links to a predecessor the verifier cannot supply, which refuses the exact pruned shape §C7.1.1's new rule accepts with an inclusion proof — two normative statements, opposite outcomes, same input. The paragraph now carries the proof exception and names the anchor as what supplies the missing prefix. The `Truncated` row's second clause named "the anchor's proven prefix", an object no construction defines and which §C7.1.2 explicitly withdraws, so the condition was not evaluable. It is now a break at a presented record other than the earliest presented one, which is what §C7.1.1's second MUST enforces. §C5.2's withdrawal of the closed-voting-window precondition no longer claims the window "has closed by construction": `crates/octo-governance-core/src/proposal.rs:34` documents `Voting` to `Approved` with no window condition while the variant doc at `:53` says "Voting closed", so the source disagrees with itself and the withdrawal rests on the wall-clock argument alone.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.2.7   | 2026-12-11 | **The anchor commits to the full written prefix, so a pruned ledger verifies and a truncated one does not.** §C7.1.1's rule required the presented ledger's recomputed root to equal the anchor's and its `record_count` to be at least the anchor's, which refused every legitimately pruned ledger — while §Lifecycle makes pruning the normal exit of the `Chained` state and §Economic Analysis says the ledger holds one record per epoch it retains. `record_count` and `root` are now defined over every record ever written for that identity, so pruning never changes the anchor. A verifier refuses unless the presented head matches `head_epoch` and `head_record_hash`, and accepts a ledger holding fewer records only when a §C7.1.2 `ConsistencyProof` shows a presented record is included in the anchor's `root` at its original index — which is the anchor-root use `ConsistencyProof` previously lacked. Truncation removes from the newest end and fails the head check; a prune removes from the oldest end and leaves the head intact. §Lifecycle gains a `Pruned` state and `Truncated` is narrowed to the condition the anchor actually detects. `head_record_hash` is restated as the §C7.1 link hash of the record at `head_epoch`, and `identity` is named as RFC-0009's DID form.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.2.6   | 2026-12-11 | **The predecessor rule is stated once, and the wall-clock precondition is withdrawn.** Determinism 5 said `previous` is the hash of the record at the immediately preceding epoch while §C7.1 said ledger index `i-1`; the two name different records whenever an identity's retained epochs are non-contiguous, and the literal Determinism-5 reading made a mid-chain record carry the genesis constant. Both now state one rule: the predecessor is the retained record with the greatest `epoch` strictly less than this record's `epoch`, and the genesis constant is used only when the identity holds no retained record with a lower epoch. Separately, §C5.2's `execute` no longer requires a closed voting window: a proposal reaches `Approved` only by leaving `Voting`, so the window has closed by construction, and the separate check invited an executor to compare `voting_closes_at_millis` against its own wall clock, which would let two executors holding identical state at the same epoch reach different outcomes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.2.5   | 2026-12-11 | **The genesis constant's preimage is pinned to a byte form.** The v0.2.4 fix pinned the non-genesis link and left the genesis branch — the other half of the same field — as `RETENTION_CHAIN_DOMAIN ‖ identity`, where `identity` is a `String` field whose DCS encoding is length-prefixed everywhere else in the document. Raw UTF-8 bytes and the RFC-0126 §String encoding were therefore both readable and produce different 32-byte genesis links, so two implementations computed different `previous` values for an identity's first record and the chain did not verify across them. §C7.1 now states `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs_string(identity))`, defines `dcs_string` as `u32_be(utf8_bytes.len()) ‖ utf8_bytes` with the prefix counting bytes rather than characters, names it as the encoding §C7.1.2's field-id table gives field id `1`, and forbids hashing the bare UTF-8 bytes or appending a separator, a suffix or any further field. Three independent review lenses converged on this defect; it is the same class as the v0.2.4 finding, on the branch v0.2.4 did not reach.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.2.4   | 2026-12-11 | **The retention chain's linkage hash is specified.** `EpochRetentionRecord.previous` was documented only as "the hash of the predecessor record", and the only constructions the document pinned were the §C7.1.2 leaf and node — so two implementations computed different `previous` values for the same record set and the chain did not verify across them. `RETENTION_CHAIN_DOMAIN` is now declared in §C7.1.2's domain table as `cipherocto/retention-chain/v1`, 29 bytes, alongside the leaf and node domains. §C7.1 states the non-genesis construction `previous_i = BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖ dcs(EpochRetentionRecord_{i-1}))` over the predecessor's whole DCS encoding, and forbids substituting the §C7.1.2 leaf hash or any other digest, so a link and a leaf are domain-separated and neither can stand in for the other. The struct's field doc comment and Determinism 5 are restated against that construction.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.2.3   | 2026-12-11 | **Round-2 fix pass: fifteen Substantive findings.** §C4.1.3's `DecisionType` tag mapping is corrected from 0-based to the landed 1-based discriminants `1..=7` (`crates/octo-governance-core/src/proposal.rs:77-89`), which the source's own doc comment gets wrong. `emergency_authority` joins `ProposalIdentityInput` and the proposal's snapshot, §C4.1.2's claim about what `is_quorum_met` and `is_approval_met` consume is corrected to match source (one field each), and §C5.2 now names the snapshot — not the policy in force — as the threshold source. §C4.1.3 pins a per-field DCS encoding table for all ten identity fields against RFC-0126's new `u16`/`u32`/`u64` primitives, plus field-id tables for `ProposalPayload`, `ChainParams`, `MissionBounds` and the §C2.2 amendment-context struct. `ConsistencyProof`'s leaf and node constructions are specified precisely, `node_domain`'s role is pinned as a prefix, `second` is removed, and the struct's prefix-rewriting claim is restated as single-leaf inclusion. `ChainFixedPolicyMismatch { chain, mission }` is declared in `MissionConfigError`, `validate_against` is widened to take the regime, the chain's policy, the chain and the mission, and Determinism 4 names the widened inputs. The duplicated `**C7.1**` subsection is deleted. TV-0985-1 corrects the domain length to 36 bytes and supplies all ten inputs. Determinism 1 names the retention-policy registry snapshot and the authority's DID document. §C7.1.1 and §C7.5 each name the surface that closes them — `RetentionAnchor` — and the mission that lands it. The epoch is restated as monotone only up to a declared reorg depth, with the fence as the enforcement point and §C3.1.1 as the boundary rule. §C6.3 names the RFC-0855 §2.2 amendment and its mission rather than leaving `retention_policy` without a carrier. §C2.2.2 names the terminal `ProposalState::Executed` as the replay protection and withdraws the pruned-pending-entry claim. The Summary's convergence claim is corrected to six surveyed, four independent, and two audit rows are restated as unenforced with their residuals named.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.2.2   | 2026-12-11 | **The claim sweep is completed across the corpus.** §C4's payload-kind band now matches the sources it cites: canonical `0x0001..=0x0004` allocated by RFC, reserved `0x0005..=0x00FF`, extension `0x0100..=0xFFFF`, which is what `octo-scope`'s `is_canonical` and RFC-0984 §R1 both state and what this RFC's own §C10.3 already said four sections later. The rejected-alternatives entry for a default regime now carries the divergence argument instead of the withdrawn precedent overclaim. The three `SCREAMING_SNAKE` regime spellings are normalised to this RFC's own enum variants, `ChainFixed`, `DocumentNamed` and `ScopeMapped`, matching RFC-0984 §Selection.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.2.1   | 2026-12-11 | **The 2-Cycle tag's mission-side blocker is corrected.** The tag said no promotion mission can exist because both RFCs are Draft and BLUEPRINT admitted a mission to `missions/open/` only against an Accepted RFC. BLUEPRINT §What requires an RFC, and what does not removes that blocker: a promotion mission creates no normative surface, so it is RFC-free and declares `normative_surface: none`. The gate's item 2 requires such a mission while both RFCs are still Draft, so the old rule made the gate unsatisfiable by construction. What remains is the outstanding action of filing the mission, not a rule that forbids it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.2.0   | 2026-12-11 | **Round-1 fix pass: nine MEDIUM Substantive findings, four conformance findings and the missing Meta sections.** §C3.2's fold is withdrawn — it named two orderings ("acceptance order" and "the later replacement wins") and no field recorded arrival, and `AmendmentConflict` had three different meanings in three places. A pending entry is now keyed by `applies_at_epoch` with at most one entry per epoch and a two-entry bound, the list order is total and tie-free, and §C3.2.4 states the prune rule. Determinism 1 now lists every input `amend_params` reads — the stored proposal, the active params and the pending list were all missing — and a sixth rule states that reading is a function of the epoch and not of arrival. §C11.3 was a gate that cannot fail: `retention_regime` is non-optional and `BindingRegime` has no unset variant, so a genesis omitting a regime is unrepresentable. The genesis-agreement assumption is no longer graded "enforced by construction" — `ChainId` keys document rows, no params store exists, and the trait's default `register_in_chain` ignores its `_chain_id`. §C7.1 no longer claims the genesis constant distinguishes a mid-history start from a dropped first record: it is a function of the identity alone, so truncation is undetectable and §C7.1.1 declares it. `ConsistencyProof` carries a root, a leaf, position bits and a node domain, and §C7.1.2 requires a verifier to recompute rather than trust. §C1.5 makes `AmendmentAuthority::governance_model` the authoritative model, requires `ChainParams` to restate it, and §C1.5.1 makes it unamendable so a majority cannot replace the model constraining it. §C1.6 corrects `epoch_length_ms`: `ChainEpochSource` divides the finalized height by `blocks_per_epoch` and never reads a clock, so `blocks_per_epoch` is the parameter that produces the index and `epoch_length_ms` is a rendering hint with no consistency check specified because none is computable. §C6.4 reconciles the mandatory `MissionParams.retention_policy` with `ChainFixed` — a mission restates the chain's policy and a mismatch is refused. §C9.1 no longer claims the registry records a strength; the required `strength()` method is the declaration. The Dependencies table is corrected: `IdentityProof` and `ProofPurpose` are RFC-0976's and not RFC-0975's, `request_context` is owned by no Accepted RFC at all, RFC-0853's `ocrypt:identity:v1` is in §Test Vectors and not §3, and RFC-0126, RFC-0009 and RFC-0855p-b are declared. §C11.1's "every surveyed precedent refuses rather than defaults" is withdrawn — the survey records Cosmos shipping `DefaultGenesis`. §C10.3 records that `ScopeKind::IDENTITY` has landed rather than describing it as future work. Added: the Role/Authority Coverage Table, role transitions, §RFC-0008 Execution Class Mapping, §Lifecycle Requirements, §Performance Targets with unmeasured metrics as `null`, §Adversarial Review, three 5-question adversary decisions, a Requires/Optional split and §Promotion Path claiming the RFC-0984 cycle exemption. |
| 0.1.0   | 2026-12-11 | Initial draft. Specifies the params carrier and genesis binding, the authority-checked amendment write, the pending/active pair with an epoch boundary, the payload-carrying proposal with a derived identity, the executor, the mission narrowing rule, the chained retention record with a consistency proof, the epoch unit of `revoked_at`, the extension-strength rule, the identity scope kind, and the unconfigured-chain refusal. Answers RFC-0984's Q1 to Q5 and RFC-0979's Q2.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

## 2-Cycle Atomic Promotion Tag

Per BLUEPRINT.md §Mission Lifecycle §2-Cycle Atomic Promotion gate:

- **Sibling:** RFC-0984
- **Reviewer board:** the adversarial-review lens set this RFC is reviewed under (substantive, conformance, and the RFC-0984 / RFC-0979 / RFC-0983 lenses)
- **Pairing invariant:** RFC-0984's §Selection needs this RFC's `ChainGenesis` to bind a regime to a chain, and this RFC needs RFC-0984's `BindingRegime` set, its `EpochRetentionPolicyId` namespace and its `RetentionStrength`. Neither is implementable or verifiable alone. The overlap is two type names — `BindingRegime` and `RetentionStrength` — which RFC-0984 allocates and this RFC consumes.
- **Atomic promotion gate:** both RFCs transition Draft → Accepted in the same review cycle, or both remain Draft. Asymmetry is an explicit process defect.

**The exemption is claimed, and its ground.** BLUEPRINT's acyclic-dependency
condition cannot be met by ordering these two, because the cycle is not an
accident of drafting — the regime RFC-0984 selects and the genesis that binds it
are two halves of one decision, split across two documents for scope rather than
for layering. Nothing outside these two sits inside the loop, so promoting them
together closes the cycle rather than moving it.

**The mission-side gate is now satisfiable, and the mission does not exist yet.**
BLUEPRINT requires a single mission whose `depends_on:` lists both RFC numbers
and which carries a `pair: 2-Cycle Atomic Promotion` metadata block. **No such
mission exists.**

An earlier revision of this section said the reason was structural: both RFCs
are Draft, and BLUEPRINT admitted a mission to `missions/open/` only against an
Accepted RFC, so the mission could not be created. **That blocker has been
removed.** BLUEPRINT §What requires an RFC, and what does not now splits missions
by whether they create normative surface, and a promotion mission creates none —
it moves two documents between lifecycle states and changes no wire shape,
derivation label, boundary type or security requirement. The gate's own item 2
requires exactly such a mission while both RFCs are still Draft, so under the
old rule the gate was unsatisfiable by construction; under the current rule the
mission is RFC-free and declares `normative_surface: none`.

**What remains is the mission, not a rule.** It must be created with
`depends_on:` listing RFC-0984 and RFC-0985, a `pair: 2-Cycle Atomic Promotion`
metadata block, and a `## Status` header of `Claimed (awaiting 2-Cycle review)`.
This RFC does not create it: a mission is filed against the pair, and filing one
is the maintainer's step. The tag is a declaration with no mission owning it, and
that is now an outstanding action rather than a rule that forbids it.

**`ScopeKind::IDENTITY` (§C10) has already landed** and depends on neither RFC,
so it is outside the gate.

## Related RFCs

| RFC      | Relationship                                                                                                                                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0853 | §1.1's primitive. §Test Vector 1: Identity Derivation owns the `ocrypt:identity:v1` domain, not §3. §10's exhaustiveness clause is scoped to RFC-0858's own labelled derivations as amendments v1.7.0 and RFC-0858 v1.113.0 state. |
| RFC-0855 | `MissionDescriptor` is the mission carrier; `mission_hash` covers the descriptor settings including the `retention_policy` added in RFC-0855 v1.3.0 (§C6.3, §Future Work).                                                         |
| RFC-0858 | §4.1's salt rule, and the family table whose scope RFC-0979's Q1 settles as RFC-0858's own labelled derivations.                                                                                                                   |
| RFC-0975 | `resolve_actor` — the proof verification every privileged write here reuses.                                                                                                                                                       |
| RFC-0976 | `IdentityProof` and `ProofPurpose`.                                                                                                                                                                                                |
| RFC-0978 | The apply contract that makes a non-agreed configuration a divergence.                                                                                                                                                             |
| RFC-0979 | The derivation whose admissibility RFC-0979's Q1 settles, and whose Q2 this RFC answers.                                                                                                                                           |
| RFC-0983 | The authorized write this RFC's ledger records go through, and `request_context`, which no Accepted RFC owns.                                                                                                                      |
| RFC-0984 | The seam this RFC binds at genesis and records against; its Q1 to Q5 are answered here.                                                                                                                                            |
