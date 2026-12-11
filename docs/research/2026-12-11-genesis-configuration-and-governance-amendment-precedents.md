# Research: Genesis Configuration, Governance Amendment, and History Retention Precedents

**Date:** 2026-12-11
**Status:** Complete — informs the configuration-carrier RFC that follows it
**Scope:** six external systems with shipped answers to the four questions the
tree's open RFCs currently leave to prose: where a chain-level setting lives,
how a governance proposal carries the thing it decides, what turns an approved
decision into an applied one, and what a retained history must commit to.

---

## Executive Summary

RFC-0979, RFC-0983 and RFC-0984 each reach a point where a decision must be
**carried by an artifact** rather than asserted in prose: which retention regime
a chain runs, what a governance decision actually changes, who applies it, and
what a retained epoch record must commit to. The tree has the substrate for all
four — a chain namespace table, a proposal state machine whose terminal state is
`Executed`, a mission descriptor specified in an Accepted RFC, and an epoch
clock with a reserved zero — but no artifact carries the decisions.

This is a research report, so it surveys what is already shipped outside the tree
and derives a solution shape for each surface. The findings are unusually
convergent: four independent systems independently arrived at the same four
invariants.

| #   | Invariant                                                                                              | Who ships it                                                           |
| --- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------- |
| I1  | A privileged write is refused unless the caller's authority matches a value fixed at genesis           | Cosmos SDK `MsgUpdateParams` + `Authority`                             |
| I2  | The proposal's identity is a hash over everything that determines its outcome                          | OpenZeppelin `hashProposal`; Polkadot `proposal_hash(call, threshold)` |
| I3  | An approved decision is applied at a declared boundary, by an executor that holds no independent power | Governor `queue`/`execute` + timelock; Polkadot `PendingConfigs`       |
| I4  | A retained history commits to its own past, so a rewrite or a fork is detectable rather than invisible | CONIKS signed tree roots; RFC 9162 consistency proofs                  |

The recommendation is a single configuration-carrier RFC that specifies all four
surfaces at once, because they are one mechanism: **a setting is written at
genesis, amended by a payload-carrying proposal, applied by an executor at an
epoch boundary, and recorded in a history that chains to its predecessor.**
Splitting them across four RFCs would produce four half-mechanisms, each
unusable alone — which is the failure mode RFC-0984's open questions currently
sit in.

**Create Use Case? No — skip directly to RFC.** The BLUEPRINT flow is
Research → Use Case → RFC → Mission, and the Use Case layer exists to decide
_whether_ a capability is worth specifying. That decision is already made: the
tree's Accepted RFCs assume these carriers exist. What is missing is the
specification and then the code, so the next artifact is the RFC.

---

## Problem Statement

Four surfaces are specified in intent and absent in artifact. Each is stated
below with its measured current status and the RFC that intends it. Per the
source-of-truth principle, source code is authoritative for current state and an
RFC is authoritative for intended state where no code exists; a requirement with
no carrier is the RFC doing its job, not a defect in the tree.

### Surface A — where a chain-level setting lives

RFC-0984 selects a retention regime through `ChainId → binding regime →
EpochRetentionPolicyId`. The chain is the root of that selection, so _something_
must bind a regime to a chain. RFC-0984 calls the chain "the agreed namespace in
this substrate", which is true for row keying and misleading about readiness.

Measured: `RFC_CHAIN_NAMESPACES` is a one-entry table
(`crates/octo-ident/src/chain.rs`), and a search for `chain_genesis`,
`ChainGenesis`, `ChainConfig` and `GenesisConfig` across `crates/` returns
nothing. No artifact binds any setting to any chain.

### Surface B — what a governance decision changes

`GovernanceProposal` (`crates/octo-governance-core/src/proposal.rs`) carries
`proposal_id`, `issuer`, `decision: DecisionType`, `state`, a voting window and
two tallies. It has **no payload field**. `DecisionType::PolicyModification`
exists, so a decision can _name_ a policy change while carrying no statement of
what the change is. `proposal_id` is a monotonic `u64` per issuer, so two
proposals with identical content and different ids are indistinguishable from
two proposals with different content.

### Surface C — what applies an approved decision

`ProposalState::Executed` exists and `can_transition_to` permits
`Approved → Executed`. Every caller of `can_transition_to` for this type is a
test assertion. No code path transitions a proposal into `Executed`, and no
executor exists in `octo-governance` or `octo-network::mon::governance`. A
decision can be approved and then nothing happens, which is the definition of a
gate that cannot fail.

### Surface D — mission-scoped settings

RFC-0855 §2.2 specifies `MissionDescriptor` with `mission_id`,
`descriptor_version`, `mission_type`, `creation_epoch`, `governance_model`,
`cryptographic_suite`, `mission_root`, `max_participants`, `min_participants`,
`ttl_epochs` and `flags`, with a fixed canonical serialization order. RFC-0855
§3.3 specifies mission genesis, and §7 specifies the genesis-secret derivation
implemented as `derive_genesis_secret` in
`crates/octo-network/src/mon/keys.rs`.

So the mission-scoped carrier is **already normative in an Accepted RFC**. The
gap is that no artifact implements it: a search for `MissionCreation`,
`MissionConfig`, `mission_manifest` and `MissionGenesis` across `crates/`
returns nothing, and `derive_genesis_secret` has no caller outside `#[cfg(test)]`.
A short-lived mission therefore cannot be configured at creation, because the
thing that would be configured does not exist in code.

### Surface E — what a retained history commits to

RFC-0984's `APPEND_ONLY_LEDGER` needs a persistence surface, and RFC-0979's Q2
records that the unit of `revoked_at` is undefined. Both reduce to one question:
**what does a retained record commit to, and against what does a verifier place
a signature?**

### Surface F — the unit of `revoked_at`

RFC-0979 R3 defines the record's home and not its unit. Until the unit is
defined, a verifier cannot decide whether a signature was valid when it was
made. The tree's only agreed time base is the epoch clock:
`crates/octo-time/src/epoch.rs` defines `RESERVED_EPOCH = 0` and
`FIRST_EPOCH = 1`, and `EpochReading` carries an optional bounded real-time
window, which means an epoch is _not_ a wall-clock instant but an index with a
window.

---

## Research Scope

**Included:**

- Where a chain-level setting lives, how it is initialized, and how it is amended.
- How a governance proposal carries its payload, and what its identity covers.
- What applies an approved decision, and when.
- What a retained key history must commit to, and what proves it was not rewritten.
- The unit against which a revocation is recorded.

**Excluded:**

- Consensus, staking, token economics and slashing — no surface in this report
  touches them, and the grand-design economics are specified elsewhere.
- The cryptographic primitives themselves. Every recommendation reuses an
  existing tree primitive; nothing here proposes new cryptography.
- The DID document _shape_. That is mission 0010's scope, and this report does
  not reopen it.
- Multi-chain bridging and cross-chain identity. Out of scope until a second
  chain namespace exists.

---

## Findings

### Cosmos SDK — the module-params pattern

**What it ships.** Most Cosmos modules expose a `Params` struct: on-chain
configuration that "is intentionally stable: they only change through
governance, not through user transactions" ([Modules][cosmos-modules]). The
amendment path is a privileged message, `MsgUpdateParams`, carrying an
`Authority` field; the message server refuses the call unless the authority
matches the one the keeper was constructed with, and the message's signer
annotation is the `authority` field itself ([Counter walkthrough][cosmos-counter]).
The authority is "set to the governance module address at genesis"
([Module design considerations][cosmos-design]) — the governance module calls
parameter-update methods on other modules, which is why the keeper stores the
address and the `MsgServer` checks it.

Genesis is four functions per module — `DefaultGenesis`, `ValidateGenesis`,
`InitGenesis`, `ExportGenesis` — and `BaseApp` calls each `InitGenesis` during
`InitChain` to populate state from `genesis.json` ([Modules][cosmos-modules]).
Chain-level consensus parameters live in `x/consensus`, which also supports
`AuthorityParams` so governance can change the authority address itself without
a software upgrade.

Two details matter for this tree. First, `MsgUpdateParams` requires **all**
parameters to be supplied, not a delta — the note is explicit in the
`cosmos.gov.v1` schema ([Buf docs][cosmos-buf]). Second, a module can reject a
bad update on its own terms: the counter module's `SetParams` validates before
writing, and signing `update-params` with a user key always fails with
`ErrInvalidSigner` because there is no direct CLI path
([Run, test and configure][cosmos-run]).

**What to adopt.** A params type per configuration surface, with four genesis
functions; an authority value fixed at genesis and checked on every amendment;
whole-value replacement rather than deltas; validation at the write, before
storage.

**What not to copy.** The Cosmos authority is an _address_ in a module account
system the tree does not have. The tree's authority is a root key over a DID
document, which is what RFC-0983 already establishes. The transferable part is
the _shape_ — a stored authority, checked at the write, fixed at genesis — not
the address.

**Sources:** [Modules][cosmos-modules] · [Module design considerations][cosmos-design] · [Counter walkthrough][cosmos-counter] · [Run, test and configure][cosmos-run] · [cosmos.gov.v1 schema][cosmos-buf]

[cosmos-modules]: https://cosmos-docs.mintlify.app/sdk/latest/learn/concepts/modules
[cosmos-design]: https://docs.cosmos.network/sdk/latest/guides/module-design/module-design-considerations
[cosmos-counter]: https://docs.cosmos.network/sdk/latest/tutorials/example/04-counter-walkthrough
[cosmos-run]: https://cosmos-docs.mintlify.app/sdk/latest/tutorials/example/05-run-and-test
[cosmos-buf]: https://buf.build/cosmos/cosmos-sdk/docs/main:cosmos.gov.v1

### OpenZeppelin Governor + Timelock — the payload-carrying proposal

**What it ships.** "A proposal is a sequence of actions that the Governor
contract will perform if it passes. Each action consists of a target address,
calldata encoding a function call, and an amount of ETH to include"
([Governance setup][oz-gov]). The proposal's identity is derived, not assigned:
`hashProposal(targets, values, calldatas, descriptionHash)` is the keccak of the
ABI-encoded arrays, and the description hash is itself the keccak of the
description string ([Governor API][oz-api], [IGovernor.sol][oz-igovernor]).

The lifecycle is `propose` → vote → `queue` → `execute`. `queue` is the
timelock step; `execute` "requires the quorum to be reached, the vote to be
successful, and the deadline to be reached". Both take the **entire** proposal
parameters, not just the id — which is what makes the identity check meaningful:
the executor recomputes the id from the payload and cannot be handed a different
payload under an approved id.

The executor is separable and deliberately powerless outside execution:
`_executor()` "may be different from the Governor's own address, for example it
could be a timelock", and "the executor is only able to invoke these functions
during the execution of the governor's `execute` function, and not under any
other circumstances" ([Governor.sol][oz-governor]). The reason for a timelock is
stated plainly: "This allows users to exit the system if they disagree with a
decision before it is executed" ([Governance setup][oz-gov]).

**What to adopt.** The payload is part of the proposal, and the proposal's
identity is a hash over everything that determines the outcome. The executor
re-derives identity from the payload at execution time. The executor holds no
power outside a successful execution.

**What not to copy.** Targets and calldatas are EVM-specific. The tree's
equivalent is a typed payload — a params value for a configuration surface —
not an opaque call. Opaque calldata would make a proposal's effect unreviewable
without a chain to simulate it against, which is the opposite of what a
pre-production tree wants.

**Sources:** [Governance setup][oz-gov] · [Governor API][oz-api] · [IGovernor.sol][oz-igovernor] · [Governor.sol][oz-governor]

[oz-gov]: https://docs.openzeppelin.com/contracts/5.x/governance
[oz-api]: https://docs.openzeppelin.com/contracts/5.x/api/governance
[oz-igovernor]: https://github.com/OpenZeppelin/openzeppelin-contracts/blob/master/contracts/governance/IGovernor.sol
[oz-governor]: https://github.com/OpenZeppelin/openzeppelin-contracts/blob/master/contracts/governance/Governor.sol

### Polkadot — the boundary at which an amendment applies, and a bug worth inheriting

**What it ships.** The configuration pallet "is responsible for managing all
configuration of the parachain host in-flight" and "provides a central point for
configuration updates to prevent races between configuration changes and
parachain-processing logic". The invariant is explicit: "Configuration can only
change during the session change routine, and as this module handles the session
change notification first it provides an invariant that the configuration does
not change throughout the entire session"
([Configuration pallet][dot-config]).

The mechanism is a pending/active pair. `PendingConfigs` is "a list of
configuration changes, each with a session index at which it should be applied",
sorted ascending and bounded to at most two entries. Setters accept calls "only
from governance origins" and route through `schedule_config_update`
([configuration.rs][dot-config-rs]). Changes made in the same session fold
together in the order made, and only the final pending configuration is applied
when the scheduled session is reached.

The second lesson is a bug fix, and it is the more valuable one.
`pallet-collective` "identified a proposal by the hash of the proposed call. The
`threshold` passed to `propose` was stored alongside the proposal but was not
part of its identity, so a given call could only be under consideration with one
threshold at a time." PR #13259 makes the threshold part of the identity: the
hash is now derived from the SCALE encoding of `(call, threshold)`
([pallet-collective #13259][dot-collective]). The PR's own `try_state` check
then asserts that every stored proposal hash equals
`proposal_hash(call, threshold)` — the storage is checked against the
derivation, not trusted.

**What to adopt.** Two things. First, an amendment does not apply when it is
approved; it applies at a declared boundary, and the boundary is what makes the
configuration constant across an interval. Second — and this is the sharp one —
**the proposal identity must cover every input that changes the outcome.** A
threshold that is stored beside a proposal but excluded from its identity is a
latent ambiguity, and the fix was to widen the derivation and then assert the
storage against it.

**What not to copy.** The root origin and the session-boundary machinery are
consensus-layer constructs. The tree's boundary is the epoch, which
`octo-time` already models with a registry and a reserved zero.

**Sources:** [Configuration pallet][dot-config] · [configuration.rs][dot-config-rs] · [pallet-collective #13259][dot-collective]

[dot-config]: https://paritytech.github.io/polkadot-sdk/book/runtime/configuration.html
[dot-config-rs]: https://docs.rs/polkadot-runtime-parachains/25.0.0/src/polkadot_runtime_parachains/configuration.rs.html
[dot-collective]: https://github.com/paritytech/polkadot-sdk/pull/13259

### CONIKS — the history that commits to its own past

**What it ships.** "At regular time intervals, or epochs, the identity provider
generates a non-repudiable 'snapshot' of the directory by digitally signing the
root of the Merkle tree. We call this snapshot a signed tree root (STR). […] Each
STR includes the hash of the previous STR, committing to a linear history of the
directory" ([CONIKS][coniks]).

The consequence is the property the tree needs: "if an identity provider ever
equivocates by creating a fork in its history, the provider must maintain these
forked hash chains for the rest of time […]. Otherwise, clients will immediately
detect the equivocation when presented with an STR belonging to a different
branch of the hash chain." Auditors store only the current STR — "a small,
constant amount of data (less than 1 kB)" — because the chain commits to the
whole history.

Verification is two steps in a fixed order: confirm the STR is correctly signed,
then confirm the embedded previous-epoch hash matches what the auditor saw
previously. "If they do not match, the provider has generated a fork in its STR
history." ([CONIKS][coniks])

An independent implementation confirms the same shape: a key server that
"signs and publishes the tree root (STR). Key changes are incorporated in
batches, and a new STR is published every epoch", with the property that "if a
key server presents a split-world view to two parties, it has to maintain this
equivocation forever" ([Proton Key Transparency analysis][proton-kt]). A
third-party monitor needs only to verify the tree roots and that they are
correctly chained across epochs; divergence is "non-repudiable proof of bad
server behaviour" — with the caveat that this "requires a large network of
monitors, or users that can gossip and compare tree roots".

**What to adopt.** An epoch record commits to its predecessor's hash. Retention
is then a _chain_, and a reader holding one record can detect a rewrite of any
earlier record without holding the earlier records. Verification order matters:
signature first, then linkage.

**What not to copy.** The Merkle prefix tree and the provider-owns-the-directory
model. The tree's authority is a root key over a DID document, not a provider
over a directory, and RFC-0984's `RetentionGap` declaration exists precisely so
that a policy states what it does _not_ protect against rather than implying
transparency guarantees it cannot keep. The transfer is the chaining invariant,
not the data structure.

**Sources:** [CONIKS (ePrint 2014/1004)][coniks] · [Proton Key Transparency analysis][proton-kt] · [Fake key attack detection][fakekey]

[coniks]: https://eprint.iacr.org/2014/1004.pdf
[proton-kt]: https://ethz.ch/content/dam/ethz/special-interest/infk/inst-infsec/appliedcrypto/education/theses/_Master_Thesis_Thore_Goebel_Proton_Key_Transparency.pdf
[fakekey]: https://arxiv.org/html/2210.09940v1

### RFC 9162 — the proof that a log was not rewritten

**What it ships.** Certificate Transparency v2.0 is "a single, append-only
Merkle Tree of submitted certificate and precertificate entries", where "the
append-only property of each log is achieved using Merkle Trees, which can be
used to efficiently prove that any particular instance of the log is a superset
of any particular previous instance"
([RFC 9162][rfc9162]).

The artefacts are typed and registered: `signed_tree_head_v2 (0x0104)`,
`consistency_proof_v2 (0x0105)`, `inclusion_proof_v2 (0x0106)`, with
`0x0000–0x00FF` reserved for the predecessor, `0x0107–0xDFFF` unassigned,
`0xE000–0xEFFF` experimental and `0xF000–0xFFFF` private use. An STH carries a
log id, a tree head (timestamp, tree size, root hash) and a signature. A
consistency proof is verified between two tree heads with `0 < first < second`,
and "if `first` and `second` are equal and correspond to a known STH, the
returned consistency proof MUST be empty".

That registry layout is a direct structural match for the tree's existing
`ScopeKind` and `GovernanceModelId` id-plus-registry convention, and the
registered-range discipline is the same one RFC-0984's `EpochRetentionPolicyId`
already follows.

**What to adopt.** A retention ledger that can _prove_ its prefix was not
rewritten, not merely assert it. Typed artefact ids with a reserved range, a
registered canonical range, and a private-use range. An empty proof for a
trivial case is a defined outcome, not an error.

**What not to copy.** Certificate chains, SCTs and TLS extension plumbing. Only
the consistency-proof shape transfers.

**Sources:** [RFC 9162][rfc9162] · [RFC 9162 (RFC Editor)][rfc9162-editor]

[rfc9162]: https://datatracker.ietf.org/doc/html/rfc9162
[rfc9162-editor]: https://www.rfc-editor.org/rfc/rfc9162.html

### W3C DID Core and DID Resolution — what a revocation can and cannot do

**What it ships.** The normative position is narrow and precise: "Verification
method revocation can only be embodied in changes to the latest version of a DID
Document; it cannot retroactively adjust previous versions." And: "The DID
document does not express revoked keys using a verification relationship. If a
referenced verification method is not in the latest DID Document used to
dereference it, then that verification method is considered invalid or revoked."
([DID Core 1.0][did-core])

Absence from the latest version is therefore _the_ universal revocation
mechanism — which is exactly RFC-0984's `METHOD_SET_ONLY` policy, reached
independently by a standards body.

Verifying a signature made by a since-revoked key is a strictly harder problem
and has stated preconditions: "To verify a signature of proof for a verification
method which has been revoked in a trustless system, a DID method needs to
support either or both of the `versionId` or `versionTime`, as well as both of
the `updated` and `nextUpdate`, DID document metadata properties." All three
conditions must hold: the proof carries the `versionId` or `versionTime` of the
document used when it was made; the verifier can determine _when_ the proof was
made; and the resolved metadata's `updated` is before and `nextUpdate` after
that point ([DID Core 1.0][did-core], unchanged in
[DID Core 1.1][did-core-11]).

DID Resolution adds the constraint that makes this expensive: "there is no
requirement for DID methods to keep all previous DID document versions,
therefore not all DID methods support versioning"
([DID Resolution][did-res]). `versionId` and `versionTime` are mutually
exclusive resolution parameters.

**What to adopt.** Two answers, one per surface.

For RFC-0979 Q2, the unit of `revoked_at` cannot be a wall-clock instant. It must
be a **version or epoch identifier that a verifier can place a signature
against** — which is why W3C requires a _pair_ (`updated` and `nextUpdate`, or
`versionId` and `nextVersionId`) rather than a single stamp: a single stamp
cannot bound the interval in which the key was valid. The tree already has the
epoch index and `EpochReading`'s bounded real-time window, so an epoch is the
unit, and a revocation is valid for signatures made in epochs strictly before
the recorded epoch and within the document version that carried the method.

For RFC-0984's method-set policies, W3C confirms that absence-from-the-latest-
version is a complete revocation mechanism — so `METHOD_SET_ONLY` is not a
weaker compromise, it is the standards-body default.

**What not to copy.** The `versionTime` XML-datetime format and the DID URL
parameter syntax. The tree's time base is the epoch registry.

**Sources:** [DID Core 1.0][did-core] · [DID Core 1.1][did-core-11] · [DID Resolution][did-res] · [Revocation overview][did-revocation]

[did-core]: https://www.w3.org/TR/did/
[did-core-11]: https://w3c.github.io/did/
[did-res]: https://w3c.github.io/did-resolution/
[did-revocation]: https://lists.w3.org/Archives/Public/public-credentials/2023May/att-0015/Verification_Method_Revocation__v2.13__2May2023.pdf

---

## Analysis

### The four invariants are one mechanism

The systems surveyed were built for different purposes — a module system, an
EVM governor, a relay-chain runtime, a key directory, a certificate log, a DID
specification — and they converge because the underlying problem is the same:
**a setting that some party may change must have a stated authority, a stated
payload, a stated moment of application, and a stated history.** Drop any one and
the other three become unverifiable:

```mermaid
graph TD
    G[Genesis: params + authority fixed] --> P[Proposal carries a payload]
    P --> I[Identity = hash over payload + thresholds + window]
    I --> V[Voting]
    V --> Q[Queue: applies at a declared epoch boundary]
    Q --> E[Executor applies payload through the authority-checked write]
    E --> L[Ledger entry chains to its predecessor]
    L --> R[Reader detects rewrite without holding history]
```

- Without I1, I2's identity is meaningless: a payload approved by the wrong
  authority is still a payload.
- Without I2, I3's executor cannot tell an approved payload from a substituted
  one.
- Without I3, I1's authority check is never reached by a governance decision,
  which is the tree's present state: an authority can be imagined but nothing
  ever exercises it.
- Without I4, I3's application is unauditable — a reader cannot tell an applied
  amendment from a rewritten one.

This is why the recommendation is one RFC rather than four.

### The boundary is the load-bearing part

Polkadot's configuration pallet is the least famous of the four and contributes
the most surprising finding: **the moment of application is a separate decision
from the moment of approval**, and holding them apart is what makes the
configuration constant across an interval. The tree has the natural boundary
already — `octo-time`'s epoch registry, with `RESERVED_EPOCH = 0` and
`FIRST_EPOCH = 1`. An amendment approved during epoch _n_ applies at the start
of epoch _n + k_, and every reader in between sees one configuration.

### Two derivations the tree must widen

The tree has two identity derivations that are narrower than the outcome they
determine:

| Derivation                                | Covers                                             | Does not cover                                                   | Consequence                                                                                                            |
| ----------------------------------------- | -------------------------------------------------- | ---------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `GovernanceProposal::proposal_id`         | a monotonic `u64` per issuer                       | decision, payload, window, thresholds                            | Two different decisions can share an id; one decision cannot be re-proposed with a different payload under the same id |
| `MissionId::mission_hash` (RFC-0855 §2.1) | `creator_peer_id ‖ creation_epoch ‖ genesis_nonce` | `governance_model`, `cryptographic_suite`, `ttl_epochs`, `flags` | Two missions with the same creator, epoch and nonce but different settings collide                                     |

The first is the Polkadot #13259 bug shape exactly: an input that changes the
outcome is stored beside the identity but excluded from it. The second is the
same shape one level up, and it is more serious, because `mission_hash` is
specified in an Accepted RFC and its collision would mean two differently
configured missions are the same mission.

Note that this is a finding about **derivations**, not about the documents that
specify them. The right response is an amendment RFC that widens both
derivations — which is a clean break, permitted and expected in a pre-production
tree.

### What the tree already has, and what it must not rebuild

| Need                                                            | Tree primitive                                                                    | Layer |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------- | ----- |
| Id namespace with canonical / reserved / extension ranges       | `octo-scope::ScopeKind`, `GovernanceModelId`, RFC-0984's `EpochRetentionPolicyId` | B     |
| A registry that refuses a duplicate id even when byte-identical | `AlgorithmRegistry`, `GovernanceRegistry`, `ClockRegistry`                        | B     |
| An authority over a document write                              | RFC-0983's root-key proof at the storage boundary                                 | B     |
| An agreed time base with a reserved zero                        | `octo-time` epoch registry, `RESERVED_EPOCH = 0`                                  | A     |
| Mission-scoped configuration                                    | RFC-0855 §2.2 `MissionDescriptor` (specified, unimplemented)                      | C     |
| A params-like precedent                                         | `GovernancePolicy`, `octo-policy::PolicyObject` (content-addressed, signed)       | B     |

Every recommendation below composes these. Nothing here proposes a parallel
abstraction, a new hash, or a new signature scheme.

---

## Recommendations

### R-A — a chain configuration carrier with a genesis authority

Specify a `ChainParams` type per configuration surface, following the Cosmos
shape: a default, a validation function, an init from genesis material, and an
export. Genesis material binds `ChainId` to its params **and** to the authority
permitted to amend them. The amendment path is a single write function that
refuses unless the caller's authority matches the stored one, and that validates
the whole replacement value before storing it — whole-value, not delta, as
Cosmos requires.

The tree's authority is a root key over a DID document, established by RFC-0983.
A chain's amendment authority is the governance model's, not a new key type.

### R-B — a payload-carrying proposal whose identity covers the outcome

Add a typed payload to `GovernanceProposal` and derive `proposal_id` over
**every** input that determines the outcome: the decision type, the payload, the
voting window, and the quorum and approval thresholds in force. This is the
OpenZeppelin `hashProposal` shape generalized, with Polkadot's #13259 lesson
applied — the threshold is part of the identity because it changes what approval
means.

Add a `try_state`-style invariant in the same spirit as the Polkadot fix: a
stored proposal's id must equal the derivation over its stored fields, checked
by a test that constructs proposals and recomputes.

`proposal_id` stops being a monotonic counter. That is a clean break, and the
tree owes no compatibility for a shape that has no data.

### R-C — an executor with no independent power

Specify a `ProposalExecutor` that takes an approved proposal, re-derives its id
from the payload, checks the state, the closed window and the thresholds, and
applies the payload **through the same authority-checked write path** as R-A.
The executor introduces no new authority: it is the only caller of the amendment
path, and it can act only on a proposal in `Approved`. This mirrors Governor's
`_executor()`, which "is only able to invoke these functions during the
execution of the governor's `execute` function".

Apply at an epoch boundary, not at approval: a proposal approved during epoch
_n_ is queued for a declared later epoch, and readers in between see one
configuration. This is Polkadot's `PendingConfigs` with the epoch as the session
index, and it is what makes "configured at genesis, changed by governance"
true of an _interval_ rather than of an instant.

### R-D — mission-scoped settings as a narrowing of chain params

Implement RFC-0855's `MissionDescriptor` as specified — the carrier already
exists in an Accepted RFC and must not be reinvented. Then state the rule that
makes mission-scoped configuration safe: **a mission-scoped setting may narrow a
chain-level setting and may never override a chain-fixed one.** A short-lived
mission can pick a stricter retention policy or a smaller participant bound; it
cannot raise a chain-fixed bound, change the chain's authority, or select a
regime the chain does not admit.

This follows directly from the user's stated direction: chain and network
settings are configured at genesis and changed by governance, and mission
creation is the exception for settings whose lifetime is the mission's. The
exception is a _narrowing_, so it cannot be used to escape a governance decision.

Widen `mission_hash` to cover the settings it determines, per the Analysis above.
`governance_model`, `cryptographic_suite`, `ttl_epochs` and `flags` are all
inputs to what the mission _is_; excluding them makes two differently configured
missions the same mission.

### R-E — a hash-chained retention record with a consistency proof

RFC-0984's `APPEND_ONLY_LEDGER` gets its persistence surface: an epoch record
that carries the hash of its predecessor, so a reader holding one record can
detect a rewrite of any earlier one. Verification order is fixed — signature
first, then linkage — as in CONIKS. Add a consistency proof in the RFC 9162
sense so that "the prefix was not rewritten" is provable rather than asserted,
with the trivial case (`first == second`) defined as an empty proof rather than
an error.

This answers RFC-0984 Q4 — the ledger's writer is the identity's root key
through RFC-0983's authorized write, so the ledger introduces no second
authority. It also answers Q2: a regime transition is a governance act recorded
as an entry in the same chain, so a downgrade does not erase the entries that
precede it. What a downgrade changes is what _new_ writes must do, not what
already happened, and the chain is what makes that distinction checkable.

### R-F — the unit of `revoked_at` is an epoch, and revocation is not retroactive

Per W3C, a single timestamp cannot bound the interval in which a key was valid;
the specification requires a _pair_. So `revoked_at` is an **epoch index**
(`u64`, with `RESERVED_EPOCH = 0` refused as a value because it is the
tree's reserved zero, not "never revoked"), and the validity question a verifier
asks is: _was this signature made in an epoch strictly before `revoked_at`, in a
document version that carried the method?_ The second half matters — W3C's
`versionId`/`versionTime` plus `updated`/`nextUpdate` requirement is exactly a
statement that a revocation must be placeable against a document version, not
merely against a clock.

Revocation is not retroactive: a signature valid when made stays valid. This is
normative in DID Core and should be normative here, and it is what makes
`METHOD_SET_ONLY` a complete policy rather than a weaker one.

### R-G — an unconfigured chain refuses, and the refusal is a defined outcome

RFC-0984 Q1 asks whether an unconfigured chain should bind a default regime or
refuse writes. Every precedent surveyed refuses rather than defaults: a Cosmos
`MsgUpdateParams` from a non-authority fails with `ErrInvalidSigner`, and there
is no direct CLI path for it at all. The recommendation is that an unconfigured
chain **refuses**, with a named error, and that the genesis material binds the
regime. A chain that cannot be written to until it is configured is a
configuration error surfaced at genesis, which is where the tree's own direction
says configuration belongs.

The tension with RFC-0984's "a default is not a pick" is real but narrower than
it looks: shipping built-in policies is a toolbox, and binding one at genesis is
configuration. The default is not a pick when genesis names it.

### Risks

| Risk                                                                              | Mitigation                                                                                                                                                                                                                   |
| --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The executor becomes a second authority                                           | It calls the same authority-checked write path; it holds no key and no stored permission of its own                                                                                                                          |
| Widening `mission_hash` changes every derived mission id                          | The tree has no mission data; the break is clean and pre-production                                                                                                                                                          |
| Deriving `proposal_id` breaks any caller that assumes a counter                   | Measured: no caller outside `#[cfg(test)]` assumes it; the change is a clean break                                                                                                                                           |
| A ledger that chains but is not independently audited proves less than it appears | RFC-0984's required `does_not_protect_against()` declaration already exists for exactly this; a chaining ledger declares that it does not protect against a writer that rewrites _and_ re-signs the whole chain from genesis |
| Epoch-boundary application adds latency to a governance decision                  | Deliberate; it is the property that makes configuration constant across an interval                                                                                                                                          |
| Amending RFC-0855's `mission_hash` touches an Accepted RFC's normative surface    | An amendment RFC, not an edit; the RFC process is the mechanism for exactly this                                                                                                                                             |

---

## Next Steps

- **Create Use Case? No.** The capability's value is already established by the
  Accepted RFCs that assume these carriers. The next artifact is the RFC.
- **Draft the configuration-carrier RFC** covering R-A through R-G as one
  mechanism, with the four invariants as its design goals. It must specify
  surfaces, not restate their absence.
- **Close RFC-0984's five open questions** from R-E (Q2, Q4), R-G (Q1), and the
  remaining two — Q3 (extension strength) and Q5 (scope kind) — in that RFC, and
  amend RFC-0984 with the answers rather than leaving them open.
- **Close RFC-0979's Q2** from R-F, and record that Q1's exhaustiveness conflict
  is a separate amendment question about Accepted RFCs' normative surfaces.
- **Correct RFC-0984's readiness claim** — the chain is the agreed namespace for
  row keying and is not yet a configuration root. That is the same defect class
  as RFC-0979's withdrawn carrier claim.
- **Mission the implementation** once the RFC is drafted, one claimable unit per
  surface: the params carrier, the proposal payload, the executor, the mission
  descriptor, the retention ledger.

---

## Sources

- Cosmos SDK — [Modules](https://cosmos-docs.mintlify.app/sdk/latest/learn/concepts/modules) · [Module design considerations](https://docs.cosmos.network/sdk/latest/guides/module-design/module-design-considerations) · [Counter walkthrough](https://docs.cosmos.network/sdk/latest/tutorials/example/04-counter-walkthrough) · [Run, test and configure](https://cosmos-docs.mintlify.app/sdk/latest/tutorials/example/05-run-and-test) · [cosmos.gov.v1 schema](https://buf.build/cosmos/cosmos-sdk/docs/main:cosmos.gov.v1)
- OpenZeppelin — [Governance setup](https://docs.openzeppelin.com/contracts/5.x/governance) · [Governor API](https://docs.openzeppelin.com/contracts/5.x/api/governance) · [IGovernor.sol](https://github.com/OpenZeppelin/openzeppelin-contracts/blob/master/contracts/governance/IGovernor.sol) · [Governor.sol](https://github.com/OpenZeppelin/openzeppelin-contracts/blob/master/contracts/governance/Governor.sol)
- Polkadot — [Configuration pallet](https://paritytech.github.io/polkadot-sdk/book/runtime/configuration.html) · [configuration.rs](https://docs.rs/polkadot-runtime-parachains/25.0.0/src/polkadot_runtime_parachains/configuration.rs.html) · [pallet-collective #13259](https://github.com/paritytech/polkadot-sdk/pull/13259)
- CONIKS and key transparency — [CONIKS (ePrint 2014/1004)](https://eprint.iacr.org/2014/1004.pdf) · [Proton Key Transparency analysis](https://ethz.ch/content/dam/ethz/special-interest/infk/inst-infsec/appliedcrypto/education/theses/_Master_Thesis_Thore_Goebel_Proton_Key_Transparency.pdf) · [Fake key attack detection](https://arxiv.org/html/2210.09940v1)
- Certificate Transparency — [RFC 9162](https://datatracker.ietf.org/doc/html/rfc9162) · [RFC 9162 (RFC Editor)](https://www.rfc-editor.org/rfc/rfc9162.html)
- W3C — [DID Core 1.0](https://www.w3.org/TR/did/) · [DID Core 1.1](https://w3c.github.io/did/) · [DID Resolution](https://w3c.github.io/did-resolution/) · [Verification method revocation overview](https://lists.w3.org/Archives/Public/public-credentials/2023May/att-0015/Verification_Method_Revocation__v2.13__2May2023.pdf)
