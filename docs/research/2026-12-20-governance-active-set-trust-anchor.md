# Research: Active Governance Set Trust Anchor

**Date:** 2026-12-20
**Status:** Viable → Design Decision → RFC Amendment
**Author:** @cipherocto + @mmacedoeu
**Scope:** Where the active governance set comes from when a recorder governance proof is verified, and what "quorum" means for that proof

---

## Executive Summary

Mission `0968-c-governance-proof-verification` closed the signature and
distinct-member halves of RFC-0968 governance verification on all three
recorder governance paths (suspension, slash, retirement). Its one blocker is a
design question, not an implementation gap: **where the active governance set
comes from.** RFC-0968 §3 (amended by §28 amendment 30) requires the proof's
`governance_set_hash` to equal a governance registry's active-set digest, but no
`GovernanceRegistry` or `lookup_at_snapshot` exists in `crates/octo-reputation`.
The shipped check compares the proof against its own claim, so a caller who
supplies the member list authorises itself.

This report evaluates the two options carried by the mission — a chain-state
lookup versus a caller-carried set — and the related question of whether quorum
means distinct verified signers or a count of member bytes. It recommends:

1. **The active governance set is resolved from chain state** through
   `GovernanceRegistry`, not carried by the caller.
2. **Quorum is `GOVERNANCE_QUORUM` distinct verified active signers**, each
   carrying a `(pubkey, signature)` pair — the RFC-0955 shape the anchor path
   already uses — not a count of bare `[u8; 32]` member entries.
3. **The hollow quorum check is removed**, not kept as a signal. A check named
   `GovernanceQuorumNotMet` that counts unattached bytes reports an
   authorisation assessment that did not happen.

The design is recorded in
`docs/05-process/2026-12-20-governance-proof-design-decisions.md` and amended
into RFC-0968 §28 (amendments 30 and 31). Implementation is tracked in
`missions/open/0968-c-governance-proof-verification.md`.

---

## Problem Statement

The recorder governance proof (`GovernanceProof`) authorises suspending,
slashing, or retiring a recorder. Verification currently performs three checks
through `auth::verify_governance_snapshot`:

- snapshot freshness against the caller's `now_unix`;
- `governance_set_hash` equals the canonical hash of the members the proof
  ships (`set_hash_matches_members`);
- at least `GOVERNANCE_QUORUM` distinct member entries (`meets_quorum`).

Plus the signature check (`GovernanceProof::verify_signature` or
`verify_governance_signature`), which verifies one signature under the
algorithm the record names.

Two properties remain absent:

- **No trust anchor for the set.** The member list and set hash are supplied
  by whoever built the proof. Self-consistency between them proves only that
  the caller filled both in. A caller who supplies three distinct arbitrary
  member pubkeys (one of which may be its own) and signs with one key satisfies
  every current check.
- **No verified quorum.** `members` is a vector of bare 32-byte values with
  no signature attached to any of them. Distinctness is not attestation.

RFC-0968 §3 already specifies the intended trust anchor:
`GovernanceRegistry::lookup_at_snapshot(pubkey, snapshot)` and an active-set
digest that `GovernanceProof.governance_set_hash` must match. The design
exists on paper; the question the mission records is which half of the
alternatives the tree should build.

---

## Findings

### What the tree ships today

| Surface                                                          | State                                                                                                                         |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `GovernanceProof::verify_signature`                              | Verifies one signature under the record's `governance_algorithm_id`.                                                          |
| `auth::verify_governance_snapshot`                               | Shared freshness, set-hash self-consistency, and distinct-member count on all three paths.                                    |
| `store::{memory,stoolap}`                                        | Call the shared snapshot check and the signature verifier before mutating.                                                    |
| `GovernanceRegistry` / `lookup_at_snapshot` in `octo-reputation` | **Absent.** Only referenced in comments and RFCs.                                                                             |
| `AnchorGovernanceProof`                                          | RFC-0955 shape: `signers: Vec<AnchorGovernanceSigner { pubkey, signature }>`; `meets_quorum` requires three distinct signers. |
| `GovernanceSnapshot` (shipped)                                   | `{ finalized_at_unix, governance_set_hash, members }` — carries the set.                                                      |
| `GovernanceSnapshot` (RFC-0968 §3, RFC-0955)                     | `{ block_height, epoch, finalized_at_unix }` — identifiers a chain point, not the set.                                        |

The divergence between the shipped `GovernanceSnapshot` and the RFC's is itself
a symptom: the shipped type folded the caller-supplied set into the snapshot,
which made self-consistency look like lookup.

### RFC-0955 already has the better-founded shape

RFC-0955-R1 models the governance proof as `GovernanceSigner { pubkey,
signature }` entries with `signers` length `GOVERNANCE_QUORUM = 3` (parent
RFC-0955 requires `GOVERNANCE_QUORUM = 3` distinct verified active signers), and makes the
chain-side contract verify those signatures against the recomputed active-set
digest at the snapshot. The shipped anchor path's
`AnchorGovernanceProof::meets_quorum` enforces distinctness on `pubkey`. The
recorder path's single-signature `GovernanceProof` is the parallel abstraction
the project's "No parallel abstractions" principle warns against.

---

## Options

### Option A — Chain-state lookup through `GovernanceRegistry`

The proof carries:

- the chain-point `GovernanceSnapshot { block_height, epoch, finalized_at_unix }`;
- a claimed `governance_set_hash`; and
- `signers: Vec<GovernanceSigner>`, sorted lexicographically by `pubkey`,
  each `(pubkey, signature)` signed over the action digest.

Verification reads the proof's `snapshot` as its sole snapshot reference (the
verifier takes no separate snapshot argument):

1. check snapshot freshness;
2. ask the registry for the active-set digest at the snapshot and require it
   to equal `governance_set_hash`;
3. require exactly `GOVERNANCE_QUORUM` signers with distinct pubkeys;
4. require each signer to be active at the snapshot via
   `lookup_at_snapshot`, and each signature to verify under the record's
   algorithm id.

Cost: a registry trait and its wiring into the three store paths; a new
`active_set_digest` method; a migration of the proof wire shape from one
signature and a member list to a signer set.

Benefit: closes single-key compromise. One compromised officer key cannot
authorise an action alone, cannot nominate its own set, and cannot invent
members, because the active set comes from chain state and three distinct
active keys must sign.

### Option B — Caller-carried set, hardened

Keep the set in the proof and keep the current self-consistency checks (or
require members to sign, but still carried by the caller).

Cost: lower immediately — no registry trait.

Benefit: none of the property RFC-0968's amendment 26 (I-5) claimed. A set the
caller carries is a set the caller chooses. Harden self-consistency only makes
it harder to be accidentally inconsistent, not harder to be malicious. If the
justification for the `governance_set_hash` field is to close single-key
compromise, Option B deletes the property while keeping the field that claims
it.

### What the mission calls "quorum"

- **Distinct members (status quo):** `members.len()` distinct 32-byte values.
  Not attestation; no one signed anything.
- **Distinct verified signers:** each signer carries `(pubkey, signature)`,
  the pubkey is active at the snapshot, and the signature verifies. This is
  the RFC-0955 shape and the anchor path's existing definition.

### What happens to the hollow check

- **Keep it:** `GovernanceQuorumNotMet` fires on a member count. An operator
  reading the error believes a quorum was assessed. The mission records this as
  worse than removing it.
- **Remove it:** the error is returned only when the verified active signer set
  is below quorum. On a path that has no signer set yet, the check is replaced
  by the real one rather than left as a count.

---

## Recommendation

**Option A, with distinct verified signers, and the hollow check removed.**

- The active set is chain state, not proof payload. `GovernanceRegistry` gains
  `active_set_digest(&GovernanceSnapshot) -> Result<[u8; 32], GovernanceError>`
  so the proof's `governance_set_hash` is anchored to the registry, not to its
  own member list.
- `GovernanceProof` converges on the RFC-0955 `GovernanceSigner` name and
  field order with algorithm-aware `Vec<u8>` fields (a distinct type from the
  anchor proof's fixed-width one): exactly `GOVERNANCE_QUORUM` distinct
  signers, sorted lexicographically by `pubkey` before transmission, each
  active at the snapshot and each signature verified over its per-action
  digest with the signer's pubkey in the former `governance_pubkey`
  position. The single `governance_pubkey` + `signature` pair and the bare
  `members: Vec<[u8; 32]>` are removed.
- Every path that verifies a `GovernanceProof` (`verify_governance_suspension`,
  `register_recorder`, `slash_recorder`, `declare_retirement_eligible`) takes
  `&dyn GovernanceRegistry`; `ResumeProof` and `AttestorAuth` remain separate
  single-signer types.
- `GovernanceQuorumNotMet` is returned only for a real quorum failure; the
  member-count signal is deleted.

The full reasoning record, including the five-question adversary analysis for
each decision, is in
`docs/05-process/2026-12-20-governance-proof-design-decisions.md`.

---

## Residual Risks

- The registry's determinism at an explicit snapshot is still a deployment
  obligation: RFC-0968 §16 already states that a non-deterministic registry is
  not Class B for audit-replay contexts. The amendment now makes the registry
  parameter explicit on every governance path.
- A caller can still call `current_snapshot` and submit a snapshot chosen to
  favour it within the freshness window; the freshness bound and the
  snapshot-bound lookup are the existing mitigation. This is a residual risk
  shared with every snapshot-bound authority in the tree, not new to this
  decision.
- A signer revoked or rotated after the submitted snapshot still passes
  `lookup_at_snapshot` until the snapshot ages out of the freshness window. No
  minimum `block_height`/`epoch` floor or finality rule is added here; that
  remains a forward-engineering question shared with the anchor path.
- `SuspensionReason::Governance` still carries one `governance_pubkey`; the
  amendment pins it to `proof.signers[0].pubkey` so the signed reason is
  deterministic under a multi-signer proof.
- `GovernanceSetHashMismatch`, `GovernanceQuorumNotMet`, and
  `GovernanceSignatureInvalid` are the shipped error variant names in
  `error.rs`; `GovernanceKeyInactive`, `GovernanceRegistryError(_)`,
  `StakeProofInvalid`, and `SuspensionAuthInvalid` are specified in RFC-0968
  §10/§13 but not yet in `error.rs`, and the canonical §13 discriminants await the
  `0968-d-error-enum-rename-and-extend` realignment.
- The amendment changes a serialized record shape. The tree is pre-production,
  so the change is a clean break with no compatibility window (BLUEPRINT
  §Compatibility and §Consistency Checklist).
