---
title: "RFC-0984: The Epoch Retention Policy Seam"
status: Draft
version: 0.2.0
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

Draft (2026-12-11), v0.2.0.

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

| Goal | Target                                                                              | Metric                                                    |
| ---- | ----------------------------------------------------------------------------------- | --------------------------------------------------------- |
| G1   | No retention mechanism is a central decision                                        | A third party ships a policy without editing a core crate |
| G2   | A policy that can refuse an agreed write is evaluable from agreed state alone       | The registry refuses to register one that is not          |
| G3   | The selection of a policy cannot make two readers of one chain hold different state | Every regime binds through the chain                      |
| G4   | A policy cannot claim more than it delivers                                         | `does_not_protect_against` is a required declaration      |
| G5   | A deployment starts with working behaviour and no configuration                     | A default regime is bound for an unconfigured chain       |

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

| Where                                    | Shape                                                                                                                                                                                               |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `octo-scope::ScopeKind`                  | `u16` newtype; canonical `0x0001..=0x0003`, reserved `0x0004..=0x00FF`, extension `0x0100..=0xFFFF`; `is_canonical` / `is_extension` / `is_reserved`                                                |
| `octo-ident::AlgorithmRegistry`          | UUIDv5 typed discriminator + `trait SignatureAlgorithm` + `RwLock<BTreeMap>`; a duplicate id is refused **even when byte-identical**                                                                |
| `octo-coordinator-types::ElectionPolicy` | `GovernanceModelId(u16)` + `GovernanceRegistry`; _"The extension point. A third party implements this and registers it under an id in the extension namespace; no edit to this crate is required."_ |
| `octo-policy` kind traits                | six traits, each carrying `kind_uuid`, `policy_hash`, `body`, `execution_class`                                                                                                                     |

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
5. **Storage boundary** — `DidRegistry::register`, which resolves the policy and
   applies it. Stateless with justification: it evaluates, it does not decide
   policy.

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

| Role             | Identifier                  | Authority Scope             | Lifecycle                                           | Source/Ref                 |
| ---------------- | --------------------------- | --------------------------- | --------------------------------------------------- | -------------------------- |
| Policy author    | `EpochRetentionPolicyId`    | ship one behaviour          | permanent; an id is never reassigned                | this RFC §R1               |
| Registry         | the process's registry      | none — it enforces          | stateless with justification: a validating function | this RFC §R4               |
| Chain governance | `ChainId`                   | bind one chain to a regime  | governance-bounded                                  | RFC-0010's chain namespace |
| Identity holder  | canonical DID from root key | name a policy, own document | key-bound                                           | RFC-0976 B1, Rule G1       |
| Storage boundary | `DidRegistry::register`     | none — it evaluates         | stateless with justification: a validating function | RFC-0983 §W4               |

## Specification

### System Architecture

```mermaid
graph TB
    C[ChainId<br/>fixed root] -->|binds| R[Binding regime<br/>closed, RFC-allocated]
    R -->|chain-fixed| P1[Policy named by the chain]
    R -->|document-named| P2[Policy named in the document<br/>signed, monotone]
    R -->|scope-mapped| P3[Scope named in the document<br/>governance maps it]
    P1 --> REG[EpochRetentionPolicyRegistry]
    P2 --> REG
    P3 --> REG
    REG -->|resolve by id| B[Storage boundary<br/>register]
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

Four canonical policies ship in the tree, so a deployment starts with working
behaviour:

| Id                    | Medium                             | Enforcement   | Declared gaps                                          |
| --------------------- | ---------------------------------- | ------------- | ------------------------------------------------------ |
| `METHOD_SET_ONLY`     | the method set                     | `ReportsOnly` | `EvictedEpochReuse`, `RecordLoss`                      |
| `DOCUMENT_HIGH_WATER` | a per-purpose mark on the document | `Refuses`     | `RecordLoss`                                           |
| `APPEND_ONLY_LEDGER`  | a ledger outside the document      | `Refuses`     | `HolderMisreporting`, if the ledger is holder-supplied |
| `MARK_AND_REPORT`     | any of the above                   | `ReportsOnly` | whatever the medium it wraps declares                  |

`METHOD_SET_ONLY` is today's behaviour, declared honestly rather than left
implicit. `DOCUMENT_HIGH_WATER` is the option RFC-0983's author was tempted to
make the answer; it is one policy among four. `MARK_AND_REPORT` adopts
RFC-0976 Rule G7's posture and wraps a medium, so it is an outcome modifier
rather than a medium of its own.

### R4 — the registry enforces two declarations

```rust
pub struct EpochRetentionPolicyRegistry {
    inner: RwLock<BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>>,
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
this substrate — `octo-ident`'s `register_in_chain` / `resolve_in_chain` and
`ChainId` already key the registry's rows. Nothing below the chain can change
what the chain says, so the regress stops.

**The chain is the agreed namespace; it is not yet a configuration root.** An
earlier revision left that sentence standing alone, and it read as a readiness
claim: it is true that `ChainId` keys the registry's rows, and it is false that
anything binds a regime to a chain today. `RFC_CHAIN_NAMESPACES` holds one
namespace and carries no configuration. What binds a regime to a chain is
RFC-0985's `ChainGenesis`, which this RFC depends on and does not itself specify.
Without it, this section's selection is a rule with no input.

**The regimes are a closed, RFC-allocated set**, because a regime decides how
agreed state is read and must therefore be known to every reader:

| Regime           | Meaning                                                      |
| ---------------- | ------------------------------------------------------------ |
| `CHAIN_FIXED`    | The chain names one policy. No per-document choice.          |
| `DOCUMENT_NAMED` | The document names the policy. The id is in the signed body. |
| `SCOPE_MAPPED`   | The document names a scope; governance maps scope → policy.  |

A third party ships **policies**, not regimes. A new regime is an RFC amendment,
which is the same allocation discipline §R4 applies to refusing policies.

**A default is not a pick, and an unconfigured chain has no default.** An
earlier revision bound an unconfigured chain to `CHAIN_FIXED` +
`DOCUMENT_HIGH_WATER` so that a deployment started with working behaviour. That
binding is withdrawn: RFC-0985 §C11 specifies that an unconfigured chain
**refuses** writes with `UnconfiguredChain`, and that genesis names the regime.
The built-in policies remain — shipping four of them is a toolbox — but binding
one to a chain is configuration, and configuration is bound at genesis. A chain
whose genesis material omits a regime is a configuration error at the point where
RFC-0985 says configuration belongs, not a working deployment with a default.

### R5 — the document-named regime does not permit a downgrade

Under `DOCUMENT_NAMED`, a write MUST NOT move a document to a policy of lower
declared strength than the one it replaces. Without this, a holder could publish
under `APPEND_ONLY_LEDGER`, then switch to `METHOD_SET_ONLY` and reuse an
evicted epoch undetectably — the silent failure RFC-0979's R3 names.

Strength is a small ordered enum declared per canonical policy by this RFC. A
third party's extension policy declares its own, and the registry records the
claim. RFC-0985 §C9 resolves what that claim is worth: an extension id has **no
canonical strength**, the floor compares canonical strengths only, and moving to
an extension id from a canonical refusing policy is refused as a downgrade
whatever strength the extension declares. An unreviewed claim cannot raise a
floor.

### R6 — the interaction with RFC-0983's signed body

Under `DOCUMENT_NAMED` and `SCOPE_MAPPED`, the named id or scope is a document
field, so it MUST be covered by RFC-0983's `document_body`. RFC-0983 states that
its document-level vector is outstanding and that its encoding covers every field
of the document; **this RFC adds a field to that list**, and RFC-0983's
outstanding vector grows accordingly. A field the body omits is a field an
attacker may alter without invalidating the proof.

Under `CHAIN_FIXED`, no field is added and RFC-0983's body is unchanged.

### Determinism Requirements

A policy's `admit` MUST be a pure function of its `EpochAdmissionInput`. No wall
clock, no randomness, no I/O beyond the input the boundary supplies. Two readers
with the same stored document, the same incoming document and the same resolved
policy MUST reach the same outcome.

A policy MUST NOT consult a clock. RFC-0975 records that a proof's validity is
bound to its context rather than to a clock, and a retention decision that read a
clock would make two readers disagree for reasons no entry explains.

### Error Handling

| Condition                              | Refusal                                | Fail-closed? |
| -------------------------------------- | -------------------------------------- | ------------ |
| duplicate id                           | `DuplicatePolicy`                      | yes          |
| extension-range id declaring `Refuses` | `ExtensionCannotRefuse`                | yes          |
| id not registered                      | `UnknownPolicy`                        | yes          |
| a rule violated by the admission input | the policy's own `EpochRetentionError` | yes          |
| a downgrade under `DOCUMENT_NAMED`     | `RetentionDowngrade`                   | yes          |

`UnknownPolicy` deserves a note. It is the correct refusal and it is **still a
divergence** if another reader knows the id — which is why §R4 forbids an
extension policy from refusing. The refusal is right; the situation is avoided by
construction rather than handled.

## Implicit Assumptions Audit

| Assumption                                                          | Where Relied Upon | Blast Radius if False                                                                    | Mitigation / Status                                                                                                                                                                                                                                                |
| ------------------------------------------------------------------- | ----------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Every node in a chain resolves the same regime                      | §Selection        | two readers hold different state; RFC-0978 classes it HIGH                               | **Enforced by construction**: the regime is keyed by `ChainId`, which already keys the registry's rows. A node that cannot resolve the regime refuses                                                                                                              |
| Every node knows every canonical policy                             | §R4               | a canonical id unknown to one reader refuses a write another admits                      | **Structural**: canonical ids are RFC-allocated, so a reader that does not implement one is not conformant. Not detectable at runtime, and stated rather than hidden                                                                                               |
| A third party's extension policy declares its gaps honestly         | §R2, §R5          | a policy claims strength it does not deliver                                             | **Partly mitigated**: `does_not_protect_against` is required, and a `Refuses` claim in the extension range is refused at registration. An honest-looking declaration is still a declaration. ACCEPTED RISK: the registry checks the declaration, not the behaviour |
| The stored document a policy reads is the document that was written | §R2               | a backend that rewrites history defeats every policy at once                             | **Not mitigated, and stated.** This is RFC-0983 §W8's storage-integrity assumption, inherited                                                                                                                                                                      |
| `ChainId` is a stable, agreed namespace                             | §Selection        | the fixed root moves, and every regime binding with it                                   | **Existing substrate**: `octo-ident`'s chain namespacing is already the row key. This RFC adds no new namespace concept                                                                                                                                            |
| A chain's regime does not change silently                           | §Selection        | a history-bearing regime is replaced by one that forgets, and reuse becomes undetectable | **Open.** §Open Questions, Q2. A regime transition is a governance act with a history consequence this RFC does not specify                                                                                                                                        |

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

**Policy downgrade.** A holder under `DOCUMENT_NAMED` could weaken its own
retention to make a reused epoch undetectable. §R5 forbids a downgrade below the
declared strength floor.

**An unknown policy is a divergence, not just a refusal.** Stated in §Error
Handling and closed by §R4's registration rule rather than handled at runtime.

**A policy that claims more than it delivers.** `does_not_protect_against` is
required, and the registry refuses a `Refuses` claim in the extension range. The
registry checks the declaration, not the behaviour; an honest-looking false
declaration passes.

**A regime transition can lose history.** Switching a chain from a
history-bearing regime to one that forgets makes prior reuse undetectable. Q2.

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
5. _What is the residual?_ A chain that changes regime loses history; Q2.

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

6. `CHAIN_FIXED`, `DOCUMENT_NAMED` with §R5's strength floor, `SCOPE_MAPPED`.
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
on a reader's behalf by whoever wrote the fallback, and every precedent
RFC-0985 surveyed refuses rather than defaults.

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
downgrade whatever the extension claims.

**Q4 — who owns a ledger. Answered: the identity's root key writes it, so the
holder is not an authority.** RFC-0985 §C7.4 routes ledger writes through
RFC-0983's authorized write, authorized by the identity's root key, and refuses a
record that does not verify against it at the storage boundary. Whoever holds the
storage does not decide what it contains. Where the ledger physically lives is
RFC-0985's own Q3 and is a deployment choice, not a policy question.

**Q5 — whether `SCOPE_MAPPED` needs a new scope kind. Answered: a canonical one
is allocated.** RFC-0985 §C10 allocates `ScopeKind::IDENTITY = 0x0004`, in the
canonical band, with the subject being the identity's canonical hash. An
extension-range scope kind would not be agreed state, which is the constraint §R4
already applies to policy ids.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.2.0   | 2026-12-11 | **RFC-0985 answers all five open questions, and the default binding is withdrawn.** §Selection no longer binds an unconfigured chain to `CHAIN_FIXED` + `DOCUMENT_HIGH_WATER`: RFC-0985 §C11 specifies that an unconfigured chain refuses. The readiness claim in §Selection is corrected — `ChainId` keys the registry's rows and nothing binds a regime to a chain until RFC-0985's `ChainGenesis` exists, so the selection was a rule with no input. `RetentionGap` gains `WholeChainRewrite`, because chaining detects a rewrite of any earlier record and not a rewrite of every record. §R5's extension-strength paragraph now carries RFC-0985 §C9's answer. The four types the trait's signatures name and no code block declared — the admission input, the admission outcome, the retention error and the retention mark — are declared, and the outcome enum no longer carries a `Refused` variant that contradicted the trait's `Result` signature. |
| 0.1.0   | 2026-12-10 | Initial draft. Specifies the retention policy seam: the id namespace, the trait with required capability declarations, the registry with both registration refusals, four canonical policies, the chain-rooted regime set, the document-named regime's strength floor, and the RFC-0983 body interaction                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

## Related RFCs

| RFC      | Relationship                                                                                                                    |
| -------- | ------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0985 | The configuration carrier: binds the regime to a chain at genesis, owns the ledger's authority, and answers this RFC's Q1 to Q5 |
| RFC-0983 | The write path whose epoch rules this seam parametrizes; its E4 is what this RFC answers, and its `document_body` grows by §R6  |
| RFC-0979 | The epoch discipline whose satisfiability depends on retention                                                                  |
| RFC-0978 | The replicated apply contract whose divergence rule constrains what a refusing policy may be                                    |
| RFC-0976 | Rule G7's mark-keep-report posture, which `MARK_AND_REPORT` adopts                                                              |
| RFC-0010 | The `ChainId` namespace this RFC uses as its fixed root                                                                         |
