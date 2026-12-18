---
title: "RFC-0984: The Epoch Retention Policy Seam"
status: Accepted
version: 0.3.16
created: 2026-12-10
updated: 2026-12-18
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

Accepted (2026-12-16), v0.3.16.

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

| Goal | Target                                                                              | Metric                                                                                                                                                                                    |
| ---- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | No retention mechanism is a central decision                                        | A third party ships a policy without editing a core crate                                                                                                                                 |
| G2   | A policy that can refuse an agreed write is evaluable from agreed state alone       | The registry refuses to register one that is not                                                                                                                                          |
| G3   | The selection of a policy cannot make two readers of one chain hold different state | Every regime binds through the chain                                                                                                                                                      |
| G4   | A policy cannot claim more than it delivers                                         | `does_not_protect_against` is a required declaration                                                                                                                                      |
| G5   | An unconfigured chain refuses rather than guessing                                  | No regime is bound by this RFC; a chain with no `ChainGenesis` record refuses with RFC-0985's `UnconfiguredChain`, and a genesis that omits a regime is unrepresentable (RFC-0985 §C11.3) |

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
   policy and applies it; `register` delegates to it (RFC-0983 §W4.1). It also
   **supplies `EpochAdmissionInput::retained_epochs`**, read from RFC-0985 §C7's
   per-identity ledger (§R2). Stateless with justification: it evaluates, it does
   not decide policy — reading the ledger is an input, not a decision.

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
  where the ledger lives. The record's shape, chaining and writer authority are
  RFC-0985 §C7's, and the boundary reads it to fill
  `EpochAdmissionInput::retained_epochs` (§R2).

### Role/Authority Coverage Table

| Role             | Identifier                       | Authority Scope                                     | Lifecycle                                           | Source/Ref                 |
| ---------------- | -------------------------------- | --------------------------------------------------- | --------------------------------------------------- | -------------------------- |
| Policy author    | `EpochRetentionPolicyId`         | ship one behaviour                                  | permanent; an id is never reassigned                | this RFC §R1               |
| Registry         | the process's registry           | none — it enforces                                  | stateless with justification: a validating function | this RFC §R4               |
| Chain governance | `ChainId`                        | bind one chain to a regime                          | governance-bounded                                  | RFC-0010's chain namespace |
| Identity holder  | canonical DID from root key      | name a policy, own document                         | key-bound                                           | RFC-0976 B1, Rule G1       |
| Storage boundary | `DidRegistry::register_in_chain` | none — it evaluates, and supplies `retained_epochs` | stateless with justification: a validating function | RFC-0983 §W4               |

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
    /// Marks, keeps and reports; never refuses an evaluated write.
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
    /// `MARK_AND_REPORT` (`0x0004`, `ReportsOnly`, never refuses an evaluated
    /// write) carries a
    /// higher id than `APPEND_ONLY_LEDGER` (`0x0003`, `Refuses`). An
    /// implementation that compared the derived `Ord` over the id would get
    /// RFC-0985's downgrade floor backwards for a shipped canonical policy.
    fn strength(&self) -> RetentionStrength;

    /// Decide whether this write may land, or refuse with a reason.
    ///
    /// A policy that declares `EnforcementClass::Refuses` MUST return `Err`
    /// rather than admit a write the policy detects as reusing a retained
    /// epoch or evicting one it must retain. A `ReportsOnly` policy approves
    /// a write it can evaluate, but a reuse it detects MUST be returned as
    /// `AdmittedWithMark` with a `RetentionMark` naming the epoch and gap —
    /// never silently as `Admitted`. A policy MUST NOT treat an absent record
    /// as an absent epoch: when its input cannot decide, it returns
    /// `Err(EpochRetentionError::Indeterminate { reason })` rather than
    /// guessing. That last rule binds **both** classes: `Indeterminate` is a
    /// refusal to guess, not a refusal of an evaluated write, so a
    /// `ReportsOnly` policy returns it too and never refuses a write it can
    /// evaluate. There is no counter in `EpochAdmissionInput` or
    /// `EpochAdmission` to saturate.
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
    ///
    /// The slice is `&'static` and MUST be a precomputed table: an
    /// implementation MUST NOT build it at call time, and MUST NOT return a
    /// declaration that varies with a deployment property. One id carries one
    /// declaration (§R3, §R4 rule 1).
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
/// is refused with `ExtensionPolicyNotSelectable` whatever it claims, in the
/// regimes where a document chooses its own policy.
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

`EpochAdmissionInput` carries the stored document, the incoming document, and the
retained epochs. `EpochAdmission` is the outcome **of an admission** —
admitted, or admitted and marked. A refusal is not a variant of it: the trait's
signature returns `Result<EpochAdmission, EpochRetentionError>`, so a refusal
travels in `Err` and a policy that could refuse must have an error to carry.
Both types are declared here rather than described, because the signatures above
name them and a signature whose types are nowhere declared is not a
specification.

**Where `retained_epochs` comes from, and who owns it.** The record is owned by
**RFC-0985 §C7's per-identity retention ledger** — the chain of
`EpochRetentionRecord`s written through RFC-0983's authorized write under the
identity's root key (§C7.4), so the holder of the storage does not decide what it
contains. The **storage boundary supplies the slice**: `register_in_chain`
resolves the policy and reads the identity's ledger records to build
`retained_epochs` before calling `admit`. This RFC's registry does not produce
it — `EpochRetentionPolicyRegistry` holds
`BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>` and nothing
else (§R4) — and no method this RFC declares reads or writes a per-identity epoch
record. The boundary's supplying the slice is not a policy decision, so §Roles
and Authorities' "it evaluates, it does not decide policy" still holds.

**No such record exists in the tree today.** `crates/` declares no
`EpochAdmissionInput`, no `retained_epochs` and no `EpochRetentionRecord`, and
`crates/octo-ident/src/operational_key.rs` records the same status from the
derivation side: retired epochs have nowhere to be retained and no record for the
monotonicity rule to consult. That is current status, not the specified end
state — the record's shape, chaining and authority are specified by RFC-0985 §C7,
and the storage that holds it is RFC-0985's own Q3.

**An unreadable ledger is a refusal, not an empty slice.** An empty
`retained_epochs` means the identity's ledger holds no record, which is a real
state a first write produces. It does **not** mean the boundary could not read the
ledger. When the resolved policy's medium is a ledger and the boundary cannot
read that identity's records, the boundary MUST refuse the write with
`EpochRetentionError::Indeterminate` naming the reason, rather than evaluate the
policy against a slice that misreports the record. §R2's rule is the same one
from the policy's side: a policy MUST return `Indeterminate` rather than treat
an absent record as an absent epoch, for both `EnforcementClass` values.

```rust
/// Everything a policy may read. A policy MUST NOT read anything else.
pub struct EpochAdmissionInput<'a> {
    /// The document currently stored, or `None` for a first write.
    pub stored: Option<&'a DidDocument>,
    /// The document the write would store.
    pub incoming: &'a DidDocument,
    /// The epochs already retained for this identity, supplied by the storage
    /// boundary from RFC-0985 §C7's per-identity retention ledger — the
    /// chained `EpochRetentionRecord`s this identity's root key has written.
    /// Empty when no ledger holds a record for this identity, and empty for
    /// every policy whose medium is not a ledger.
    pub retained_epochs: &'a [u64],
}

/// What a policy decided. A refusal is `Err`, never a variant of this.
pub enum EpochAdmission {
    /// The write may land, unchanged.
    Admitted,
    /// The write may land, and the boundary MUST persist the given mark in a
    /// `RetentionMarkRecord` (§R6).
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
    /// This policy can refuse an evaluated write.
    Refuses,
    /// This policy never refuses a write it can evaluate; it marks, keeps and
    /// reports. An input it cannot evaluate is
    /// `Err(EpochRetentionError::Indeterminate)` for both classes (§R2).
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

| Id                    | Medium                             | Enforcement   | Strength             | Declared gaps                                                                                                            |
| --------------------- | ---------------------------------- | ------------- | -------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `METHOD_SET_ONLY`     | the method set                     | `ReportsOnly` | `Unretained`         | `EvictedEpochReuse`, `RecordLoss`                                                                                        |
| `DOCUMENT_HIGH_WATER` | a per-purpose mark on the document | `Refuses`     | `Marked`             | `RecordLoss`, `WholeChainRewrite`                                                                                        |
| `APPEND_ONLY_LEDGER`  | a ledger outside the document      | `Refuses`     | `Ledgered`           | `RecordLoss`, `HolderMisreporting`, `WholeChainRewrite`                                                                  |
| `MARK_AND_REPORT`     | any of the above                   | `ReportsOnly` | the wrapped medium's | the union of every canonical medium's gaps: `EvictedEpochReuse`, `RecordLoss`, `HolderMisreporting`, `WholeChainRewrite` |

**Every declaration in this table is unconditional.** A canonical id whose gap
set varies with a deployment property is one id carrying two declarations, which
is the ambiguity §R4 rule 1 refuses at registration — and `does_not_protect_against`
returns `&'static [RetentionGap]`, so a declaration that depended on a
deployment property could not be produced from the signature at all. The two
rows an earlier revision made conditional are therefore closed as follows.

**`APPEND_ONLY_LEDGER` declares `HolderMisreporting` whatever supplies the
ledger.** Whether the ledger is written by a party other than the verifier is not
a property this RFC can know: RFC-0985 §C7.4 fixes the authority — records are
written through RFC-0983's authorized write under the identity's root key — and
leaves where the ledger physically lives to RFC-0985's Q3. A holder that
under-declares which epochs it recorded defeats the policy either way, so the gap
is declared always and the id needs no split. `RecordLoss` is declared for the
same reason and on RFC-0985 §C7.1.1's authority: removal of a suffix is
`RecordLoss` at the head and `WholeChainRewrite` at the root.

**`MARK_AND_REPORT` declares a fixed union, not a delegated slice plus an
append.** A wrapper cannot return the wrapped policy's slice **plus** a
conditional extra variant: the return type is `&'static [RetentionGap]`, and
concatenating at call time would need an allocation the signature does not
allow. So the wrapper declares the **union of the gaps of every canonical medium
it can wrap**, as one precomputed `static` slice, and MUST NOT compute it at
runtime. The union is the safe direction: the rule this section states is that a
policy omitting a gap the substrate knows about is declaring a guarantee it does
not deliver, and over-declaring a gap claims less, never more. An implementation
that wants a narrower declaration for a specific wrapped medium allocates a
**distinct canonical id** for it by RFC amendment; it MUST NOT vary one id's
declaration by medium. Delegation survives where the signature allows it —
`strength()` is a method, so `MARK_AND_REPORT`'s strength stays the wrapped
medium's.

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

**`DOCUMENT_HIGH_WATER` declares `WholeChainRewrite` too, for the same reason.**
The rule above is general — it is about a canonical policy omitting a gap the
substrate knows about, not about chaining policies — and an earlier revision
applied it to one policy only. A document-carried mark is not exempt: the mark
lives in the **signed body**, so a writer that rewrites the whole chain from
genesis and re-signs every record re-signs the mark with it, and the result
verifies exactly as a rewritten ledger does. RFC-0985 §C7.5 calls
`WholeChainRewrite` "the chain's own gap", and the document's chain is the same
chain. There is therefore no reading under which a document mark is exempt, and
the gap is declared rather than left implied.

### R4 — the registry enforces three declarations

```rust
pub struct EpochRetentionPolicyRegistry {
    inner: RwLock<BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>>,
}

impl EpochRetentionPolicyRegistry {
    /// Register a policy. Refuses the three declarations below.
    pub fn register(
        &self,
        policy: Arc<dyn EpochRetentionPolicy>,
    ) -> Result<(), RetentionRegistryError>;

    /// Resolve an id to its policy. `Err` for an id this registry does not hold.
    pub fn get(
        &self,
        id: EpochRetentionPolicyId,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionRegistryError>;

    /// Resolve the policy a document names, refusing a canonical downgrade
    /// below the policy it replaces, an extension id, and a policy below the
    /// chain floor. `stored` is `None` for a first write.
    ///
    /// **The regime and the chain floor are explicit inputs.** `regime` tells
    /// the method which selection shape §R6 requires of the documents, so the
    /// binding check below is reachable from the declared parameters and
    /// cannot be confused between regimes. `chain_floor_policy_id` is the
    /// chain's `retention_policy` (RFC-0985 §C1.3); under `DocumentNamed` this
    /// method refuses an incoming resolved policy whose `RetentionStrength` is
    /// below the floor's with `BelowChainFloor`, on every write including a
    /// first write (`stored = None`). Under `ScopeMapped` the boundary enforces
    /// the chain floor over RFC-0985 §C10.4's active mapping and this method
    /// is not the enforcement point. Under `ChainFixed` the comparison is
    /// equal by construction and `None` is allowed.
    ///
    /// **The selection shape is checked in every regime.** Under
    /// `DocumentNamed` the incoming document MUST carry
    /// `retention_selection = Some(RetentionSelection::Policy(id))` and a
    /// stored document (when present) MUST carry its own `Policy(id)`; a
    /// missing or wrong-shaped field is refused with `InvalidSelection`. Under
    /// `ScopeMapped` both documents MUST carry `Some(RetentionSelection::Scope(_))`,
    /// and under `ChainFixed` both MUST carry `None`; a document whose shape
    /// does not match its regime is refused with `InvalidSelection`. The
    /// registry does not resolve a scope in `ScopeMapped`; the boundary does
    /// and supplies the resolved ids.
    ///
    /// **The caller supplies the resolved policy ids under every regime.** This
    /// registry holds `BTreeMap<EpochRetentionPolicyId, Arc<dyn
    /// EpochRetentionPolicy>>` and nothing else (§R4), so it holds no
    /// scope-to-policy mapping and cannot resolve a scope itself. Under
    /// `ChainFixed` and `DocumentNamed` the ids are the chain's and the
    /// document's own; under `ScopeMapped` the boundary resolves the document's
    /// scope through governance's mapping **before** calling this and passes the
    /// resulting ids in. §R5's floor therefore compares the two resolved
    /// policies in every regime, which is what `RetentionDowngrade` reports.
    ///
    /// An earlier revision took only the two documents and said the boundary
    /// resolved the scope "before calling this". That signature could not carry
    /// the resolved ids, so `RetentionDowngrade` could not name them and §R5's
    /// floor was unreachable under `ScopeMapped`.
    ///
    /// **The supplied ids MUST be the ids the regime resolves.** Under
    /// `ChainFixed` both ids are the chain's; under `DocumentNamed` the
    /// incoming id is the id the incoming document names; under `ScopeMapped`
    /// both are governance's mapping results for the documents' scopes.
    ///
    /// **This method verifies the binding under `DocumentNamed` only, and MUST
    /// refuse a supplied id that contradicts the document's `Policy(id)` with
    /// `PolicyIdMismatch`.** Under `ChainFixed` the document carries
    /// `retention_selection = None` (§R6) and under `ScopeMapped` it carries a
    /// scope rather than an id. This registry holds
    /// `BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>` and
    /// nothing else (§R4), so it holds neither the chain's fixed id nor
    /// governance's scope mapping, and "the id the document carries" is not a
    /// value it can compute in those two regimes.
    ///
    /// An earlier revision of this comment claimed the refusal closed the
    /// bypass in every regime. **It does not.** Under `ChainFixed` and
    /// `ScopeMapped` a caller that passes the stored id as `incoming_policy_id`
    /// still passes §R5's floor here, and this method cannot detect it: the
    /// floor compares two ids the caller chose, and the method holds nothing to
    /// check them against.
    ///
    /// **Where §R5's floor is enforced.** Under `DocumentNamed` it is enforced
    /// here, and only here: this method holds both sides and refuses a
    /// downgrade with `RetentionDowngrade`. Under `ChainFixed` it is **vacuous
    /// by construction** — both ids are the chain's, so the comparison is equal
    /// and can never refuse. Under `ScopeMapped` the document names a scope,
    /// not an id, so this method holds nothing to check a supplied id against
    /// and the **boundary** enforces the floor over RFC-0985 §C10.4's active
    /// mapping. An implementation MUST NOT treat a successful return from this
    /// method as evidence that §R5's floor was checked under `ScopeMapped`.
    ///
    /// An earlier revision of this comment said a boundary MUST enforce the
    /// floor in all three regimes, and a later one withdrew that duty as
    /// unsatisfiable because no mapping had a carrier. **Both are withdrawn.**
    /// The duty is now scoped to `ScopeMapped`, and it is satisfiable, because
    /// RFC-0985 §C10.4 specifies the mapping's carrier, its authority and the
    /// epoch both sides resolve at.
    pub fn resolve_for_document(
        &self,
        regime: BindingRegime,
        stored: Option<&DidDocument>,
        incoming: &DidDocument,
        stored_policy_id: Option<EpochRetentionPolicyId>,
        incoming_policy_id: EpochRetentionPolicyId,
        chain_floor_policy_id: Option<EpochRetentionPolicyId>,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError>;
}

/// A frozen view of a registry's contents at one instant. `ChainParams::validate`
/// (RFC-0985 §C1.2) reads policy ids and strengths through this snapshot rather
/// than through the live registry, so the validation is a pure function of its
/// inputs.
pub struct EpochRetentionPolicySnapshot {
    policies: BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>,
}

impl EpochRetentionPolicySnapshot {
    /// Take a snapshot of the policies the registry holds now.
    pub fn of(registry: &EpochRetentionPolicyRegistry) -> Self;

    /// Resolve an id to the policy the snapshot froze, or `None`.
    pub fn get(&self, id: EpochRetentionPolicyId) -> Option<Arc<dyn EpochRetentionPolicy>>;
}

/// Why registration or lookup refused. Each variant names the rule it enforces.
pub enum RetentionRegistryError {
    /// §R4 rule 1: two behaviours under one id is an ambiguity, not a redundancy.
    DuplicatePolicy { id: EpochRetentionPolicyId },
    /// §R4 rule 2: an id in the reserved band `0x0005..=0x00FF` is not
    /// registrable — it is neither canonical nor a third-party extension slot.
    ReservedPolicyId { id: EpochRetentionPolicyId },
    /// §R4 rule 3: an extension-range id that can refuse an agreed write.
    ExtensionCannotRefuse { id: EpochRetentionPolicyId },
    /// The id is not registered. See the note in §Error Handling.
    UnknownPolicy { id: EpochRetentionPolicyId },
}

/// Why a document's policy selection refused.
pub enum RetentionSelectionError {
    /// The document names an id this registry does not hold.
    UnknownPolicy { id: EpochRetentionPolicyId },
    /// §R5: the write would move a document to a canonical policy of lower
    /// canonical strength than the canonical policy it replaces. Under
    /// `DocumentNamed` this registry raises it; under `ScopeMapped` the
    /// boundary raises it over RFC-0985 §C10.4's active mapping. Under
    /// `ChainFixed` the comparison is equal by construction and no party
    /// raises it. Under `ScopeMapped` both ids are the **resolved** policies,
    /// not the scopes. Both ids are canonical and both strengths are canonical
    /// `RetentionStrength` values; a selection that resolves to an extension
    /// id is refused with `ExtensionPolicyNotSelectable`.
    RetentionDowngrade {
        from: EpochRetentionPolicyId,
        to: EpochRetentionPolicyId,
        from_strength: RetentionStrength,
        to_strength: RetentionStrength,
    },
    /// RFC-0985 §C9.2: under `DocumentNamed` or `ScopeMapped` the resolved
    /// selection is an extension-range id. No RFC reviewed that policy, so its
    /// declared strength is not a canonical strength and no floor comparison
    /// can evaluate it. Raised on every write, **whether or not a stored
    /// predecessor exists**, by this registry under `DocumentNamed` and by the
    /// storage boundary under `ScopeMapped`. It is not `RetentionDowngrade`,
    /// because there is no canonical strength to report for either side.
    ExtensionPolicyNotSelectable { policy: EpochRetentionPolicyId },
    /// §R4: the caller supplied a policy id that is not the id the document
    /// carries, so §R5's floor would compare a value the write did not
    /// authorise. Raised under `DocumentNamed` only — under `ChainFixed` and
    /// `ScopeMapped` this registry holds nothing to compare the supplied id
    /// against (§R4), and under `ScopeMapped` the boundary enforces the floor
    /// instead.
    PolicyIdMismatch {
        supplied: EpochRetentionPolicyId,
        document: EpochRetentionPolicyId,
    },
    /// §R6: a document's `retention_selection` is missing or has the wrong
    /// shape for its regime (`None` under `ChainFixed`, `Some(Policy(_))`
    /// under `DocumentNamed`, `Some(Scope(_))` under `ScopeMapped`).
    InvalidSelection,
    /// RFC-0985 §C10.4: under `ScopeMapped` the document's scope is absent
    /// from the active `ChainParams.retention_scope_policy` mapping. Raised
    /// by the storage boundary on every write, including a first write; an
    /// absent scope resolves to no policy rather than a default, and it is
    /// not folded into `InvalidSelection` (which is about the document's
    /// selection shape) or `UnknownPolicy` (which names a policy id the
    /// document did not carry).
    ScopeNotMapped { scope: ScopeId },
    /// RFC-0985 §C1.3: the incoming document's resolved policy has lower
    /// canonical `RetentionStrength` than the chain floor
    /// `ChainParams.retention_policy`. Raised by this registry under
    /// `DocumentNamed` (on every write, including a first write) and by the
    /// storage boundary under `ScopeMapped` over the active mapping. Under
    /// `ChainFixed` the comparison is vacuous by construction and no party
    /// raises it.
    BelowChainFloor {
        policy: EpochRetentionPolicyId,
        floor: EpochRetentionPolicyId,
        policy_strength: RetentionStrength,
        floor_strength: RetentionStrength,
    },
}
```

Registration MUST refuse:

1. **A duplicate id**, even when the two policies are byte-identical. Two
   behaviours under one id is an ambiguity, not a redundancy. This mirrors
   `octo_ident::AlgorithmRegistry` and `GovernanceRegistry`.
2. **A reserved-band id** — any id in `0x0005..=0x00FF`. The reserved band is
   neither a canonical RFC allocation nor a third-party extension slot; a
   policy registered there would be one no reader can allocate or reference.
3. **An extension-range id that declares `EnforcementClass::Refuses`.**

The extension rule is the load-bearing one, and it is what makes this RFC more than
a registry. It encodes the constraint `docs/architecture/design-principles.md` states under §Toolbox, not a single design: a behaviour
that can refuse an agreed write must be evaluable from agreed state alone, and
an extension-range id is not — a reader that does not know it refuses a write
that a reader that does know it admits. The reserved-band rule closes the
neighbouring hole: a reserved id is not an allowed extension either, so it is
refused whatever `EnforcementClass` it declares.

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

| Option                       | Where the selection lives                          | Agreed?                     | Holder autonomy                | Downgrade risk                                                                                                                                                                                                 |
| ---------------------------- | -------------------------------------------------- | --------------------------- | ------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-fixed                    | this RFC                                           | yes                         | none                           | none                                                                                                                                                                                                           |
| Node configuration           | each node                                          | **no**                      | none                           | none                                                                                                                                                                                                           |
| Chain namespace              | `ChainId`                                          | yes                         | none                           | none                                                                                                                                                                                                           |
| Scope binding                | `ScopeId` → policy, in the chain's config (§C10.4) | yes, if the scope is agreed | partial                        | **mitigated** — the mapping is chain configuration, so governance may publish a weaker binding, and §R5's floor refuses the write whose resolved policy would downgrade, over RFC-0985 §C10.4's active mapping |
| Holder-named in the document | a `DidDocument` field, signed                      | yes                         | full                           | **yes**                                                                                                                                                                                                        |
| Holder-named, monotone       | the same, with a strength floor                    | yes                         | full                           | mitigated                                                                                                                                                                                                      |
| Governance-mapped scope      | document names a scope; the chain's config maps it | yes                         | chooses among governed options | **mitigated** — §R5's floor applies to the policy the scope resolves to, resolved through RFC-0985 §C10.4's active mapping, and a write whose resolved policy would downgrade is refused at the write          |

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
claim: it is true that `ChainId` keys `octo-ident`'s document rows, and it is
false that anything binds a regime to a chain today. An earlier revision said
"the registry's rows" without saying which registry — this RFC's
`EpochRetentionPolicyRegistry` is keyed by `EpochRetentionPolicyId` (§R4) and
holds no chain configuration at all. `RFC_CHAIN_NAMESPACES` holds the
chain-namespace tags and carries no configuration. What binds a regime to a chain is
RFC-0985's `ChainGenesis`, which this RFC depends on and does not itself specify.
Without it, this section's selection is a rule with no input.

**The regimes are a closed, RFC-allocated set**, because a regime decides how
agreed state is read and must therefore be known to every reader. This RFC
allocates the set and declares the type; the table below is the reading, and the
declaration is the specification:

```rust
/// The closed set of regimes, as this RFC allocates them.
///
/// `#[repr(u8)]` with explicit discriminants, because RFC-0985 §C4.1.3 pins
/// these values as the DCS enum tags inside the amendment-context preimage.
/// A reader implementing from this RFC alone MUST be able to encode
/// `ChainParams.retention_regime` without consulting RFC-0985 for the tags.
#[repr(u8)]
pub enum BindingRegime {
    /// The chain names one policy. No per-document choice.
    ChainFixed = 1,
    /// The document names the policy. The id is in the signed body.
    DocumentNamed = 2,
    /// The document names a scope; governance maps scope to policy.
    ScopeMapped = 3,
}
```

The discriminants are **1-based**, not 0-based, for the same reason
`DecisionType`'s are: `0` is the value a reader reaches for when a field is
absent, and a regime is never absent. A 0-based allocation would make an
all-zero preimage a valid encoding of `ChainFixed`.

| Regime          | Meaning                                                      |
| --------------- | ------------------------------------------------------------ |
| `ChainFixed`    | The chain names one policy. No per-document choice.          |
| `DocumentNamed` | The document names the policy. The id is in the signed body. |
| `ScopeMapped`   | The document names a scope; governance maps scope → policy.  |

A third party ships **policies**, not regimes. A new regime is an RFC amendment,
which is the same allocation discipline §R4 applies to refusing policies.

**This declaration is normative for both documents.** RFC-0985 §C1 restates the
same enum under the doc "The closed set of regimes, as RFC-0984 allocates them",
and the two declarations are identical — same type name, same three variants, same
spelling. This RFC allocates the set, so **this declaration is the one both
documents are read against**; RFC-0985's restatement is a cross-reference and not
a second allocation. An implementation that finds the two declarations
disagreeing MUST treat the disagreement as a defect in the diverging document
rather than choosing between them, and a writer MUST NOT add a variant to one
without amending the other.

**One spelling, and it is this one.** An earlier revision spelled the set in
`SCREAMING_SNAKE`, while RFC-0985 declares the same set as a Rust enum whose
variants are `ChainFixed`, `DocumentNamed` and `ScopeMapped`. Two spellings of
one closed set is the parallel-abstraction defect RFC-0979's R4 exists to
prevent for purposes, so the set is spelled as the enum's variants in this RFC,
in RFC-0985, and in every cross-reference. A writer MUST NOT introduce a second
spelling. The enum declared above is what the spelling rule is about: the variants
are type-level names, not strings, not associated consts, and not keys in a
configuration table.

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

### R5 — no regime permits a downgrade

Under **every** regime, a write MUST NOT move a document to a policy of lower
declared strength than the one it replaces. An earlier revision scoped this to
`DocumentNamed` alone, which left `ScopeMapped` a bypass rather than a variant:
under `DocumentNamed` a document names a policy and the floor refuses a move to a
weaker one, so under `ScopeMapped` a document could reach the same weaker policy
by naming a **scope** that governance maps to it, and no floor applied. The
mapping is the downgrade channel, so the rule is widened to every regime. **The
rule's scope and its enforcement are different questions**, and the paragraph
below states where the two part company.

Without this, a holder could publish under `APPEND_ONLY_LEDGER`, then switch to
`METHOD_SET_ONLY` and reuse an evicted epoch undetectably — the silent failure
RFC-0979's R3 names.

**Where the floor is enforced, per regime.** The floor is enforced in every
regime in which a document chooses its own policy. An earlier revision said the
floor was enforced in every regime, and a later one said a boundary MUST
enforce it wherever `resolve_for_document` cannot — a duty that was
unsatisfiable, because no party held what the comparison needed. **Both are
withdrawn, and this revision states where the floor is enforced and by whom.**

| Regime          | The floor                                                                                            | Who enforces it                                                                                                                                      |
| --------------- | ---------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DocumentNamed` | applies                                                                                              | **this registry** — `resolve_for_document` holds both sides and refuses with `RetentionDowngrade`                                                    |
| `ChainFixed`    | **vacuous by construction** — both ids are the chain's, so the comparison is equal and never refuses | §C7.6: every record written before a transition is kept, and a chained record stays verifiable regardless of the policy in force when it was written |
| `ScopeMapped`   | applies                                                                                              | **the boundary**, over RFC-0985 §C10.4's active mapping                                                                                              |

**`ChainFixed` is vacuous, and that is not the defect it looks like.** Under
`ChainFixed` the policy is the chain's and not the document's choice, so the
holder cannot weaken it — the weakening is a governance act, proposed publicly
and delayed by `amendment_delay_epochs`. RFC-0985 §C7.6 sanctions exactly that
transition and states what protects the records written before it. The silent
failure this section defends against — a holder switching its own policy to
reuse an evicted epoch — does not arise when the holder does not choose the
policy. A boundary cannot make the comparison non-vacuous either: §C3.1.1 makes
`active` a function of the highest epoch at which it was resolved and requires a
reader resolving a lower epoch to refuse rather than rewind, so the stored side
cannot be resolved against the params in force at its own write. **If a
chain-level weakening should ever be refused, the rule belongs at
`amend_params` or `ChainParams` validation in RFC-0985, not at a per-write
comparison here.**

**`ScopeMapped` is enforced at the boundary, and the boundary can now do it.**
The document names a scope, and the scope's policy is read from RFC-0985
§C10.4's `retention_scope_policy` — the chain's configuration, published by
governance through the amendment path and read at the current epoch. A boundary
MUST resolve **both** the stored document's scope and the incoming document's
scope through that one active mapping, and MUST refuse the write when the
incoming document's resolved policy is weaker than the stored one's, reporting
`RetentionDowngrade` with the two resolved ids and their strengths.

The two sides come from **one** read of the active params at the current epoch,
so they cannot disagree. §C3.1.1's fence refuses a lower epoch rather than
rewinding, and an implementation MUST NOT resolve one side of the comparison at
a different epoch, or against a different mapping, from the other side. A scope
**absent** from the mapping resolves to nothing, and the write is **refused** —
a scope with no mapping is not a weaker policy and not a default.

An earlier revision of this section declared the `ScopeMapped` gap and named the
mission that would close it. **That deferral is withdrawn.** A mission was never
filed, and the carrier, the authority and the epoch binding the floor needs are
now specified in RFC-0985 §C10.4.

An implementation MUST NOT treat a successful `resolve_for_document` return as
evidence that the floor was checked under `ScopeMapped`.

**The chain floor applies in `DocumentNamed` and `ScopeMapped` and is enforced
on every write.** RFC-0985 §C1.3 makes `ChainParams.retention_policy` the floor
a document may not go below in those two regimes. The comparison is on
`RetentionStrength` between the incoming document's resolved policy and the
chain floor, and it applies to a **first write** as well (`stored = None`): the
floor does not depend on the document being replaced. Under `DocumentNamed` the
registry enforces it in `resolve_for_document`, which receives
`chain_floor_policy_id` as an input, and refuses a below-floor incoming policy
with `RetentionSelectionError::BelowChainFloor`. Under `ScopeMapped` the
**boundary** enforces it over RFC-0985 §C10.4's active mapping and refuses with
`BelowChainFloor`, as it does for the downgrade floor; the registry is not the
enforcement point there. Under `ChainFixed` the floor is the chain's own policy,
the comparison is equal by construction, and no party raises it.

**What the floor compares under `ScopeMapped`.** The comparator is
`RetentionStrength` over **the policy the scope resolves to** — the comparator
this section already declares, and the one it forbids deriving from the id. The
boundary resolves the stored document's scope and the incoming document's scope
through RFC-0985 §C10.4's active mapping, and the floor compares the two
**resolved** ids' strengths; `RetentionSelectionError::RetentionDowngrade` carries
those two resolved ids and both strengths, so an operator reading the refusal
sees what the scope resolved to rather than two scope names.

**A mapping that would downgrade is refused at the write, not at the mapping
table.** The mapping is a governance decision, and the write is where a
document's history is at stake. Governance is therefore free to publish a
scope-to-policy mapping that contains a weaker policy; what the floor refuses is
a **write** whose resolved policy is weaker than the resolved policy of the
document it replaces. An implementation MUST NOT enforce the floor by pruning or
rejecting the mapping, and MUST NOT treat a mapping entry's existence as proof
that a downgrade is permitted.

Strength is `RetentionStrength`, declared in §R2 and **required** of every
policy through `strength()`. A third party's extension policy declares its own
through the same method, so the claim is part of the trait rather than a side
table. RFC-0985 §C9 resolves what that claim is worth, and it is three rules
rather than one:

| Rule | What it says                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| C9.1 | An extension id has **no canonical strength**. The floor compares canonical strengths only.                                                                                                                                                                                                                                                                                                                                                    |
| C9.2 | Moving **to** an extension id is refused with `RetentionSelectionError::ExtensionPolicyNotSelectable`, whatever the extension declares, in the regimes where a document chooses its own policy — whether or not there is a stored predecessor. An unreviewed claim cannot raise a floor. Under `ChainFixed` no party raises the per-write refusal; RFC-0985 §C1.2 refuses the chain's own configuration instead, and §C9.2.1 states that case. |
| C9.3 | Moving **from** an extension id **to** a canonical one is always permitted. The floor constrains weakening, not strengthening.                                                                                                                                                                                                                                                                                                                 |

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

The retention selection and the document-carried high-water state are fields of
`DidDocument`, so they MUST be covered by RFC-0983's `document_body`. RFC-0983
pins the document-level vector over all eight fields (TV-0983-4 and TV-0983-5);
**this RFC adds two fields at declaration indices 6 and 7**, and RFC-0983
v0.10.0's `document_body` formula carries them in every regime. A field the
body omits is a field an attacker may alter without invalidating the proof.

```rust
/// How the document names its retention policy. The regime decides which
/// variant is legal (§R6).
pub enum RetentionSelection {
    /// The id the document names under `DocumentNamed`.
    Policy(EpochRetentionPolicyId),
    /// The scope the document names under `ScopeMapped`.
    Scope(ScopeId),
}

/// One purpose's high-water epoch on the document, for
/// `DOCUMENT_HIGH_WATER`.
pub struct RetentionHighWater {
    /// The RFC-0979 purpose tag, e.g. `"envelope-sign"`.
    pub purpose: String,
    /// The highest epoch observed for this purpose.
    pub high_epoch: u64,
}

/// The storage boundary's record of a mark returned by
/// `EpochAdmission::AdmittedWithMark`. Stored beside the document row,
/// outside the signed document: a mark is a report, not signed state, so it
/// cannot be injected after signing into `document_body`.
pub struct RetentionMarkRecord {
    /// The identity the mark is about, in the RFC-0010 canonical DID form.
    pub identity: String,
    /// The mark the policy returned.
    pub mark: RetentionMark,
}
```

**The two new `document_body` fields.** Field index 6 is
`retention_selection: Option<RetentionSelection>` and field index 7 is
`retention_high_water: Vec<RetentionHighWater>`. RFC-0126's field-id rule,
`Option` rule and `DVEC` rule determine their bytes:

| Field index | Field                  | DCS encoding                                                                                                                                                                              |
| ----------- | ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `6`         | `retention_selection`  | `Option`: `0x00` for `None`; `0x01 ‖ tag ‖ payload` for `Some`, where `Policy = 1` carries the `u16` big-endian policy id and `Scope = 2` carries the `ScopeId` struct of the table below |
| `7`         | `retention_high_water` | `DVEC`: `u32_be(count)` then each `RetentionHighWater` as the struct below in ascending `purpose` UTF-8 byte order                                                                        |

**The enum tags and field-id tables.** They are part of the signed preimage and
MUST NOT be chosen by the implementation.

| Type                  | Field        | Field id | DCS encoding                                                                                                                     |
| --------------------- | ------------ | -------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `ScopeId`             | `kind`       | `1`      | `u16` — `ScopeKind`'s inner value, big-endian                                                                                    |
| `ScopeId`             | `subject`    | `2`      | BYTES — `u32_be(32)` then the 32 bytes                                                                                           |
| `RetentionHighWater`  | `purpose`    | `1`      | STRING — UTF-8, `u32_be` byte-length prefix                                                                                      |
| `RetentionHighWater`  | `high_epoch` | `2`      | `u64` — big-endian, 8 bytes                                                                                                      |
| `RetentionMark`       | `epoch`      | `1`      | `u64` — big-endian, 8 bytes                                                                                                      |
| `RetentionMark`       | `gap`        | `2`      | enum — `1`-byte tag, empty payload: `EvictedEpochReuse = 1`, `RecordLoss = 2`, `HolderMisreporting = 3`, `WholeChainRewrite = 4` |
| `RetentionMarkRecord` | `identity`   | `1`      | STRING — UTF-8, `u32_be` byte-length prefix                                                                                      |
| `RetentionMarkRecord` | `mark`       | `2`      | the `RetentionMark` struct above                                                                                                 |

`RetentionSelection` is a fieldless-payload enum with one-byte tags:
`Policy = 1`, `Scope = 2`.

**Which regime requires which shape.**

| Regime          | `retention_selection`                                                             | `retention_high_water`                                                                                                                                   |
| --------------- | --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ChainFixed`    | MUST be `None`                                                                    | the document-carried high-water state when the policy in force is `DOCUMENT_HIGH_WATER` or a wrapper delegating to it; otherwise MUST be an empty `DVEC` |
| `DocumentNamed` | MUST be `Some(RetentionSelection::Policy(id))`, matching the document's signed id | the document-carried high-water state when the policy in force is `DOCUMENT_HIGH_WATER` or a wrapper delegating to it; otherwise MUST be an empty `DVEC` |
| `ScopeMapped`   | MUST be `Some(RetentionSelection::Scope(scope))`                                  | the document-carried high-water state when the policy in force is `DOCUMENT_HIGH_WATER` or a wrapper delegating to it; otherwise MUST be an empty `DVEC` |

A document whose selection is missing or has the wrong shape for its regime is
refused with `RetentionSelectionError::InvalidSelection` (§R4). The two fields
are present in the encoding in every regime (as `None` / an empty `DVEC` when
unused), so `document_body` always carries fields `0` through `7`.

**The document-carried high-water state.** `DOCUMENT_HIGH_WATER` reads and
writes `retention_high_water` under every regime, including `ChainFixed` when
that is the chain's policy; the regime does not require the field to be empty
in that case. Its entries MUST hold at most one per purpose
and MUST be ascending by the UTF-8 bytes of `purpose`; a stored or incoming
vector that is unsorted or repeats a purpose is refused with
`EpochRetentionError::Indeterminate { reason: "high-water malformed" }`. For
each entry `DOCUMENT_HIGH_WATER` compares the incoming method epochs for that purpose
against `high_epoch`; a write that would lower an entry is refused with
`EpochRetentionError::EpochEvicted { epoch }`. The policy's `admit` MUST NOT
mutate the document: the incoming document is signed by its holder and the
high-water field is part of the signed body the holder sets.
`AdmittedWithMark`'s mark is carried in a `RetentionMarkRecord` stored beside the
document row without altering `document_body`.

### Determinism Requirements

A policy's `admit` MUST be a pure function of its `EpochAdmissionInput`. No wall
clock, no randomness, no I/O beyond the input the boundary supplies. Two readers
with the same stored document, the same incoming document, **the same
`retained_epochs`** and the same resolved policy MUST reach the same outcome.

`retained_epochs` is the fourth input and it is **agreed state**, not local
state: it is read from RFC-0985 §C7's chained `EpochRetentionRecord`s, which are
written through RFC-0983's authorized write under the identity's root key and are
therefore the same for every reader that holds the chain. It is also the only
input that decides an `APPEND_ONLY_LEDGER` refusal, so a determinism requirement
that omitted it would be unsatisfiable for a shipped canonical policy: two
readers holding identical documents and the same policy but different ledger
records must reach different outcomes, which is the ledger's entire purpose.
A policy MUST NOT read any per-identity epoch state other than the slice it was
given; a reader that consults a record outside `EpochAdmissionInput` has left the
pure function and can diverge from a reader that does not.

A policy MUST NOT consult a clock. RFC-0975 records that a proof's validity is
bound to its context rather than to a clock, and a retention decision that read a
clock would make two readers disagree for reasons no entry explains.

### Error Handling

| Condition                                                             | Refusal                                                                                                                | Fail-closed? |
| --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------ |
| duplicate id                                                          | `RetentionRegistryError::DuplicatePolicy`                                                                              | yes          |
| reserved-band id                                                      | `RetentionRegistryError::ReservedPolicyId`                                                                             | yes          |
| extension-range id declaring `Refuses`                                | `RetentionRegistryError::ExtensionCannotRefuse`                                                                        | yes          |
| id not registered                                                     | `RetentionRegistryError::UnknownPolicy`, or `RetentionSelectionError::UnknownPolicy` at selection                      | yes          |
| a rule violated by the admission input                                | the policy's own `EpochRetentionError`                                                                                 | yes          |
| document selection missing or wrong-shaped for its regime             | `RetentionSelectionError::InvalidSelection`                                                                            | yes          |
| a canonical downgrade under `DocumentNamed`                           | `RetentionSelectionError::RetentionDowngrade`                                                                          | yes          |
| a canonical downgrade under `ScopeMapped`                             | `RetentionSelectionError::RetentionDowngrade`, raised by the boundary                                                  | yes          |
| an extension id selected under `DocumentNamed` or `ScopeMapped`       | `RetentionSelectionError::ExtensionPolicyNotSelectable` (registry under `DocumentNamed`, boundary under `ScopeMapped`) | yes          |
| a scope absent from the active mapping under `ScopeMapped`            | `RetentionSelectionError::ScopeNotMapped { scope }`, raised by the boundary on every write                             | yes          |
| a policy below the chain floor under `DocumentNamed` or `ScopeMapped` | `RetentionSelectionError::BelowChainFloor` (registry under `DocumentNamed`, boundary under `ScopeMapped`)              | yes          |

**Two error surfaces, because there are two decisions.** Registration fails with
`RetentionRegistryError` and cannot be reached from a write. Selection fails with
`RetentionSelectionError` and is reached on every write: the §R6 shape check
applies in every regime, and the downgrade and chain-floor comparisons apply
under `DocumentNamed` and `ScopeMapped`. An implementation MUST NOT collapse them into one type: a
caller that cannot tell a registration refusal from a selection refusal cannot
tell a misconfiguration from a rejected write.

`RetentionDowngrade` carries both ids **and both strengths**, so an operator
reading the refusal sees which policy was replaced and by what, rather than
having to resolve two ids to learn why. `ExtensionPolicyNotSelectable` carries
only the offending id, because an extension declares no canonical strength for a
floor comparison to report (RFC-0985 §C9.1), and it is raised whether or not a
stored predecessor exists.

`UnknownPolicy` deserves a note. It is the correct refusal and it is **still a
divergence** if another reader knows the id — which is why §R4 forbids an
extension policy from refusing. The refusal is right; the situation is avoided by
construction rather than handled.

## Implicit Assumptions Audit

| Assumption                                                          | Where Relied Upon | Blast Radius if False                                                                    | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------- | ----------------- | ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Every node in a chain resolves the same regime                      | §Selection        | two readers hold different state; RFC-0978 classes it HIGH                               | **Not enforced by this RFC, and not enforced by the substrate today.** `ChainId` keys `octo-ident`'s document _rows_, not this RFC's policy registry, whose map is keyed by `EpochRetentionPolicyId` (§R4); nothing binds a _regime_ to a chain. The binding is RFC-0985's `ChainGenesis`, which this RFC depends on and does not specify, so until it lands §Selection is a rule with no input. When it lands, the property is a consequence of genesis being agreed, not of `ChainId` existing. A node that cannot resolve the regime refuses |
| Every node knows every canonical policy                             | §R4               | a canonical id unknown to one reader refuses a write another admits                      | **Structural**: canonical ids are RFC-allocated, so a reader that does not implement one is not conformant. Not detectable at runtime, and stated rather than hidden                                                                                                                                                                                                                                                                                                                                                                            |
| A third party's extension policy declares its gaps honestly         | §R2, §R5          | a policy claims strength it does not deliver                                             | **Partly mitigated**: `does_not_protect_against` is required, and a `Refuses` claim in the extension range is refused at registration. An honest-looking declaration is still a declaration. ACCEPTED RISK: the registry checks the declaration, not the behaviour                                                                                                                                                                                                                                                                              |
| The stored document a policy reads is the document that was written | §R2               | a backend that rewrites history defeats every policy at once                             | **Not mitigated, and stated.** This is RFC-0983 §W8's storage-integrity assumption, inherited                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `ChainId` is a stable, agreed namespace                             | §Selection        | the fixed root moves, and every regime binding with it                                   | **Existing substrate for rows, not for regimes.** `octo-ident`'s chain namespacing keys the shipped storage's document rows, which is what makes a chain a usable root — but that is an implementation property, not a trait guarantee: the trait's **default** `register_in_chain` ignores its `_chain_id` argument and forwards to `register`, so a registry that does not override it is not chain-keyed at all. That a regime is _bound_ to a chain is RFC-0985's `ChainGenesis`, and this RFC adds no namespace concept of its own         |
| A chain's regime does not change silently                           | §Selection        | a history-bearing regime is replaced by one that forgets, and reuse becomes undetectable | **Answered by RFC-0985 §C7.6, and this RFC relies on it rather than specifying it.** A transition is a governance act recorded as an entry in the same chain; every record written before it is kept; what changes is what new writes must do. A chained record stays verifiable regardless of the policy in force when it was written                                                                                                                                                                                                          |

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
retention to make a reused epoch undetectable, and a holder under `ScopeMapped`
could reach the same weaker policy by naming a scope that governance maps to it.
§R5 forbids a downgrade below the declared strength floor under every regime in
which a document chooses its own policy — `DocumentNamed` and `ScopeMapped` —
comparing the policies the scopes resolve to.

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
4. _What is the defense?_ The root is `ChainId`, and a chain's regime is fixed
   by governance rather than parametrized per node. **An earlier revision of
   this item said `ChainId` is "already the registry's row key", which §R4
   contradicts** — the registry's `inner` is
   `BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>` and nothing
   else, so it is keyed by policy id and holds no chain configuration. A chain's
   configuration is `ChainParams` (RFC-0985 §C1), and that carrier — not the
   registry — holds the chain's fixed policy and its scope-to-policy mapping
   (§C10.4). The cost is that a new regime is an RFC amendment.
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
| reserved  | `ReportsOnly`        | **refused**  |
| reserved  | `Refuses`            | **refused**  |
| extension | `ReportsOnly`        | accepted     |
| extension | `Refuses`            | **refused**  |

**Behaviour vectors per canonical policy.** Each vector names a stored document
(or stored state), an incoming document, and the expected outcome of the
policy's pure `admit`; all four are exercised by
`crates/octo-ident/tests/tv_0984_canonical_policy_vectors.rs`.

| Vector    | Policy                | Stored state                                                              | Incoming document                                  | Expected outcome                                                              |
| --------- | --------------------- | ------------------------------------------------------------------------- | -------------------------------------------------- | ----------------------------------------------------------------------------- |
| TV-0984-1 | `METHOD_SET_ONLY`     | high-water `"envelope-sign" = 9`; derived method at epoch 9; ledger `[9]` | derived method at epoch 9; high-water lowered to 1 | `Admitted` (the other three refuse or mark this input)                        |
| TV-0984-2 | `DOCUMENT_HIGH_WATER` | high-water `"envelope-sign" = 9`; no derived methods; ledger `[]`         | high-water lowered to 5; no derived methods        | `Err(EpochEvicted { epoch: 9 })`                                              |
| TV-0984-3 | `APPEND_ONLY_LEDGER`  | no high-water entry; one Ed25519 method; ledger `[4, 7]`                  | derived method at epoch 7                          | `Err(EpochReused { epoch: 7 })`                                               |
| TV-0984-4 | `MARK_AND_REPORT`     | wrapping `DOCUMENT_HIGH_WATER` on TV-0984-2's input                       | same as TV-0984-2                                  | `AdmittedWithMark { mark: { epoch: 9, gap: RecordLoss } }`, strength `Marked` |

Each vector turns on what separates its policy from the other three: TV-0984-1's
input is `Admitted` only by `METHOD_SET_ONLY` (`ReportsOnly` / `Unretained`),
refused by `DOCUMENT_HIGH_WATER` and `APPEND_ONLY_LEDGER` and marked by
`MARK_AND_REPORT`; TV-0984-2 refuses the lowering `METHOD_SET_ONLY` and
`APPEND_ONLY_LEDGER` admit; TV-0984-3 refuses the reuse the two media with no
ledger input admit; TV-0984-4 converts `DOCUMENT_HIGH_WATER`'s refusal into a
`RecordLoss` mark at epoch 9 and delegates strength to the wrapped medium
(`Ledgered` when wrapping `APPEND_ONLY_LEDGER` on TV-0984-3's input, with an
`EvictedEpochReuse` mark at epoch 7).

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
3. `EpochRetentionPolicyRegistry` with the three registration refusals.
4. The four canonical policies.
5. `register` resolving the policy through the chain's regime.

### Phase 2: Regimes

6. `ChainFixed`, `DocumentNamed` and `ScopeMapped`. The strength floor is
   enforced under `DocumentNamed` by the registry and under `ScopeMapped` by the
   boundary, over the policy the scope resolves to; under `ChainFixed` the
   comparison is equal by construction and the floor is vacuous.
7. The document fields §R6 requires, and the corresponding growth of RFC-0983's
   `document_body` vector, which now carries fields 6 and 7 in every regime.

## Key Files to Modify

| File                                            | Change                                                      |
| ----------------------------------------------- | ----------------------------------------------------------- |
| `crates/octo-ident/src/registry.rs`             | `register` resolves the policy; the new error variants      |
| `crates/octo-ident-storage/src/did_registry.rs` | the boundary applies the resolved policy                    |
| a new module in `octo-ident`                    | the id, the trait, the registry, the canonical policies     |
| RFC-0983's `document_body` field list           | grows by §R6's two fields (indices 6 and 7) in every regime |

## Future Work

None. Every item this RFC registered is closed or settled in this revision:

- **A ledger substrate.** Landed: the persistent ledger, its append and read
  paths and the storage-backed `RetainedEpochsSource` are implemented in
  `crates/octo-ident-storage/src/did_registry.rs` and
  `crates/octo-ident/src/in_memory_did_registry.rs`, with migrations `v025`
  and `v026`.
- **Behaviour vectors per canonical policy.** Landed: TV-0984-1 through
  TV-0984-4 above are pinned and exercised by
  `crates/octo-ident/tests/tv_0984_canonical_policy_vectors.rs`.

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
that a document naming an extension id is refused whatever the
extension claims, in the regimes where a document chooses its own policy —
whether or not it has a stored predecessor. It also specifies the direction this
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
| 0.3.16  | 2026-12-18 | (Current) **RFC-0983's `document_body` vector is pinned and Future Work is closed.** §R6, §Implementation Phases and the Key Files row no longer call the document-level vector outstanding: RFC-0983 v0.10.0 publishes TV-0983-4 and TV-0983-5 over all eight fields, and RFC-0984's own Test Vectors pin fields 6 and 7. §Future Work is closed to None with the ledger substrate and the canonical-policy behaviour vectors recorded as landed. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 0.3.15  | 2026-12-18 | **The `RFC_CHAIN_NAMESPACES` count claim is corrected.** The selection section said the table `holds one namespace`; RFC-0010 v1.8 allocates a second namespace (`cipherocto-testnet`), so the sentence now says the table holds the chain-namespace tags and carries no configuration. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.14  | 2026-12-18 | **`RetentionSelectionError` allocates the absent-scope refusal.** The enumeration gains `ScopeNotMapped { scope }` for a document whose scope is absent from the active `ChainParams.retention_scope_policy` mapping under `ScopeMapped` (RFC-0985 §C10.4), and §Error Handling carries the row with its enforcement point: the storage boundary raises it on every write, including a first write. This closes the enum gap the RFC-0985 configuration-carrier implementation reported when it added the variant fail-closed. No existing refusal changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.3.13  | 2026-12-18 | **The canonical-policy behaviour vectors are published and the ledger substrate lands.** §Test Vectors replaces the outstanding paragraph with TV-0984-1 through TV-0984-4, one vector per canonical policy in the shape of a stored state, an incoming document and the expected outcome; §Future Work marks the ledger substrate and the behaviour vectors landed. No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.3.12  | 2026-12-16 | **Round-2 review findings are closed.** §R2's `admit` contract now binds `Indeterminate` to both `EnforcementClass` values and states that `ReportsOnly` never refuses an evaluated write, so the class declaration and the undecidable-input rule no longer contradict each other. §R4 adds `RetentionSelectionError::ExtensionPolicyNotSelectable { policy }` for a selection resolving to an extension id under `DocumentNamed` or `ScopeMapped`, raised on every write with or without a stored predecessor, so the first-write C9.2 refusal has a variant that needs no predecessor and no canonical strength; `RetentionDowngrade` is scoped to two canonical policies. §R6's regime table no longer requires `retention_high_water` to be empty under `ChainFixed`: the field is the document-carried state whenever `DOCUMENT_HIGH_WATER` is the policy in force, in every regime. the selection paragraph in §Error Handling states the shape check runs in every regime, §R4's heading and Phase 1 step say three registration refusals, and RFC-0985's round-2 fixes land alongside.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.11  | 2026-12-16 | **Round-1 review findings are closed.** §R2's `admit` MUST is corrected for the two `EnforcementClass` classes it contradicted: a `Refuses` policy returns `Err`, a `ReportsOnly` policy returns `AdmittedWithMark` rather than silently admitting a detected reuse, and the counter that no type declares is removed. §R4's registration refuses a reserved-band id with `ReservedPolicyId`, closing the band that lay outside the extension rule. `resolve_for_document` takes `regime`, `chain_floor_policy_id` and the selection shape §R6 requires, so `PolicyIdMismatch`, `InvalidSelection` and `BelowChainFloor` are reachable from the declared parameters; the chain floor of RFC-0985 §C1.3 is enforced under `DocumentNamed` by the registry and under `ScopeMapped` by the boundary on every write including a first write. §R6 pins the two document fields the body previously omitted: declaration indices 6 and 7, their DCS field ids, enum tags, `ScopeId` encoding, the `RetentionHighWater` table and the `RetentionMarkRecord` carrier for `AdmittedWithMark`. §Error Handling lists the new refusals, the registration truth table gains the reserved rows, and Design Goal G5 restates the unrepresentable-omission rule. The Status line is brought to the frontmatter's version, and RFC-0985's round-1 findings are fixed alongside.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.10  | 2026-12-11 | **The `Scope binding` row's downgrade risk is `mitigated`, not `none`.** The row names RFC-0985 §C10.4's carrier as the chain's configuration, and governance may publish a scope-to-policy binding that carries a weaker policy. The write-time floor refuses the write whose resolved policy would downgrade, so the risk is mitigated rather than absent. The sibling `Governance-mapped scope` row already said so, and two rows of one table gave different answers for one mechanism. Three sites that restate RFC-0985 §C9.2's refusal now carry the regimes where a document chooses its own policy: §R3's `strength()` doc comment, §R5's rules table, and Q3.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3.9   | 2026-12-11 | **§R5's floor is enforced in every regime where a document chooses its own policy, and the `ScopeMapped` gap is closed.** The v0.3.8 text declared the `ScopeMapped` floor unenforced and named the mission that would close it. That deferral is withdrawn: the mission was never filed, and `docs/BLUEPRINT.md` requires a gap to be closed by specifying the missing surface, not by pointing at work that does not exist. RFC-0985 §C10.4 now specifies the scope-to-policy mapping's carrier (`ChainParams.retention_scope_policy`), its authority (the chain's amendment path — root key, governance model, and `amendment_delay_epochs`) and its epoch binding (the active params at the current epoch, one read for both sides), so a boundary can enforce the floor. A scope absent from the mapping resolves to nothing and the write is refused. The withdrawal was also incomplete: seven sites still asserted the strength it withdrew. The §R4 doc comment, the `RetentionDowngrade` and `PolicyIdMismatch` docs, the Motivation table's scope rows, §Error Handling's downgrade row, §R5's downgrade paragraph, §Adversary Analysis's Decision 2 item 4 and Phase 2's item 6 now all state the floor per regime. `ChainFixed` remains vacuous by construction and is not a defect: the policy is the chain's and not the document's choice, and §C7.6 keeps every record written before a transition. A remaining §R2 citation to the registry's confinement is corrected to §R4.                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.3.8   | 2026-12-11 | **§R5's floor is enforced under `DocumentNamed` only, and the overclaim is withdrawn.** The v0.3.7 text said a boundary MUST enforce the floor under `ChainFixed` and `ScopeMapped`. That duty is unsatisfiable as written. Under `ChainFixed` both ids are the chain's, so the comparison is equal and can never refuse, and a boundary cannot repair it because §C3.1.1 makes `active` a function of the highest epoch at which it was resolved and requires a reader resolving a lower epoch to refuse rather than rewind - so the stored side cannot be resolved against the params in force at its own write. Under `ScopeMapped` the mapping the duty names has no carrier: RFC-0985's `ChainParams` carries no scope-to-policy field, §R4 confines this registry to the policy map, and §C10.3 defers the wiring to a mission that is not filed. §R5 now carries a per-regime table stating where the floor holds, where it is vacuous by construction, and where it applies and is unenforced. `ChainFixed`'s vacuity is not a defect: the policy is the chain's and not the document's choice, so the holder cannot weaken it, and §C7.6 keeps every record written before a transition. A rule refusing a chain-level weakening belongs at `amend_params` or `ChainParams` validation in RFC-0985, not at a per-write comparison here. `ScopeMapped` is declared as a residual with its specified solution named. An implementation MUST NOT treat a successful `resolve_for_document` return as evidence the floor was checked outside `DocumentNamed`. The registry confinement citation is corrected from §R2 to §R4, and two sites that said `ChainId` keys "the registry's rows" without naming which registry are qualified to `octo-ident`'s document rows.                                                                                                                                                                                        |
| 0.3.7   | 2026-12-11 | **§R5's floor has an enforcement point in every regime.** The v0.3.6 binding stated that `resolve_for_document` MUST refuse a supplied id contradicting the document, and claimed that closed the bypass in every regime. It does not: under `ChainFixed` the document carries no policy id (§R6 adds no field) and under `ScopeMapped` it carries a scope, while §R2 confines the registry to the policy map, so the registry holds neither the chain's fixed id nor governance's mapping and cannot compute the id the document carries. A caller passing the stored id as `incoming_policy_id` still passes the floor in those two regimes. §R4 now states that the method verifies the binding under `DocumentNamed` only, that `PolicyIdMismatch` is raised there only, and that the boundary MUST supply the regime-resolved ids and MUST itself enforce the floor under the other two regimes. §R5 gains a per-regime enforcement-point paragraph, and an implementation MUST NOT treat a successful `resolve_for_document` return as evidence the floor was checked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.3.6   | 2026-12-11 | **The supplied policy ids are bound to the documents.** The v0.3.5 widening let the caller pass `stored_policy_id` and `incoming_policy_id` as unbound values, so §R5's floor had no enforcement point: a caller passing the stored id as `incoming_policy_id` passed the floor unconditionally. §R4 now states the caller MUST supply the id the regime resolves and that the method MUST refuse a supplied id contradicting the document, and `RetentionSelectionError` gains `PolicyIdMismatch { supplied, document }` so the refusal is implementable. Under `ScopeMapped` the document names a scope and §R2 confines this registry to the policy map, so it cannot verify the mapping result and relies on the boundary's duty.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.3.5   | 2026-12-11 | **`resolve_for_document` can now reach §R5's floor under every regime.** The signature took only the two documents while its doc comment said the boundary resolved a scope "before calling this" and the floor then compared the two resolved policies. §R2 constrains the registry to hold the policy map and nothing else, so it holds no scope-to-policy mapping and cannot resolve a scope itself, and the signature carried no channel for the resolved ids — so `RetentionDowngrade` could not name them and §R5's floor was unreachable under `ScopeMapped`. The method now takes `stored_policy_id` and `incoming_policy_id`, supplied by the caller under every regime: the chain's and the document's own ids under `ChainFixed` and `DocumentNamed`, and governance's mapping result under `ScopeMapped`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.3.4   | 2026-12-11 | **The regime discriminants are pinned, and the audit row carries the trait-default caveat.** `BindingRegime` is now `#[repr(u8)]` with explicit 1-based discriminants `ChainFixed = 1`, `DocumentNamed = 2`, `ScopeMapped = 3`, matching the DCS enum tags RFC-0985 §C4.1.3 pins inside the amendment-context preimage, so a reader implementing from this RFC alone can encode `ChainParams.retention_regime` without consulting RFC-0985. The §Implicit Assumptions row that read "chain namespacing is already the row key" — the same claim R2-0984-07 flagged at a second site, restated in words the claim-sweep guard did not match — now carries the trait-default caveat: the shipped storage keys rows on `ChainId`, but the trait's default `register_in_chain` ignores its `_chain_id` argument, so chain-keying is an implementation property and not a trait guarantee. The restated phrasing is registered in `scripts/lint-claim-sweeps.py` so the next restatement in those words is caught.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.3.3   | 2026-12-11 | **Six round-2 findings are closed.** `BindingRegime` is now declared in §Selection as the enum RFC-0985 restates, and this RFC's declaration is stated as normative for both documents, so a reader of RFC-0984 alone can tell the regimes are enum variants. §Determinism Requirements names `retained_epochs` as the fourth input and states it is agreed state read from RFC-0985 §C7's chained records, which is what makes the MUST satisfiable for `APPEND_ONLY_LEDGER`. The field's source is named: RFC-0985 §C7's per-identity ledger owns the record and the storage boundary supplies the slice, with the tree's current status — no such record exists in `crates/` — recorded as status alongside the specified solution, and an unreadable ledger refused rather than passed as an empty slice. §R5's floor is widened from `DocumentNamed` to every regime, the comparator under `ScopeMapped` is `RetentionStrength` over the policy the scope resolves to, a mapping that would downgrade is refused at the write rather than at the mapping table, and the options table's "Downgrade risk: none" is corrected. §R3's declared-gaps column is unconditional: `APPEND_ONLY_LEDGER` declares `RecordLoss`, `HolderMisreporting` and `WholeChainRewrite` whatever supplies the ledger, `MARK_AND_REPORT` returns a precomputed union of every canonical medium's gaps rather than a delegated slice plus a conditional append, and `DOCUMENT_HIGH_WATER` declares `WholeChainRewrite` because the mark is in the signed body and a chain rewritten from genesis re-signs it.                                                                                                                                                                                                                                                                                                                                                                         |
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

| RFC      | Relationship                                                                                                                                |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0985 | The configuration carrier: binds the regime to a chain at genesis, owns the ledger's authority, and answers this RFC's Q1 to Q5             |
| RFC-0983 | The write path whose epoch rules this seam parametrizes; its E4 is what this RFC answers, and its `document_body` grows by §R6's two fields |
| RFC-0979 | The epoch discipline whose satisfiability depends on retention                                                                              |
| RFC-0978 | The replicated apply contract whose divergence rule constrains what a refusing policy may be                                                |
| RFC-0976 | Rule G7's mark-keep-report posture, which `MARK_AND_REPORT` adopts                                                                          |
| RFC-0010 | The `ChainId` namespace this RFC uses as its fixed root                                                                                     |
