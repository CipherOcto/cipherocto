---
title: "RFC-0984: The Epoch Retention Policy Seam"
status: Draft
version: 0.3.2
created: 2026-12-10
updated: 2026-12-11
authors:
  - CipherOcto Core Team
related:
  - RFC-0985 (Networking): The Configuration Carrier
  - RFC-0983 (Networking): Authorized Writes to a DID Document
  - RFC-0979 (Networking): Operational Key Derivation From a Root Identity Key
  - RFC-0978 (Networking): The Replicated Apply Contract
  - RFC-0976 (Networking): Derived Identity and the Gate
---

# RFC-0984: The Epoch Retention Policy Seam

## Status

Draft (2026-12-11), v0.3.2.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

Specify a **policy seam** for how an identity's retired key epochs are retained,
so that the choice is an allocation rather than a central decision.

RFC-0983 states that reuse of an evicted epoch is not detectable at the write
boundary, and correctly declines to write a MUST the boundary cannot check. It
then leaves the retention question open. This RFC does not answer it with a
mechanism. **It specifies the seam that lets a deployment answer it**, because
the answer is genuinely multi-way: four retention media and three outcomes each
serve a real set of use cases, and picking one would make the library unsuitable
for the others.

The seam follows the shape the tree already uses — a frozen id, an open
registry, built-in behaviours to start with, and capability declarations the
registry enforces. It adds one rule the tree has not stated before: **a
behaviour that can refuse an agreed write must be evaluable from agreed state
alone**, because two readers that select differently hold different state and
RFC-0978 classes an unrecoverable divergence as HIGH.

## Dependencies

**Requires:**

- RFC-0985 — the configuration carrier. Its `ChainGenesis` is what binds a regime
  to a chain; without it §Selection is a rule with no input.
- RFC-0983 — the write path whose epoch rules this seam parametrizes.
- RFC-0979 — the epoch discipline whose satisfiability depends on retention.
- RFC-0978 — the replicated apply contract that constrains what a refusing
  policy may be.

**Optional:**

- RFC-0976 — Rule G7's mark-keep-report posture, which one built-in policy
  adopts.

## Design Goals

| Goal | Target                                                                              | Metric                                                                                                      |
| ---- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| G1   | No retention mechanism is a central decision                                        | A third party ships a policy without editing a core crate                                                   |
| G2   | A policy that can refuse an agreed write is evaluable from agreed state alone       | The registry refuses to register one that is not                                                            |
| G3   | The selection of a policy cannot make two readers of one chain hold different state | Every regime binds through the chain                                                                        |
| G4   | A policy cannot claim more than it delivers                                         | `does_not_protect_against` is a required declaration                                                        |
| G5   | An unconfigured chain refuses rather than guessing                                  | No regime is bound by this RFC; a chain whose genesis omits one refuses with RFC-0985's `UnconfiguredChain` |

## Motivation

### The space is multi-way, and each way serves someone

RFC-0983's §W7 enumerates what a write boundary can enforce and names **E4** —
reuse of an epoch the stored document no longer holds — as unenforceable. What
E4 needs is a record that outlives the method set. There is more than one.

**Axis 1 — where epoch history lives**

| Medium                   | Survives eviction | Survives storage reset | Cost                                                          |
| ------------------------ | ----------------- | ---------------------- | ------------------------------------------------------------- |
| Method set only          | no                | no                     | zero; today's behaviour                                       |
| Document high-water mark | yes               | no                     | one field, in the signed body                                 |
| Append-only epoch ledger | yes               | yes                    | a second persistence surface, and a second authority question |
| Holder-supplied history  | yes               | yes                    | holder burden; a verifier must trust the chain                |

**Axis 2 — what happens when reuse is detected**

| Outcome                      | Use case it serves                                                                                                                      |
| ---------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| Refuse the write             | A high-assurance identity: a reused epoch is never admitted                                                                             |
| Admit, mark, keep and report | Migration and recovery: an identity must not be bricked by lost history. RFC-0976 Rule G7's posture for an unverifiable stored identity |
| Admit, declaring the gap     | An honest low-cost policy: the `ZkSupport::None` precedent, which states a limit rather than hiding it                                  |

**Axis 3 — retention depth**: the method bound, a policy-chosen depth, or
unbounded.

Every cell is defensible. A resource-constrained node wants the method set and a
declaring policy. A regulated deployment wants an append-only ledger and a
refusal. A migration path wants mark-and-report so a lost history cannot brick an
identity. **A library that picks one cell is unsuitable for the other three**,
which is what §Toolbox not a single design in `docs/architecture/design-principles.md`
forbids.

### The tree already has the seam, in three places

| Where                                    | Shape                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `octo-scope::ScopeKind`                  | `u16` newtype; canonical `0x0001..=0x0004`, reserved `0x0005..=0x00FF`, extension `0x0100..=0xFFFF`; `is_canonical` / `is_extension` / `is_reserved`. The canonical band's upper bound is `0x0004` because RFC-0985 §C10 allocated `IDENTITY` there; an earlier revision of this table still read `0x0001..=0x0003` with `0x0004..=0x00FF` reserved, which stopped being true when that allocation landed |
| `octo-ident::AlgorithmRegistry`          | UUIDv5 typed discriminator + `trait SignatureAlgorithm` + `RwLock<BTreeMap>`; a duplicate id is refused **even when byte-identical**                                                                                                                                                                                                                                                                      |
| `octo-coordinator-types::ElectionPolicy` | `GovernanceModelId(u16)` + `GovernanceRegistry`; _"The extension point. A third party implements this and registers it under an id in the extension namespace; no edit to this crate is required."_                                                                                                                                                                                                       |
| `octo-policy` kind traits                | six traits, each carrying `kind_uuid`, `policy_hash`, `body`, `execution_class`                                                                                                                                                                                                                                                                                                                           |

### And a counter-pattern, in two places

`octo-network::mon::membership::AdmissionPolicy` and
`octo-network::orr::cover_traffic::CoverPolicy` are central enums where a seam
belongs. Recorded here as the failure mode, not fixed here — they are other
surfaces' work.

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer).** Every actor
> that affects correctness, security, accountability or consensus is named here.

### Roles

1. **Policy author** — ships an `EpochRetentionPolicy` implementation. Stable
   identifier: an `EpochRetentionPolicyId`. May be the tree or a third party.
2. **Registry** — holds the policies a process can evaluate. Refuses a
   registration that violates §R4's declarations.
3. **Chain governance** — binds a chain to a binding regime. The fixed root; see
   §Selection.
4. **Identity holder** — under the document-named regime, names the policy its
   own document is governed by, within the regime's constraints.
5. **Storage boundary** — `DidRegistry::register_in_chain`, which resolves the
   policy and applies it; `register` delegates to it (RFC-0983 §W4.1). Stateless
   with justification: it evaluates, it does not decide policy.

### Authorities

| Action                      | Granting role    | Scope                        | Expiry             | Audit trail                            |
| --------------------------- | ---------------- | ---------------------------- | ------------------ | -------------------------------------- |
| Register a policy           | Policy author    | one id, one process          | permanent          | the registry's duplicate refusal       |
| Bind a chain to a regime    | Chain governance | one chain                    | governance-bounded | the chain's binding                    |
| Name a policy in a document | Identity holder  | own document, regime-bounded | per write          | the signed document, RFC-0983 §W1      |
| Refuse a write              | The policy       | one write                    | stateless          | `EpochRetentionError`, naming the rule |

### Role transitions

| Transition                | Trigger                                 | Deterministic? | Side effects                                 | Signing requirement            |
| ------------------------- | --------------------------------------- | -------------- | -------------------------------------------- | ------------------------------ |
| A policy is registered    | process startup                         | yes            | the registry gains one id                    | none                           |
| A chain binds a regime    | governance decision                     | yes            | every write in the chain resolves through it | governance's own, out of scope |
| A document names a policy | a write under the document-named regime | yes            | the policy id enters the signed body         | root key, per RFC-0983 §W1     |
| A policy refuses a write  | the admission input violates a rule     | yes            | the write does not land                      | none                           |

### Out-of-scope roles

- **Chain governance's own authority** — how a chain decides its regime is not
  this RFC's business. This RFC specifies the seam and the regimes, not the
  governance process that chooses between them.
- **A ledger's storage authority** — the append-only ledger policy needs a
  second persistence surface. This RFC specifies the policy's contract, not
  where the ledger lives.

### Role/Authority Coverage Table

| Role             | Identifier                       | Authority Scope             | Lifecycle                                           | Source/Ref                 |
| ---------------- | -------------------------------- | --------------------------- | --------------------------------------------------- | -------------------------- |
| Policy author    | `EpochRetentionPolicyId`         | ship one behaviour          | permanent; an id is never reassigned                | this RFC §R1               |
| Registry         | the process's registry           | none — it enforces          | stateless with justification: a validating function | this RFC §R4               |
| Chain governance | `ChainId`                        | bind one chain to a regime  | governance-bounded                                  | RFC-0010's chain namespace |
| Identity holder  | canonical DID from root key      | name a policy, own document | key-bound                                           | RFC-0976 B1, Rule G1       |
| Storage boundary | `DidRegistry::register_in_chain` | none — it evaluates         | stateless with justification: a validating function | RFC-0983 §W4               |

## Specification

### System Architecture

```mermaid
graph TB
    C[ChainId<br/>fixed root] -->|binds| R[Binding regime<br/>closed, RFC-allocated]
    R -->|ChainFixed| P1[Policy named by the chain]
    R -->|DocumentNamed| P2[Policy named in the document<br/>signed, monotone]
    R -->|ScopeMapped| P3[Scope named in the document<br/>governance maps it]
    P1 --> REG[EpochRetentionPolicyRegistry]
    P2 --> REG
    P3 --> REG
    REG -->|resolve by id| B[Storage boundary<br/>register_in_chain]
    B -->|admit| W[Write lands]
    B -->|refuse| F[Write refused]
```

The registry sits **below** the regime and **above** the boundary. The regime
decides which id is in force; the registry resolves it; the boundary applies it.
Nothing below the regime can change what the regime says.

### R1 — the id

```rust
/// Which retention policy is in force.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EpochRetentionPolicyId(pub u16);

impl EpochRetentionPolicyId {
    /// The method set alone. Nothing outlives an eviction.
    pub const METHOD_SET_ONLY: Self = Self(0x0001);
    /// A per-purpose high-water mark on the document.
    pub const DOCUMENT_HIGH_WATER: Self = Self(0x0002);
    /// An append-only ledger outside the document.
    pub const APPEND_ONLY_LEDGER: Self = Self(0x0003);
    /// Marks, keeps and reports; never refuses.
    pub const MARK_AND_REPORT: Self = Self(0x0004);

    /// First allocated extension slot.
    pub const FIRST_EXTENSION: u16 = 0x0100;
}
```

The band layout follows `octo-scope::ScopeKind`: canonical `0x0001..=0x0004`,
reserved `0x0005..=0x00FF`, extension `0x0100..=0xFFFF`. A new **canonical** id
is an RFC allocation. A new **extension** id is a third party's, and §R4
constrains what it may declare.

### R2 — the trait

```rust
pub trait EpochRetentionPolicy: Send + Sync {
    /// The id this policy answers to.
    fn id(&self) -> EpochRetentionPolicyId;

    /// How much reuse this policy can detect, as an explicit declaration.
    ///
    /// Required, and **not** derivable from `id()`. The ids are allocated in
    /// the order the policies were designed, which is not strength order:
    /// `MARK_AND_REPORT` (`0x0004`, `ReportsOnly`, never refuses) carries a
    /// higher id than `APPEND_ONLY_LEDGER` (`0x0003`, `Refuses`). An
    /// implementation that compared the derived `Ord` over the id would get
    /// RFC-0985's downgrade floor backwards for a shipped canonical policy.
    fn strength(&self) -> RetentionStrength;

    /// Decide whether this write may land, or refuse with a reason.
    ///
    /// A policy MUST refuse rather than silently admit a reused epoch, treat an
    /// absent record as an absent epoch, or saturate a counter.
    fn admit(
        &self,
        input: &EpochAdmissionInput<'_>,
    ) -> Result<EpochAdmission, EpochRetentionError>;

    /// What this policy can do to a write.
    fn enforcement(&self) -> EnforcementClass;

    /// What this policy does NOT protect against.
    ///
    /// A required declaration, not an optional note. A policy that cannot
    /// enumerate its own gaps is a policy whose guarantees are unknown.
    fn does_not_protect_against(&self) -> &'static [RetentionGap];
}

/// How much reuse a policy can detect.
///
/// The discriminants are in **increasing strength**, so the derived `Ord` is
/// the strength order and nothing else. This is the comparator RFC-0985's
/// §C1.2, §C6.1 and §C9 refusals use; before it was declared those three MUSTs
/// compared against an ordering no RFC stated.
///
/// An extension policy declares its own strength through this method, and
/// RFC-0985 §C9 holds that the declaration is **recorded and not honoured**:
/// the floor compares canonical strengths only, and moving to an extension id
/// is a downgrade whatever it claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RetentionStrength {
    /// Nothing outlives an eviction. A reused epoch is indistinguishable from a
    /// fresh one.
    Unretained = 0,
    /// A bound carried on the document that refuses a reuse it can see, and
    /// detects nothing once the bound itself is evicted.
    Marked = 1,
    /// A record outside the document, so a reuse is detectable for as long as
    /// the record survives.
    Ledgered = 2,
}
```

`EpochAdmissionInput` carries the stored document, the incoming document, and
the registry's own view. `EpochAdmission` is the outcome **of an admission** —
admitted, or admitted and marked. A refusal is not a variant of it: the trait's
signature returns `Result<EpochAdmission, EpochRetentionError>`, so a refusal
travels in `Err` and a policy that could refuse must have an error to carry.
Both types are declared here rather than described, because the signatures above
name them and a signature whose types are nowhere declared is not a
specification.

```rust
/// Everything a policy may read. A policy MUST NOT read anything else.
pub struct EpochAdmissionInput<'a> {
    /// The document currently stored, or `None` for a first write.
    pub stored: Option<&'a DidDocument>,
    /// The document the write would store.
    pub incoming: &'a DidDocument,
    /// The epochs the registry's own record already holds for this identity.
    pub retained_epochs: &'a [u64],
}

/// What a policy decided. A refusal is `Err`, never a variant of this.
pub enum EpochAdmission {
    /// The write may land, unchanged.
    Admitted,
    /// The write may land, and the record must carry the given mark.
    AdmittedWithMark {
        /// The mark to record against the write.
        mark: RetentionMark,
    },
}

/// A fact a `ReportsOnly` policy records without refusing the write.
pub struct RetentionMark {
    /// The epoch the mark is about.
    pub epoch: u64,
    /// Which gap the mark witnesses.
    pub gap: RetentionGap,
}

/// Why a policy refused. Each variant names the rule it enforces.
pub enum EpochRetentionError {
    /// The incoming document reuses an epoch the record holds.
    EpochReused { epoch: u64 },
    /// The incoming document evicts an epoch the policy must retain.
    EpochEvicted { epoch: u64 },
    /// The incoming document is below the policy's declared strength floor.
    StrengthBelowFloor,
    /// The policy cannot evaluate its input and refuses rather than guesses.
    Indeterminate { reason: &'static str },
}

pub enum EnforcementClass {
    /// This policy can refuse a write.
    Refuses,
    /// This policy never refuses; it marks, keeps and reports.
    ReportsOnly,
}

pub enum RetentionGap {
    /// Reuse of an epoch the retained record no longer holds.
    EvictedEpochReuse,
    /// Loss of the retained record itself — a storage reset.
    RecordLoss,
    /// A holder that under-declares its own epoch history.
    HolderMisreporting,
    /// A whole chain rewritten and re-signed from genesis. Added by RFC-0985
    /// §C7.5: chaining detects a rewrite of any earlier record, and does not
    /// detect a rewrite of every record.
    WholeChainRewrite,
}
```

### R3 — built-in policies, registered at construction

Four canonical policies ship in the tree as a **toolbox**. Shipping them is not
binding one: §Selection withdrew the default, and a chain with no genesis record
at all refuses with `UnconfiguredChain` rather than inheriting one of these. A
genesis that omits a regime is unrepresentable (RFC-0985 §C11.3), so there is no
such state to refuse.

| Id                    | Medium                             | Enforcement   | Strength             | Declared gaps                                                                          |
| --------------------- | ---------------------------------- | ------------- | -------------------- | -------------------------------------------------------------------------------------- |
| `METHOD_SET_ONLY`     | the method set                     | `ReportsOnly` | `Unretained`         | `EvictedEpochReuse`, `RecordLoss`                                                      |
| `DOCUMENT_HIGH_WATER` | a per-purpose mark on the document | `Refuses`     | `Marked`             | `RecordLoss`                                                                           |
| `APPEND_ONLY_LEDGER`  | a ledger outside the document      | `Refuses`     | `Ledgered`           | `HolderMisreporting`, if the ledger is holder-supplied                                 |
| `MARK_AND_REPORT`     | any of the above                   | `ReportsOnly` | the wrapped medium's | whatever the medium it wraps declares, plus `WholeChainRewrite` when it wraps a ledger |

`METHOD_SET_ONLY` is today's behaviour, declared honestly rather than left
implicit. `DOCUMENT_HIGH_WATER` is the option RFC-0983's author was tempted to
make the answer; it is one policy among four. `MARK_AND_REPORT` adopts
RFC-0976 Rule G7's posture and wraps a medium, so it is an outcome modifier
rather than a medium of its own — which is why its strength is **delegated**,
not its own value. A modifier cannot raise the strength of what it wraps, or
wrapping would be a free upgrade.

**`APPEND_ONLY_LEDGER` declares `WholeChainRewrite`.** RFC-0985 §C7.5 added
that variant, and §R2 makes `does_not_protect_against` a required declaration:
a canonical policy that omits a gap the substrate knows about is declaring a
guarantee it does not deliver. Chaining detects a rewrite of any earlier record
and does not detect a rewrite of every record, so a ledger that omitted this
gap would be claiming more than the chain provides.

### R4 — the registry enforces two declarations

```rust
pub struct EpochRetentionPolicyRegistry {
    inner: RwLock<BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>>,
}

impl EpochRetentionPolicyRegistry {
    /// Register a policy. Refuses the two declarations below.
    pub fn register(
        &self,
        policy: Arc<dyn EpochRetentionPolicy>,
    ) -> Result<(), RetentionRegistryError>;

    /// Resolve an id to its policy. `Err` for an id this registry does not hold.
    pub fn get(
        &self,
        id: EpochRetentionPolicyId,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionRegistryError>;

    /// Resolve the policy a document names, refusing a downgrade below the
    /// policy it replaces. `stored` is `None` for a first write.
    pub fn resolve_for_document(
        &self,
        stored: Option<&DidDocument>,
        incoming: &DidDocument,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError>;
}

/// Why registration or lookup refused. Each variant names the rule it enforces.
pub enum RetentionRegistryError {
    /// §R4 rule 1: two behaviours under one id is an ambiguity, not a redundancy.
    DuplicatePolicy { id: EpochRetentionPolicyId },
    /// §R4 rule 2: an extension-range id that can refuse an agreed write.
    ExtensionCannotRefuse { id: EpochRetentionPolicyId },
    /// The id is not registered. See the note in §Error Handling.
    UnknownPolicy { id: EpochRetentionPolicyId },
}

/// Why a document's policy selection refused.
pub enum RetentionSelectionError {
    /// The document names an id this registry does not hold.
    UnknownPolicy { id: EpochRetentionPolicyId },
    /// §R5: the incoming document names a policy of lower canonical strength
    /// than the one it replaces.
    RetentionDowngrade {
        from: EpochRetentionPolicyId,
        to: EpochRetentionPolicyId,
        from_strength: RetentionStrength,
        to_strength: RetentionStrength,
    },
}
```

Registration MUST refuse:

1. **A duplicate id**, even when the two policies are byte-identical. Two
   behaviours under one id is an ambiguity, not a redundancy. This mirrors
   `octo_ident::AlgorithmRegistry` and `GovernanceRegistry`.
2. **An extension-range id that declares `EnforcementClass::Refuses`.**

The second rule is the load-bearing one, and it is what makes this RFC more than
a registry. It encodes the constraint `docs/architecture/design-principles.md` states under §Toolbox, not a single design: a behaviour
that can refuse an agreed write must be evaluable from agreed state alone, and
an extension-range id is not — a reader that does not know it refuses a write
that a reader that does know it admits.

**Failing closed is right for a type and wrong for an admission decision.**
`docs/architecture/design-principles.md` §Extension over enumeration says old
code fails closed on an unknown discriminator, and that is the safe default for a
type. For an admission decision it is a divergence: the two readers now hold
different state.

A third party who needs a refusing policy gets it **allocated into the canonical
range by an RFC**, which is the same mechanism the tree already uses for
RFC-allocated discriminators. The extension range remains open for everything
that cannot cause divergence.

### Selection

**The selection of a policy is state, and state must be agreed.** RFC-0978's
Determinism Requirements: _"The apply is a pure function of (entry, the reader's
state, the table's schema)"_, and _"a reader that resolves it by arrival order
and a reader that resolves it by LSN hold different state, and both satisfy
every other rule in this document."_ Its severity table classes **an
unrecoverable divergence as HIGH**.

So a deployment-local policy choice is not a preference — it is a divergence
hazard. The options were surveyed rather than assumed:

| Option                       | Where the selection lives                  | Agreed?                     | Holder autonomy                | Downgrade risk |
| ---------------------------- | ------------------------------------------ | --------------------------- | ------------------------------ | -------------- |
| RFC-fixed                    | this RFC                                   | yes                         | none                           | none           |
| Node configuration           | each node                                  | **no**                      | none                           | none           |
| Chain namespace              | `ChainId`                                  | yes                         | none                           | none           |
| Scope binding                | `ScopeId` → policy                         | yes, if the scope is agreed | partial                        | none           |
| Holder-named in the document | a `DidDocument` field, signed              | yes                         | full                           | **yes**        |
| Holder-named, monotone       | the same, with a strength floor            | yes                         | full                           | mitigated      |
| Governance-mapped scope      | document names a scope; governance maps it | yes                         | chooses among governed options | none           |

Node configuration is excluded outright. The rest are legitimate and serve
different deployments, so this RFC does not pick one.

**The resolution that avoids both a single pick and an infinite regress: one
fixed root, parametrized below it.**

```text
ChainId                 → binding regime     (fixed root; every node in the chain agrees)
binding regime          → how a policy is chosen
EpochRetentionPolicyId  → the behaviour      (open registry, third-party extensible)
```

The root is the **chain**, because a chain is already the agreed namespace in
this substrate — `octo-ident`'s `register_in_chain` / `resolve_in_chain` exist,
and `ChainId` keys the shipped storage's **document rows**. That is an
implementation property, not a trait guarantee: the trait's **default**
`register_in_chain` ignores its `_chain_id` argument and forwards to `register`.
Nothing below the chain can change what the chain says, so the regress stops.

**The chain is the agreed namespace; it is not yet a configuration root.** An
earlier revision left that sentence standing alone, and it read as a readiness
claim: it is true that `ChainId` keys the registry's rows, and it is false that
anything binds a regime to a chain today. `RFC_CHAIN_NAMESPACES` holds one
namespace and carries no configuration. What binds a regime to a chain is
RFC-0985's `ChainGenesis`, which this RFC depends on and does not itself specify.
Without it, this section's selection is a rule with no input.

**The regimes are a closed, RFC-allocated set**, because a regime decides how
agreed state is read and must therefore be known to every reader:

| Regime          | Meaning                                                      |
| --------------- | ------------------------------------------------------------ |
| `ChainFixed`    | The chain names one policy. No per-document choice.          |
| `DocumentNamed` | The document names the policy. The id is in the signed body. |
| `ScopeMapped`   | The document names a scope; governance maps scope → policy.  |

A third party ships **policies**, not regimes. A new regime is an RFC amendment,
which is the same allocation discipline §R4 applies to refusing policies.

**One spelling, and it is this one.** An earlier revision spelled the set in
`SCREAMING_SNAKE`, while RFC-0985 declares the same set as a Rust enum whose
variants are `ChainFixed`, `DocumentNamed` and `ScopeMapped`. Two spellings of
one closed set is the parallel-abstraction defect RFC-0979's R4 exists to
prevent for purposes, so the set is spelled as the enum's variants in this RFC,
in RFC-0985, and in every cross-reference. A writer MUST NOT introduce a second
spelling.

**A default is not a pick, and an unconfigured chain has no default.** An
earlier revision bound an unconfigured chain to `ChainFixed` +
`DOCUMENT_HIGH_WATER` so that a deployment started with working behaviour. That
binding is withdrawn: RFC-0985 §C11 specifies that an unconfigured chain
**refuses** writes with `UnconfiguredChain`, and that genesis names the regime.
The built-in policies remain — shipping four of them is a toolbox — but binding
one to a chain is configuration, and configuration is bound at genesis. A
genesis that omits a regime is unrepresentable (RFC-0985 §C11.3); the state that
can occur is a chain with no `ChainGenesis` record at all, which is a
configuration error at the point where RFC-0985 says configuration belongs, not
a working deployment with a default.

### R5 — the document-named regime does not permit a downgrade

Under `DocumentNamed`, a write MUST NOT move a document to a policy of lower
declared strength than the one it replaces. Without this, a holder could publish
under `APPEND_ONLY_LEDGER`, then switch to `METHOD_SET_ONLY` and reuse an
evicted epoch undetectably — the silent failure RFC-0979's R3 names.

Strength is `RetentionStrength`, declared in §R2 and **required** of every
policy through `strength()`. A third party's extension policy declares its own
through the same method, so the claim is part of the trait rather than a side
table. RFC-0985 §C9 resolves what that claim is worth, and it is three rules
rather than one:

| Rule | What it says                                                                                                                                                                        |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C9.1 | An extension id has **no canonical strength**. The floor compares canonical strengths only.                                                                                         |
| C9.2 | Moving **to** an extension id from a canonical policy that declares `Refuses` is refused as a downgrade, whatever the extension declares. An unreviewed claim cannot raise a floor. |
| C9.3 | Moving **from** an extension id **to** a canonical one is always permitted. The floor constrains weakening, not strengthening.                                                      |

C9.3 is the rule an earlier revision of this section omitted, and its absence
made the floor asymmetric in the wrong direction: read without it, R5 appears to
refuse any change involving an extension id, which would strand a document that
once named one and could never recover to a canonical policy.

**The floor is over `RetentionStrength`, and only over it.** The comparison MUST
NOT use the derived `Ord` over `EpochRetentionPolicyId`, and MUST NOT treat
`EnforcementClass` as a strength: a `ReportsOnly` policy can sit on a `Ledgered`
medium (`MARK_AND_REPORT` wrapping a ledger), and `MARK_AND_REPORT`'s id
(`0x0004`) is higher than `APPEND_ONLY_LEDGER`'s (`0x0003`) while its delegated
strength is equal, never greater. Comparing ids would call that a downgrade in
one direction and an upgrade in the other, depending on which policy the document
started from.

**A modifier cannot raise a floor.** `MARK_AND_REPORT` delegates `strength()` to
the medium it wraps (§R3), so wrapping a `Marked` medium yields `Marked`, not
`Ledgered`. An implementation MUST NOT give a wrapper policy its own higher
strength, or wrapping becomes a free upgrade past a refusal the holder already
accepted.

### R6 — the interaction with RFC-0983's signed body

Under `DocumentNamed` and `ScopeMapped`, the named id or scope is a document
field, so it MUST be covered by RFC-0983's `document_body`. RFC-0983 states that
its document-level vector is outstanding and that its encoding covers every field
of the document; **this RFC adds a field to that list**, and RFC-0983's
outstanding vector grows accordingly. A field the body omits is a field an
attacker may alter without invalidating the proof.

Under `ChainFixed`, no field is added and RFC-0983's body is unchanged.

### Determinism Requirements

A policy's `admit` MUST be a pure function of its `EpochAdmissionInput`. No wall
clock, no randomness, no I/O beyond the input the boundary supplies. Two readers
with the same stored document, the same incoming document and the same resolved
policy MUST reach the same outcome.

A policy MUST NOT consult a clock. RFC-0975 records that a proof's validity is
bound to its context rather than to a clock, and a retention decision that read a
clock would make two readers disagree for reasons no entry explains.

### Error Handling

| Condition                              | Refusal                                                                                           | Fail-closed? |
| -------------------------------------- | ------------------------------------------------------------------------------------------------- | ------------ |
| duplicate id                           | `RetentionRegistryError::DuplicatePolicy`                                                         | yes          |
| extension-range id declaring `Refuses` | `RetentionRegistryError::ExtensionCannotRefuse`                                                   | yes          |
| id not registered                      | `RetentionRegistryError::UnknownPolicy`, or `RetentionSelectionError::UnknownPolicy` at selection | yes          |
| a rule violated by the admission input | the policy's own `EpochRetentionError`                                                            | yes          |
| a downgrade under `DocumentNamed`      | `RetentionSelectionError::RetentionDowngrade`                                                     | yes          |

**Two error surfaces, because there are two decisions.** Registration fails with
`RetentionRegistryError` and cannot be reached from a write. Selection fails with
`RetentionSelectionError` and is reached on every write under `DocumentNamed`
and `ScopeMapped`. An implementation MUST NOT collapse them into one type: a
caller that cannot tell a registration refusal from a selection refusal cannot
tell a misconfiguration from a rejected write.

`RetentionDowngrade` carries both ids **and both strengths**, so an operator
reading the refusal sees which policy was replaced and by what, rather than
having to resolve two ids to learn why.

`UnknownPolicy` deserves a note. It is the correct refusal and it is **still a
divergence** if another reader knows the id — which is why §R4 forbids an
extension policy from refusing. The refusal is right; the situation is avoided by
construction rather than handled.

## Implicit Assumptions Audit

| Assumption                                                          | Where Relied Upon | Blast Radius if False                                                                    | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------------------------------------- | ----------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Every node in a chain resolves the same regime                      | §Selection        | two readers hold different state; RFC-0978 classes it HIGH                               | **Not enforced by this RFC, and not enforced by the substrate today.** `ChainId` keys the registry's _rows_; nothing binds a _regime_ to a chain. The binding is RFC-0985's `ChainGenesis`, which this RFC depends on and does not specify, so until it lands §Selection is a rule with no input. When it lands, the property is a consequence of genesis being agreed, not of `ChainId` existing. A node that cannot resolve the regime refuses |
| Every node knows every canonical policy                             | §R4               | a canonical id unknown to one reader refuses a write another admits                      | **Structural**: canonical ids are RFC-allocated, so a reader that does not implement one is not conformant. Not detectable at runtime, and stated rather than hidden                                                                                                                                                                                                                                                                             |
| A third party's extension policy declares its gaps honestly         | §R2, §R5          | a policy claims strength it does not deliver                                             | **Partly mitigated**: `does_not_protect_against` is required, and a `Refuses` claim in the extension range is refused at registration. An honest-looking declaration is still a declaration. ACCEPTED RISK: the registry checks the declaration, not the behaviour                                                                                                                                                                               |
| The stored document a policy reads is the document that was written | §R2               | a backend that rewrites history defeats every policy at once                             | **Not mitigated, and stated.** This is RFC-0983 §W8's storage-integrity assumption, inherited                                                                                                                                                                                                                                                                                                                                                    |
| `ChainId` is a stable, agreed namespace                             | §Selection        | the fixed root moves, and every regime binding with it                                   | **Existing substrate for rows, not for regimes.** `octo-ident`'s chain namespacing is already the row key, which is what makes a chain a usable root. That a regime is _bound_ to a chain is RFC-0985's `ChainGenesis`, and this RFC adds no namespace concept of its own                                                                                                                                                                        |
| A chain's regime does not change silently                           | §Selection        | a history-bearing regime is replaced by one that forgets, and reuse becomes undetectable | **Answered by RFC-0985 §C7.6, and this RFC relies on it rather than specifying it.** A transition is a governance act recorded as an entry in the same chain; every record written before it is kept; what changes is what new writes must do. A chained record stays verifiable regardless of the policy in force when it was written                                                                                                           |

**Categories considered.** Operator trust — the policy author's declarations,
above. Platform trust — the storage backend, above. Time source — **none**; a
policy MUST NOT read a clock. Network partition — the chain's, out of scope.
Upgrade safety — a reader that does not implement a canonical policy is
non-conformant, above. Configuration — the chain's regime binding. Identity
stability — the root key is the identity and a rotated root is a different
identity, so a new document starts fresh. Resource availability — the retention
depth is a policy parameter, so a resource-constrained node can choose the
method set.

## Security Considerations

**Policy downgrade.** A holder under `DocumentNamed` could weaken its own
retention to make a reused epoch undetectable. §R5 forbids a downgrade below the
declared strength floor.

**An unknown policy is a divergence, not just a refusal.** Stated in §Error
Handling and closed by §R4's registration rule rather than handled at runtime.

**A policy that claims more than it delivers.** `does_not_protect_against` is
required, and the registry refuses a `Refuses` claim in the extension range. The
registry checks the declaration, not the behaviour; an honest-looking false
declaration passes.

**A regime transition can lose history.** Switching a chain from a
history-bearing regime to one that forgets would make prior reuse undetectable.
RFC-0985 §C7.6 answers it: the transition is a governance act recorded as an
entry in the same chain, records written before it are kept, and a chained record
stays verifiable under the policy in force when it was written. The residual is
that a chain whose **whole** history is rewritten defeats the ledger, which is
`RetentionGap::WholeChainRewrite` and not a transition question.

**A ledger is a second authority.** `APPEND_ONLY_LEDGER` needs a persistence
surface outside the document, and whoever writes it decides what it contains.
This RFC specifies the policy's contract, not who owns the ledger.

## Adversary Analysis

**Decision 1 — a refusing policy must carry a canonical id.**

1. _Who benefits from breaking it?_ A third party who wants a policy that refuses
   without an RFC review, and an attacker who wants two readers to disagree.
2. _What does it cost them?_ With the rule: an RFC allocation, which is public
   review. Without it: shipping a crate.
3. _What do they gain?_ A write one reader admits and another refuses — an
   unrecoverable divergence, which RFC-0978 classes HIGH.
4. _What is the defense, and its cost?_ The registry refuses the registration.
   The cost is that a third party cannot ship a refusing policy unilaterally.
5. _What is the residual?_ A third party ships a `ReportsOnly` policy that
   under-declares its gaps. Bounded by the required declaration, not eliminated.

**Decision 2 — the chain is the fixed root, and regimes are closed.**

1. _Who benefits from breaking it?_ A deployment that wants per-node policy
   without coordinating, and an attacker seeking divergence.
2. _What does it cost them?_ A governance act on the chain, or nothing at all if
   the root were parametrized.
3. _What do they gain?_ Two readers of one chain holding different state.
4. _What is the defense?_ The root is `ChainId`, already the registry's row key.
   The cost is that a new regime is an RFC amendment.
5. _What is the residual?_ A chain that changes regime does not lose history —
   RFC-0985 §C7.6 records the transition as an entry and keeps every earlier
   record. What remains is the case that regime cannot reach: a whole-chain
   rewrite from genesis, which is `RetentionGap::WholeChainRewrite`.

## Economic Analysis

None. No fee, stake, reward or penalty. The dual-stake model is not implicated.

## Compatibility

**The tree is pre-production.** No deployment, no stored DID, no epoch history
anywhere. This RFC specifies a clean break and no window: the seam is new, no
existing call site changes shape, and `EpochRetentionPolicyId` starts with no
persisted value to migrate.

**Forward-engineering guidance.** When a deployment exists and a canonical policy
must change under a fleet, the mechanism is a **new id** — the id is the version —
and the rollout is chosen then by the RFC that introduces it. For that to be
safe, a reader must refuse a policy id it does not implement rather than
defaulting to the weakest one, and a chain's regime binding must be resolvable
before any write is evaluated. This RFC builds neither obligation; it states
them.

## Test Vectors

**Pinned by this revision.** The id namespace, which is the part a third party
allocates against and the part a reviewer checks:

| Constant              | Value             | Band                                       |
| --------------------- | ----------------- | ------------------------------------------ |
| `METHOD_SET_ONLY`     | `0x0001`          | canonical                                  |
| `DOCUMENT_HIGH_WATER` | `0x0002`          | canonical                                  |
| `APPEND_ONLY_LEDGER`  | `0x0003`          | canonical                                  |
| `MARK_AND_REPORT`     | `0x0004`          | canonical                                  |
| reserved              | `0x0005..=0x00FF` | reserved — neither canonical nor extension |
| `FIRST_EXTENSION`     | `0x0100`          | extension namespace `0x0100..=0xFFFF`      |

**The registration rule, as a truth table** — the gate that can fail:

| Id band   | Declared enforcement | Registration |
| --------- | -------------------- | ------------ |
| canonical | `Refuses`            | accepted     |
| canonical | `ReportsOnly`        | accepted     |
| extension | `ReportsOnly`        | accepted     |
| extension | `Refuses`            | **refused**  |

**Outstanding, and required before this RFC leaves Draft.** A behaviour vector
per canonical policy: a stored document, an incoming document, and the expected
outcome. This revision does not publish one, and does not claim one — the
policies do not exist yet, and a vector over an unimplemented policy would pin
nothing.

## Alternatives Considered

| Approach                                                | Pros                                                                               | Cons                                                                                                                                                       |
| ------------------------------------------------------- | ---------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A policy seam over a chain root** (chosen)            | no central pick; a refusing policy is agreed by construction; third parties extend | two new types and a registry; a new regime is an RFC amendment                                                                                             |
| Pick `DOCUMENT_HIGH_WATER` and ship it                  | one field, no registry, closes E4 against eviction                                 | the library becomes unsuitable for a ledger-backed or mark-and-report deployment. A pick, not a default                                                    |
| A closed enum of retention media                        | simplest to read; exhaustively matchable                                           | every new medium is a central edit plus cross-crate review — the `AdmissionPolicy` / `CoverPolicy` failure mode                                            |
| `#[non_exhaustive]` enum of media                       | a wildcard arm keeps downstream compiling                                          | nobody outside the crate can register a medium. Not a seam                                                                                                 |
| Per-node configuration                                  | no new types                                                                       | **unsafe**: two readers hold different state, RFC-0978 HIGH                                                                                                |
| Policy in the holder's own crate only, no canonical set | maximum third-party freedom                                                        | a refusing policy cannot be agreed, so nothing that refuses can be extended. The rule and the freedom are in tension, and §R4 resolves it toward agreement |
| Parametrize the root as well                            | no fixed root                                                                      | infinite regress; nothing is agreed, so every write can diverge                                                                                            |

## Implementation Phases

### Phase 1: Core

1. `EpochRetentionPolicyId` with its band predicates.
2. `EpochRetentionPolicy`, `EnforcementClass`, `RetentionGap`,
   `EpochAdmissionInput`, `EpochAdmission`, `EpochRetentionError`.
3. `EpochRetentionPolicyRegistry` with both registration refusals.
4. The four canonical policies.
5. `register` resolving the policy through the chain's regime.

### Phase 2: Regimes

6. `ChainFixed`, `DocumentNamed` with §R5's strength floor, `ScopeMapped`.
7. The document fields §R6 requires, and the corresponding growth of RFC-0983's
   outstanding `document_body` vector.

## Key Files to Modify

| File                                            | Change                                                                 |
| ----------------------------------------------- | ---------------------------------------------------------------------- |
| `crates/octo-ident/src/registry.rs`             | `register` resolves the policy; the new error variants                 |
| `crates/octo-ident-storage/src/did_registry.rs` | the boundary applies the resolved policy                               |
| a new module in `octo-ident`                    | the id, the trait, the registry, the canonical policies                |
| RFC-0983's `document_body` field list           | grows by §R6's field under the document-named and scope-mapped regimes |

## Future Work

- **A ledger substrate.** `APPEND_ONLY_LEDGER`'s record shape, its chaining and
  its consistency proof are RFC-0985 §C7; what remains is the storage that holds
  it, which RFC-0985's own Q3 leaves to the deployment.
- **Behaviour vectors per canonical policy**, once the policies exist.

## Rationale

The honest answer to RFC-0983's E4 is not a mechanism. It is that **four media
and three outcomes each serve someone**, and a library that picks one cell is
unsuitable for the other three.

The tree already knows how to do this. `octo-scope::ScopeKind`,
`octo-ident::AlgorithmRegistry` and `octo-coordinator-types::ElectionPolicy` are
the same shape, and the two central enums in `octo-network` are what happens when
it is not followed. The one thing this RFC adds is the rule that a behaviour
which can refuse an agreed write must be evaluable from agreed state alone.
Without it, a seam over an admission decision is a divergence generator, and the
tree's own Accepted RFC on replication classes divergence as HIGH.

That rule is also the honest limit on third-party freedom, and it is stated
rather than hidden: a third party ships policies freely, and ships a _refusing_
policy through the RFC allocation the tree already uses for discriminators.

## Open Questions

All five questions this RFC opened in v0.1.0 are answered by RFC-0985, which
specifies the carrier each answer needs. They are recorded below as answered
rather than deleted, because the reasoning that led to each is the record of why
the answer is what it is.

**Q1 — the default regime. Answered: an unconfigured chain refuses.** RFC-0985
§C11 specifies that a chain with no genesis record refuses writes with
`UnconfiguredChain`, and that genesis names the regime. §Selection's default
binding is withdrawn in this revision. The reasoning: a default is a choice made
on a reader's behalf by whoever wrote the fallback. An earlier revision said every precedent RFC-0985 surveyed refuses rather than defaults; RFC-0985 §C11.1 withdrew that overclaim, which records Cosmos shipping `DefaultGenesis`.
The reason is this RFC's own divergence argument and not a precedent: two nodes
given different genesis material resolve different regimes, and RFC-0978 classes
an unrecoverable divergence HIGH.

**Q2 — what a regime transition does to history. Answered: the ledger is still
consulted.** RFC-0985 §C7.6 specifies that a transition is a governance act
recorded as an entry in the same chain, that every record written before the
transition is kept, and that what changes is what **new** writes must do. A
chained record remains verifiable regardless of the policy in force when it was
written, so a downgrade does not erase what precedes it.

**Q3 — may an extension policy declare strength? Answered: it may declare, and
the floor does not honour it.** RFC-0985 §C9 specifies that an extension id has
no canonical strength, that the floor compares canonical strengths only, and
that moving from a canonical refusing policy to an extension id is refused as a
downgrade whatever the extension claims. It also specifies the direction this
question did not ask about: moving **from** an extension id **to** a canonical
one is always permitted, because the floor constrains weakening and not
strengthening. A document that once named an extension policy is therefore never
stranded.

**Q4 — who owns a ledger. Answered: the identity's root key writes it, so the
holder is not an authority.** RFC-0985 §C7.4 routes ledger writes through
RFC-0983's authorized write, authorized by the identity's root key, and refuses a
record that does not verify against it at the storage boundary. Whoever holds the
storage does not decide what it contains. Where the ledger physically lives is
RFC-0985's own Q3 and is a deployment choice, not a policy question.

**Q5 — whether `ScopeMapped` needs a new scope kind. Answered: a canonical one
is allocated.** RFC-0985 §C10 allocates `ScopeKind::IDENTITY = 0x0004`, in the
canonical band, with the subject being the identity's canonical hash. An
extension-range scope kind would not be agreed state, which is the constraint §R4
already applies to policy ids.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.3.2   | 2026-12-11 | **The claim sweep is completed across the corpus.** The storage boundary is named on `DidRegistry::register_in_chain` in the role list, the coverage table and the architecture diagram, because RFC-0983 §W4.1 makes it the one enforcement body and `register` a delegation to it. §Selection no longer says `ChainId` already keys the registry's rows: `ChainId` keys the shipped storage's document rows, while the trait's default `register_in_chain` ignores its `_chain_id` argument, so chain-keying is an implementation property and not a trait guarantee. The two genesis sites now say a genesis omitting a regime is unrepresentable (RFC-0985 §C11.3) and that `UnconfiguredChain` is the refusal for a chain with no `ChainGenesis` record at all. Q1's precedent overclaim is withdrawn in favour of the divergence argument. The closed regime set is spelled as RFC-0985's enum variants — `ChainFixed`, `DocumentNamed`, `ScopeMapped` — in this RFC, in RFC-0985 and in every cross-reference, and the second spelling is prohibited.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.3.1   | 2026-12-11 | **The 2-Cycle tag's mission-side blocker is corrected.** The tag said no promotion mission can exist because both RFCs are Draft and BLUEPRINT admitted a mission to `missions/open/` only against an Accepted RFC. BLUEPRINT §What requires an RFC, and what does not removes that blocker: a promotion mission creates no normative surface, so it is RFC-free and declares `normative_surface: none`. What remains is the outstanding action of filing the mission, not a rule that forbids it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.3.0   | 2026-12-11 | **Round-1 fix pass: the withdrawn default and the readiness claim are swept, and four MEDIUM findings are closed.** G5 no longer promises a default regime for an unconfigured chain — the goal now is that an unconfigured chain refuses with RFC-0985's `UnconfiguredChain`, which is what §Selection already withdrew. The §Implicit Assumptions row that graded regime agreement "Enforced by construction: the regime is keyed by `ChainId`" is corrected: `ChainId` keys the registry's **rows** and nothing binds a **regime** to a chain until RFC-0985's `ChainGenesis` exists, so the row is an unenforced dependency and not an enforcement point. The `ChainId` row is corrected the same way, and §R3 no longer says the four canonical policies make a deployment start with working behaviour — they are a toolbox, and binding one is genesis configuration. §R5 now states the floor's comparator explicitly: it is over `RetentionStrength` and never over the derived `Ord` of `EpochRetentionPolicyId`, never over `EnforcementClass`, and a wrapper policy MUST delegate its strength rather than raise it. §R5 and Q3 now carry all three of RFC-0985 §C9's rules and not two — C9.3, that moving from an extension id to a canonical one is always permitted, was missing, and its absence made the floor refuse a recovery it should allow. The Motivation table's `ScopeKind` band is corrected to canonical `0x0001..=0x0004` and reserved `0x0005..=0x00FF`, which is what RFC-0985 §C10's allocation made true. The four error names §Error Handling used and no code block declared are now declared as two types — `RetentionRegistryError` for registration and lookup, `RetentionSelectionError` for a document's policy selection — with the registry's three methods, because one type cannot distinguish a misconfiguration from a rejected write. Three sections that still cited Q2 as open now carry RFC-0985 §C7.6's answer. |
| 0.2.0   | 2026-12-11 | **RFC-0985 answers all five open questions, and the default binding is withdrawn.** §Selection no longer binds an unconfigured chain to `CHAIN_FIXED` + `DOCUMENT_HIGH_WATER`: RFC-0985 §C11 specifies that an unconfigured chain refuses. The readiness claim in §Selection is corrected — `ChainId` keys the registry's rows and nothing binds a regime to a chain until RFC-0985's `ChainGenesis` exists, so the selection was a rule with no input. `RetentionGap` gains `WholeChainRewrite`, because chaining detects a rewrite of any earlier record and not a rewrite of every record. §R5's extension-strength paragraph now carries RFC-0985 §C9's answer. The four types the trait's signatures name and no code block declared — the admission input, the admission outcome, the retention error and the retention mark — are declared, and the outcome enum no longer carries a `Refused` variant that contradicted the trait's `Result` signature.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.1.0   | 2026-12-10 | Initial draft. Specifies the retention policy seam: the id namespace, the trait with required capability declarations, the registry with both registration refusals, four canonical policies, the chain-rooted regime set, the document-named regime's strength floor, and the RFC-0983 body interaction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

## 2-Cycle Atomic Promotion Tag

Per BLUEPRINT.md §Mission Lifecycle §2-Cycle Atomic Promotion gate:

- **Sibling:** RFC-0985
- **Reviewer board:** the adversarial-review lens set this RFC is reviewed under (the RFC-0984 lens, plus the RFC-0985 substantive and conformance lenses)
- **Pairing invariant:** this RFC's §Selection needs RFC-0985's `ChainGenesis` to bind a regime to a chain, and RFC-0985 needs this RFC's `BindingRegime` set, the `EpochRetentionPolicyId` namespace and `RetentionStrength`. Neither is implementable or verifiable alone.
- **Atomic promotion gate:** both RFCs transition Draft → Accepted in the same review cycle, or both remain Draft. Asymmetry is an explicit process defect.

**The exemption is claimed, and its ground.** The cycle is not an accident of
drafting: the regime this RFC selects and the genesis that binds it are two
halves of one decision, split across two documents for scope rather than for
layering. Nothing outside these two sits inside the loop, so promoting them
together closes the cycle rather than moving it.

**The mission-side gate is now satisfiable, and the mission does not exist yet.**
BLUEPRINT requires a single mission whose `depends_on:` lists both RFC numbers
and which carries a `pair: 2-Cycle Atomic Promotion` metadata block. **No such
mission exists.**

An earlier revision of this section said the reason was structural: both RFCs
are Draft, and BLUEPRINT admitted a mission to `missions/open/` only against an
Accepted RFC, so the mission could not be created. **That blocker has been
removed.** BLUEPRINT §What requires an RFC, and what does not now splits missions
by whether they create normative surface, and a promotion mission creates none.
The gate's own item 2 requires exactly such a mission while both RFCs are still
Draft, so under the old rule the gate was unsatisfiable by construction; under
the current rule the mission is RFC-free and declares `normative_surface: none`.

**What remains is the mission, not a rule.** It must be created with
`depends_on:` listing RFC-0984 and RFC-0985, a `pair: 2-Cycle Atomic Promotion`
metadata block, and a `## Status` header of `Claimed (awaiting 2-Cycle review)`.
This RFC does not create it: a mission is filed against the pair, and filing one
is the maintainer's step. The tag is a declaration with no mission owning it, and
that is now an outstanding action rather than a rule that forbids it.

## Related RFCs

| RFC      | Relationship                                                                                                                    |
| -------- | ------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0985 | The configuration carrier: binds the regime to a chain at genesis, owns the ledger's authority, and answers this RFC's Q1 to Q5 |
| RFC-0983 | The write path whose epoch rules this seam parametrizes; its E4 is what this RFC answers, and its `document_body` grows by §R6  |
| RFC-0979 | The epoch discipline whose satisfiability depends on retention                                                                  |
| RFC-0978 | The replicated apply contract whose divergence rule constrains what a refusing policy may be                                    |
| RFC-0976 | Rule G7's mark-keep-report posture, which `MARK_AND_REPORT` adopts                                                              |
| RFC-0010 | The `ChainId` namespace this RFC uses as its fixed root                                                                         |
