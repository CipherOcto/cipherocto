---
name: 0984-canonical-policy-behaviour-vectors
description: "RFC-0984 §Test Vectors requires a behaviour vector per canonical policy — a stored document, an incoming document and the expected outcome — but records none, because the policies did not exist when the text was written; RFC-0984 §Future Work names them as follow-on work once the policies exist. The four canonical policies are implemented, so this mission authors the four vectors, exercises them as tests and records them in the RFC."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0984
    - mission:0984-the-epoch-retention-policy-seam
---

# Mission `0984-canonical-policy-behaviour-vectors` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Implemented 2026-12-18.

RFC-0984 §Test Vectors records the behaviour vectors as outstanding and
§Future Work names them once the policies exist. The four canonical policies —
`METHOD_SET_ONLY`, `DOCUMENT_HIGH_WATER`, `APPEND_ONLY_LEDGER` and
`MARK_AND_REPORT` — now exist in `crates/octo-ident/src/retention.rs`, so the
condition is met. RFC-0984 v0.3.13 publishes TV-0984-1 through TV-0984-4 in
§Test Vectors and marks the behaviour vectors landed in §Future Work.

## RFC

RFC-0984 (Networking): The Epoch Retention Policy Seam — §Test Vectors and
§Future Work.

## Precedence and dependencies

- **Requires RFC-0984** §Test Vectors for the vector shape and §R2 for the
  `admit` contract.
- Depends on `missions/archived/completed/0984-the-epoch-retention-policy-seam.md` for
  `EpochRetentionPolicy`, `EpochAdmissionInput`, `EpochAdmission` and the four
  canonical policy implementations.

## What exists, measured

| Canonical policy      | Id       | Enforcement   | Strength         | Behaviour vector |
| --------------------- | -------- | ------------- | ---------------- | ---------------- |
| `METHOD_SET_ONLY`     | `0x0001` | `ReportsOnly` | `Unretained`     | TV-0984-1        |
| `DOCUMENT_HIGH_WATER` | `0x0002` | `Refuses`     | `Marked`         | TV-0984-2        |
| `APPEND_ONLY_LEDGER`  | `0x0003` | `Refuses`     | `Ledgered`       | TV-0984-3        |
| `MARK_AND_REPORT`     | `0x0004` | `ReportsOnly` | wrapped medium's | TV-0984-4        |

The policy values, strengths and admission outcomes are defined in
`crates/octo-ident/src/retention.rs`; the write boundary that invokes them is in
`crates/octo-ident/src/registry.rs` and
`crates/octo-ident-storage/src/did_registry.rs`.

## Target

Publish one behaviour vector per canonical policy, in the shape RFC-0984 §Test
Vectors names:

- **Author the four vectors.** For each of `METHOD_SET_ONLY`,
  `DOCUMENT_HIGH_WATER`, `APPEND_ONLY_LEDGER` and `MARK_AND_REPORT`, give a
  stored document (or stored state), an incoming document and the expected
  outcome under that policy's `admit`, including the refusal or mark where the
  policy's enforcement class and contract require one.
- **Exercise them as tests.** Implement each vector as a test through the pure
  policy interface (no storage, clock or randomness), under a new test file in
  `crates/octo-ident/tests/`.
- **Record them in the RFC.** Add the vectors to RFC-0984 §Test Vectors, remove
  the "outstanding" paragraph, mark the behaviour-vector bullet under §Future
  Work as landed and add the RFC version row and Status update.
- **Distinguish the policies.** Each vector's expected outcome must turn on the
  behaviour that separates its policy from the other three — the
  `ReportsOnly`/`Refuses` class, the medium's strength, or the mark the policy
  returns — not on a shared default.

## Acceptance Criteria

- [x] Each of the four canonical policies has one behaviour vector with a stored
      document, an incoming document and an expected outcome. TV-0984-1 through
      TV-0984-4 are in RFC-0984 §Test Vectors and in
      `crates/octo-ident/tests/tv_0984_canonical_policy_vectors.rs`.
- [x] Each vector is exercised by a test over the pure policy interface, and
      changing that vector's policy to a different canonical policy changes the
      outcome or the declared contract as the vector states. Each test asserts
      its own policy's outcome and the same input under the other canonical
      policies, turning on the differing enforcement class, strength or mark.
- [x] Refusing policies return the RFC-0984 §R2 refusal for the vector's input;
      `ReportsOnly` policies return `AdmittedWithMark` where they detect a
      reuse rather than silently admitting it. TV-0984-2 returns
      `EpochEvicted { epoch: 9 }`; TV-0984-3 returns `EpochReused { epoch: 7 }`;
      TV-0984-4 returns `AdmittedWithMark` with `RecordLoss` at epoch 9 and
      `EvictedEpochReuse` at epoch 7.
- [x] RFC-0984 §Test Vectors carries the four vectors in place of the
      outstanding paragraph, §Future Work marks the item landed, and the RFC
      version history records the change. RFC-0984 v0.3.13 records all three.
- [x] No vector is claimed in prose without the test that exercises it. The RFC
      table names the test module and every vector has a passing test in
      `tv_0984_canonical_policy_vectors.rs`.

## Key Files to Modify

- `crates/octo-ident/src/retention.rs` — the four policy implementations and
  their admission behaviour.
- `crates/octo-ident/src/registry.rs` —
  `EpochRetentionPolicyRegistry::builtin` and the policy lookup a test needs.
- a new test file under `crates/octo-ident/tests/` — the four behaviour vectors.
- `rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md` —
  §Test Vectors, §Future Work and the version history.

## Notes

- RFC-0984 §Test Vectors currently says the vector is "required before this RFC
  leaves Draft"; the RFC is Accepted and the policies now exist, so this mission
  lands the vector the text requires.
- `MARK_AND_REPORT` wraps `DOCUMENT_HIGH_WATER`; its vector's expected outcome
  states the wrapped medium's mark and the union gap set the RFC declares.
