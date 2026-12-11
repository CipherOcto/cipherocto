---
title: Round-2 design decisions — the five open choices, with auditable reasoning
date: 2026-12-11
branch: next
round: 2
status: decided
---

# Round-2 design decisions

Round 2 raised five findings where more than one answer is defensible. Each is
decided here with the reasoning recorded, so a later reader can disagree with
the conclusion and still see what it was based on.

Two of the five were directed by the maintainer. The other three were left to
the agent's judgement with the requirement that the reasoning be auditable.

---

## D1 — Preimage value encodings: **amend RFC-0126 to add integer primitives**

**Directed by the maintainer.**

RFC-0985 §C4.1.3 pins field ids and the `DecisionType` tag, but says nothing
about how `quorum_bps: u32`, `approval_bps: u32`, `voting_opens_at_millis: u64`,
`voting_closes_at_millis: u64` and `governance_model: GovernanceModelId` are
encoded. RFC-0126 Part 3's primitive set is STRING, BYTES, Option, enum (`u8`
tag), struct (`u32_be` field id), DVEC, DMAT, and DQA-or-I128 — **there is no
`u16`/`u32`/`u64` primitive**, so five of the nine preimage fields have no
specified encoding at all.

**Decision: amend RFC-0126 to add `u16`, `u32` and `u64` as DCS primitives.**

**Reasoning.** The alternative — encoding each integer as a fixed-width `BYTES`
field — is implementable today, but it makes the canonical encoding of a
governance proposal depend on a convention stated in RFC-0985 rather than in the
serialization RFC that owns canonical encoding. That splits the encoding
authority across two documents, which is exactly the failure mode round 2 found
in eight other claims. An integer is not an exotic type; a deterministic
serialization format that cannot express one is incomplete, and the gap will be
rediscovered by the next RFC that needs a counter or a timestamp.

Amending an Accepted RFC is the heavier path, and it was chosen deliberately.
RFC-0126 is Layer A — crypto primitives and canonical encoding, RFC-frozen and
semver-major. Adding three primitives is additive and does not change any
existing encoding, so it is a minor version, not a major one. The cost is a
second RFC's version history; the benefit is that canonical encoding has one
owner.

**Consequence.** RFC-0126 takes a new version. RFC-0985 §C4.1.3 then pins each
field's encoding against a named primitive rather than describing it in prose.

---

## D2 — `emergency_authority`: **add it to the preimage and the snapshot**

**Finding.** §C4.1.2 states `is_quorum_met` and `is_approval_met` consume the
model, the thresholds and the emergency authority. Source shows each reads
exactly one field — `policy.quorum_bps` and `policy.approval_bps` — and never
reads `model` or `emergency_authority`. Meanwhile `emergency_authority` is a
real `GovernancePolicy` field that is neither hashed into the identity nor
snapshotted onto the proposal, so §C4.2's guarantee falls to re-proposing the
same payload under a different emergency authority.

**Options.** (a) Add the field to `ProposalIdentityInput` and to the proposal's
snapshot. (b) Delete the claim that it is outcome-determining and say plainly
that only the two basis-point fields decide.

**Decision: (a) — include it.**

**Reasoning.** The two options are not symmetric. Option (b) requires a positive
claim that `emergency_authority` can *never* affect an outcome — a claim about
all future implementations, which RFC-0985 cannot make, because the field exists
on `GovernancePolicy` and its name says it authorizes something. Option (a)
requires only that the preimage cover a superset of what currently decides.

The security asymmetry is the deciding factor. A field that is in the policy
struct but absent from the preimage is a latent replay vector: the moment any
implementation reads it, the same `proposal_id` covers two different outcomes
and the identity stops being outcome-complete. Including it costs one field. The
cost of excluding it is a property that has to be re-established by every future
amendment.

**Auditable test.** After this change, every field of `GovernancePolicy` that an
outcome could depend on is either in `ProposalIdentityInput` or has a stated
reason it cannot affect an outcome. A reviewer can check that by listing the
struct's fields.

**Also required.** §C4.1.2's claim about what the two functions consume must be
corrected to match source — they read one field each. The RFC states intended
state, so it may specify that they will read the authority, but it must not
assert that today's code already does.

---

## D3 — `MissionParams.retention_policy`: **name the RFC-0855 amendment**

**Finding.** §C6.3 says `MissionParams` "MUST NOT introduce a parallel
descriptor. A mission's settings live in the descriptor RFC-0855 already
specifies." Three of `MissionParams`' four fields are `MissionDescriptor`
fields; `retention_policy` is not — RFC-0855 §2.2's canonical serialization
order has no retention field. So the mandatory `retention_policy` has no
specified carrier, and `MissionParams` is a parallel carrier for exactly the
field §C6.4 makes mandatory.

**Options.** (a) Name the RFC-0855 §2.2 amendment that adds `retention_policy`
to `MissionDescriptor`, widening `mission_hash` accordingly. (b) State that
`MissionParams` is a second carrier and say which one wins.

**Decision: (a) — name the amendment and the mission that lands it.**

**Reasoning.** Option (b) would ratify the precise thing §C6.3 forbids, in the
same document that forbids it. It also runs against the project's own
"No parallel abstractions" principle: two carriers for one field means two
places to read, two to validate, and a precedence rule that every implementation
must get right.

The amendment is named rather than performed here for a scoping reason, and the
distinction matters. Widening `mission_hash` changes a hash that every
mission-holding component computes — that is a wire-shape change to an Accepted
RFC, and it belongs in its own change with its own review, not smuggled inside a
Draft's fix pass. RFC-0985 §Future Work already proposes widening `mission_hash`
for other fields, so the tree anticipates it.

**Auditable test.** After this change, §C6.3's prohibition and the actual
carrier agree, and the amendment is named with the mission that will land it. A
reviewer can check that the gap has a specified solution rather than an
assertion that it is fine.

---

## D4 — `ChainFixedPolicyMismatch`: **widen the signature**

**Finding.** §C6.4 requires refusing `ChainFixedPolicyMismatch { chain, mission }`
when a mission's `retention_policy` is not the chain's own, but the variant is
not in `MissionConfigError` (which declares four variants), and
`validate_against(&self, bounds: &MissionBounds)` receives only `MissionBounds`,
which carries the floor and not the chain's policy or regime. The check has no
input to read. Determinism 4 pins the signature to a pure function of
`MissionParams` and `MissionBounds`, which cannot express the rule either.

**Options.** (a) Widen `validate_against`'s signature so the regime and the
chain's policy are inputs. (b) Add a second entry point.

**Decision: (a) — widen the signature.**

**Reasoning.** Determinism 4 is the constraint that decides it. A pure function
of `MissionParams` and `MissionBounds` cannot depend on the chain's regime —
so a second entry point would either read ambient registry state (breaking
determinism) or duplicate the validation logic with a wider parameter list (two
paths that can diverge). Both are worse than one path with the inputs it needs.

Making the regime an explicit parameter is also what makes the rule checkable:
a caller that cannot supply the regime cannot call the function, which is the
property §C6.4 needs.

**Also required.** `ChainFixedPolicyMismatch { chain, mission }` is added to
`MissionConfigError`, and Determinism 4 is updated to name the widened inputs.

---

## D5 — `SCOPE_MAPPED` downgrade floor: **the floor applies**

**Finding.** The options table grades `Governance-mapped scope` as "Downgrade
risk: **none**", but §R5's floor is scoped to `DOCUMENT_NAMED` only ("Under
`DOCUMENT_NAMED`, a write MUST NOT move a document to a policy of lower declared
strength"), and §R6 states that under `SCOPE_MAPPED` the document names a scope.
A document may therefore name a scope that governance maps to a weaker policy,
with no floor rule and no stated reason why the risk is none.

**Options.** (a) Apply §R5's floor under `SCOPE_MAPPED`. (b) Replace "none" with
the actual residual and the reason.

**Decision: (a) — the floor applies under every regime.**

**Reasoning.** The mapping is the downgrade channel. Under `DOCUMENT_NAMED` a
document names a policy and the floor refuses a move to a weaker one. Under
`SCOPE_MAPPED` a document names a scope, and governance maps scope to policy —
so a document can reach a weaker policy by naming a scope instead of a policy,
while the floor that would have refused the direct move does not apply. The
regime would be a bypass, not a variant.

This is the same shape as the `emergency_authority` decision: a field or path
that can reach an outcome without passing the check that guards it. The
resolution is to extend the check, not to document the bypass as a residual.

**What the floor compares under `SCOPE_MAPPED`.** The comparator is
`RetentionStrength` over the policy the scope resolves to, which is the
comparator §R5 already declares and which §R5 forbids deriving from the id.
Governance's scope-to-policy mapping is an act, and a mapping that would
downgrade is refused at the write — not at the mapping table, because the
mapping is a governance decision and the write is where a document's history is
at stake.

**Also required.** The options table's "Downgrade risk: none" is corrected to
state that the floor applies, and §R5's scoping sentence is widened from
`DOCUMENT_NAMED` to every regime.

---

## Summary

| ID | Decision | Directed by |
| --- | --- | --- |
| D1 | Amend RFC-0126 to add `u16`/`u32`/`u64` DCS primitives | Maintainer |
| D2 | Add `emergency_authority` to the preimage and the snapshot | Agent |
| D3 | Name the RFC-0855 §2.2 amendment and the mission that lands it | Agent |
| D4 | Widen `validate_against`'s signature | Agent |
| D5 | Apply §R5's floor under every regime, `SCOPE_MAPPED` included | Agent |

Three of the five (D2, D4, D5) resolve the same way for the same reason: a path
that reaches an outcome without passing the check that guards it is closed by
extending the check, not by documenting the path. D3 is the exception, because
the fix belongs in an Accepted RFC whose change is out of this pass's scope.
