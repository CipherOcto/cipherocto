---
title: Governance-proof design decisions — trust anchor, quorum, and the hollow check
date: 2026-12-20
branch: next
status: decided
---

# Governance-proof design decisions

Mission `0968-c-governance-proof-verification` was blocked on a design
question, not an implementation gap: where the active governance set comes
from when a recorder governance proof is verified. The mission's original
§"What still has to be decided" listed three choices (that section is now
replaced by "Decisions made (2026-12-20)"). Each is decided here with the
reasoning recorded,
so a later reader can disagree with the conclusion and still see what it was
based on. The companion research report is
`docs/research/2026-12-20-governance-active-set-trust-anchor.md`.

The decisions are amended into RFC-0968 §28 (amendments 30 and 31) and tracked
by `missions/open/0968-c-governance-proof-verification.md`.

---

## D1 — Source of the active governance set: **resolve it from chain state through `GovernanceRegistry`**

**Finding.** RFC-0968 §3 (amended by §28 amendment 30) requires
`GovernanceProof.governance_set_hash` to equal a governance registry's
active-set digest at the snapshot. No
`GovernanceRegistry` and no `lookup_at_snapshot` exist in
`crates/octo-reputation`; the shipped check compares the proof's hash against
its own member list (`set_hash_matches_members`), both caller-supplied. The
field exists to close the single-key-compromise attack (amendment 26 / I-5).

**Options.** (a) Chain state: the proof carries a chain-point snapshot and the
registry answers both the active-set digest and per-key activity at that
snapshot. (b) Caller-carried set: keep the members in the proof and harden
self-consistency.

**Decision: (a) — chain state.**

**Reasoning.** The two options are not symmetric. Option (b) keeps a
self-consistency check that a malicious caller satisfies trivially by listing
itself; it can only stop accidental inconsistency. It also keeps a field whose
entire justification is a property the option cannot deliver. Option (a) makes
the proof's set hash a claim about chain state and makes every signer's
authority a lookup against the same state. That is what closes the attack
RFC-0968 names.

Concretely:

- `GovernanceSnapshot` is the chain-point identifier `{ block_height, epoch,
finalized_at_unix }`, matching RFC-0955-R1 §"Governance Snapshot Binding". The
  shipped `{ finalized_at_unix, governance_set_hash, members }` fields are
  retired — the set is the registry's answer, not the proof's payload.
- `GovernanceRegistry` gains
  `active_set_digest(&GovernanceSnapshot) -> Result<[u8; 32], GovernanceError>`;
  the digest layout is pinned as `BLAKE3(BLAKE3_GOVERNANCE_SET_DOMAIN || L ||
p_1 || ... || L || p_n)` over sorted active signer keys with each key's
  `u32` big-endian byte length. Every path that verifies a `GovernanceProof`
  (`verify_governance_suspension`, `register_recorder`, `slash_recorder`,
  `declare_retirement_eligible`) takes `&dyn GovernanceRegistry`; `ResumeProof`
  and `AttestorAuth` are separate single-signer types unchanged by this
  decision.
- The proof's `snapshot` is the sole snapshot reference:
  `verify_governance_suspension` takes no separate `snapshot` argument, so
  freshness, the active-set digest and every lookup all read `proof.snapshot`
  and an argument snapshot cannot disagree with the signed proof.
- Verification requires `proof.governance_set_hash == registry.active_set_digest(&snapshot)`,
  failing with `GovernanceSetHashMismatch`; a registry error propagates as
  `GovernanceRegistryError(_)` and is never collapsed into `GovernanceKeyInactive`.

**Five-question adversary analysis.**

1. _Who benefits from breaking it?_ A single officer whose key is compromised,
   or any caller who can build a proof.
2. _What does it cost them?_ Under chain state they must compromise
   `GOVERNANCE_QUORUM` distinct active keys or the registry itself; under the
   caller-carried set they pay nothing beyond one key they already hold.
3. _What do they gain?_ Suspending, slashing, or retiring any recorder — a
   governance-level action — without quorum.
4. _Defence and cost to legitimate operation._ Each action costs one registry
   lookup per signer and one digest lookup; the tree already requires
   snapshot-bound registry lookups for registration, resume, and attestor
   auth. The cost is one more trait method and one parameter on four store
   paths.
5. _Residual risk._ A registry that is non-deterministic at an explicit
   snapshot is not Class B; RFC-0968 §16 already states that consequence.
   Within the freshness window a caller chooses the snapshot it submits, which
   is the existing snapshot-bound risk shared by every authority in the tree;
   a key revoked or rotated after that snapshot still satisfies
   `lookup_at_snapshot` until the snapshot ages out. A minimum
   `block_height`/`epoch` floor or a finality/reorg rule (as RFC-0955 has for
   anchors) is not added here.

**Consequence.** `GovernanceProof` loses the single `governance_pubkey` and
`signature`; the chain-point snapshot and the signer set replace them. The
implementation mission carries the clean break.

---

## D2 — Quorum semantics: **exactly `GOVERNANCE_QUORUM` distinct verified active signers**

**Finding.** RFC-0955 models `GovernanceSigner { pubkey, signature }` per
signer with exactly `GOVERNANCE_QUORUM = 3` distinct signers, and the anchor
path ships `AnchorGovernanceSigner { pubkey, signature }` with
`AnchorGovernanceProof::meets_quorum` enforcing exactly three distinct pubkeys.
The recorder `GovernanceSnapshot` carries bare `members: Vec<[u8; 32]>` with no
signature attached; `GovernanceSnapshot::meets_quorum` counts distinct entries
but verifies nothing about any of them.

**Options.** (a) Distinct verified signers, unified with the RFC-0955
`GovernanceSigner` shape, exactly `GOVERNANCE_QUORUM`. (b) Keep the bare-member
count (with or without distinctness).

**Decision: (a) — exactly `GOVERNANCE_QUORUM` distinct verified active signers.**

**Reasoning.** A quorum is a threshold of independent authorisations. A list
of unattached pubkeys is not evidence that any of them authorised anything; the
code cannot tell a real committee from `[x, y, z]` typed by the caller. The
anchor path already implements the defensible shape and enforces exactness, so
adopting it on the recorder paths removes a parallel abstraction instead of
adding one. Each signer's `pubkey` is checked active via `lookup_at_snapshot`
at the snapshot and its `signature` verified over the action digest under the
record's `governance_algorithm_id`.

**Five-question adversary analysis.**

1. _Who benefits from breaking it?_ A single officer key holder or a caller
   with no key.
2. _What does it cost them?_ Three distinct active keys (or a break of the
   snapshot-bound lookup). The bare-member alternative costs one key.
3. _What do they gain?_ Authorising a recorder governance action without quorum.
4. _Defence and cost._ Three signature verifications plus three lookups per
   action; the key material is already carried on the record.
5. _Residual risk._ A compromised registry or three simultaneous compromised
   keys defeats the check. That is the intended threshold, not a defect.

**Consequence.** `GovernanceProof` carries `signers: Vec<GovernanceSigner>`
with algorithm-aware `Vec<u8>` fields — the RFC-0955 signer field order and
name with the mission 0009-cd widening, not the anchor proof's fixed
`[u8; 32]`/`[u8; 64]` (the two RFCs define distinct types that share a name
and field order). The bare `members` field is deleted;
`set_hash_matches_members` is superseded by the registry digest check.
`meets_quorum` runs on the signer set, counting distinct `pubkey` values
exactly as the anchor path does. Each signer signs the existing per-action
digest with its own pubkey in the former `governance_pubkey` position, and
`signers` is sorted lexicographically ascending by `pubkey` before
transmission (matching RFC-0955-R1's signer ordering); that transmitted order
is part of the record bytes, so identical signer sets give identical outcomes
and error variants.

---

## D3 — The hollow quorum check: **remove it; do not keep a count as a signal**

**Finding.** On the suspension and slash paths the signature check stands on
its own, so those paths are sound without the member count, but
`GovernanceQuorumNotMet` is returned when `members.len() < quorum` — reporting a
threshold assessment that did not happen. Under D2 the member list is gone
anyway, so the question is whether to keep any count-based fallback.

**Options.** (a) Remove the count check; `GovernanceQuorumNotMet` is returned
only when the verified active signer set is below quorum. (b) Keep the count as
a secondary signal beside the signer check.

**Decision: (a) — remove the hollow check.**

**Reasoning.** An error variant named `GovernanceQuorumNotMet` on a struct named
`GovernanceProof` is enough for an operator to conclude a quorum was assessed.
Keeping a count-based check beside the real one preserves that false
impression whenever the real check is bypassed or not yet wired. Under D2 the
signer count _is_ the quorum: if the distinct verified active signer count is
below `GOVERNANCE_QUORUM`, `GovernanceQuorumNotMet` is true; otherwise it is
not returned at all. There is no separate count to keep.

**Five-question adversary analysis.**

1. _Who benefits from keeping the hollow check?_ No attacker; a reader who
   does not inspect the body, briefly, until it misleads them.
2. _What does it cost them?_ Nothing.
3. _What do they gain?_ A false belief that authorisation was assessed.
4. _Defence._ The single verified-signer quorum rule; no second count to
   disagree with it.
5. _Residual risk._ None specific to this decision; the residual is D1/D2.

**Consequence.** The mission's "distinct members" acceptance is superseded by
"distinct verified active signers"; the earlier distinctness work
(`GovernanceSnapshot::meets_quorum`, `set_hash_matches_members`) remains as an
interim shipped property until the implementation mission replaces the surface,
and its prose is corrected to say what it actually checks.

---

## Relationship to the shipped interim code

The shipped tree implements the interim checks honestly: signature
verification on all three paths through `verify_governance_signature` /
`GovernanceProof::verify_signature`, and distinct-member quorum plus internal
set-hash consistency through `auth::verify_governance_snapshot`. Those are
real properties and their guards in
`crates/octo-cli/tests/security_regressions.rs` stay. This decision does not
declare them false; it specifies what replaces them so that the set hash is a
claim about chain state and quorum is a set of verified signers.
