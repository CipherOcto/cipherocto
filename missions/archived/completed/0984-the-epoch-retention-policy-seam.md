---
name: 0984-the-epoch-retention-policy-seam
description: "Implements RFC-0984, the epoch retention policy seam. The tree has no retention policy id, trait, registry or built-in policies, and RFC-0983's epoch rules E1 to E3 have no policy input. This mission lands RFC-0984's seam so how an identity's retired key epochs are retained is an allocation over an open registry rather than a central decision, closing the 2-cycle with RFC-0985."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  pair: 2-Cycle Atomic Promotion
  depends_on:
    - RFC-0984
    - RFC-0985
    - RFC-0983
    - RFC-0979
    - RFC-0978
    - mission:0985-the-configuration-carrier
---

# Mission `0984-the-epoch-retention-policy-seam` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Created 2026-12-17 from Accepted RFC-0984 v0.3.12 and RFC-0985 v0.3.5.
Sister mission to `0985-the-configuration-carrier` (the pair owner) and last in
the post-0981 precedence order, since RFC-0984 requires RFC-0985, RFC-0983,
RFC-0979 and RFC-0978.

## 2-Cycle Atomic Promotion gate

RFC-0984 and RFC-0985 are one mechanism split across two documents: this RFC
requires RFC-0985's `ChainGenesis` to bind a regime to a chain, and RFC-0985
requires this RFC's `RetentionStrength`. Both are Accepted (2026-12-16), so the
gate is satisfied and both missions are claimable together. The pair owner is
`missions/archived/completed/0985-the-configuration-carrier.md`; its YAML lists both RFC
numbers under `depends_on` and carries the `pair: 2-Cycle Atomic Promotion`
metadata block. This mission carries the same block and a cross-sibling
`depends_on` entry.

## RFC

RFC-0984 (Networking): The Epoch Retention Policy Seam

## Precedence and dependencies

- **Requires RFC-0984** (Accepted 2026-12-16, v0.3.12) and **RFC-0985**
  (Accepted 2026-12-16, v0.3.5) — the paired half.
- **Requires RFC-0983** — the write path whose epoch rules this seam
  parametrizes; mission `0983-authorized-writes-to-a-did-document`.
- **Requires RFC-0979** — the epoch discipline whose satisfiability depends on
  retention, and **RFC-0978** — the replicated apply contract constraining a
  refusing policy.
- **Optional:** RFC-0976 — Rule G7's mark-keep-report posture adopted by one
  built-in policy.

## What exists, measured

| Fact                                                                                                                       | Where                               | State                                      |
| -------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- | ------------------------------------------ |
| `EpochRetentionPolicyId` and its band predicates                                                                           | none                                | absent                                     |
| `EpochRetentionPolicy`, `EnforcementClass`, `RetentionGap`, `EpochAdmissionInput`, `EpochAdmission`, `EpochRetentionError` | none                                | absent                                     |
| `EpochRetentionPolicyRegistry` with its three registration refusals                                                        | none                                | absent                                     |
| The four canonical policies                                                                                                | none                                | absent                                     |
| Regime set (`ChainFixed`, `DocumentNamed`, `ScopeMapped`) and the strength floor                                           | none                                | absent                                     |
| `register` resolving the policy through the chain's regime                                                                 | `crates/octo-ident/src/registry.rs` | absent; the write path has no policy input |

## Target

Bring the code to RFC-0984's phases as stated in its §Implementation Phases and
§Specification:

- **Phase 1 — Core:** `EpochRetentionPolicyId` with its band predicates; the
  policy trait and its supporting types; the registry with the three
  registration refusals; the four canonical policies; `register` resolving the
  policy through the chain's regime.
- **Phase 2 — Regimes:** `ChainFixed`, `DocumentNamed` and `ScopeMapped`, with
  the strength floor enforced under `DocumentNamed` by the registry and under
  `ScopeMapped` by the boundary; the two document fields §R6 requires, growing
  RFC-0983's `document_body` vector by fields 6 and 7.

## Acceptance Criteria

- [x] R1: `EpochRetentionPolicyId`'s band predicates classify allocated and
      extension ids as specified.
- [x] R2: the policy trait's admission input and outcome types carry every
      field §R2 requires, and a refusing policy is evaluable from agreed state
      alone (RFC-0978).
- [x] R3: the four canonical policies are registered at construction.
- [x] R4: the registry enforces its three registration refusals, including the
      declaration-capability rule.
- [x] R5: no regime permits a downgrade below the strength floor; under
      `ChainFixed` the comparison is equal by construction.
- [x] R6: the signed document body carries the two fields §R6 requires and the
      RFC-0983 `document_body` vector grows accordingly.
- [x] The RFC-0984 §Test Vectors entries are exercised by tests, and the
      workspace lints clean.

## Key Files to Modify

- `crates/octo-ident/src/registry.rs` — `register` resolves the policy; the new
  error variants.
- `crates/octo-ident-storage/src/did_registry.rs` — the boundary applies the
  resolved policy.
- A new module in `octo-ident` — the id, the trait, the registry and the
  canonical policies.
- RFC-0983's `document_body` field list — grows by §R6's two fields.

## Notes

- `ScopeKind::IDENTITY` (RFC-0985 §C10) and the `revoked_at` epoch unit
  (RFC-0985 §C8) have already landed; this mission does not re-implement them.
- The seam's central rule — a refusing policy must be evaluable from agreed
  state alone — is the reason a per-node configuration is rejected. Keep the
  trait's inputs restricted to agreed state.
