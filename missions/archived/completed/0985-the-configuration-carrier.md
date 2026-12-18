---
name: 0985-the-configuration-carrier
description: "Implements RFC-0985, the configuration carrier. The tree has no chain genesis params, no proposal payload with a derived identity, no pending/active amendment pair, no payload applier registry or executor, no mission-scoped narrowing bounds, and no retained epoch record. This mission lands phases 1 to 7 of RFC-0985 so a chain's configuration, its amendments and its retention history are carried by agreed artifacts, closing the 2-cycle with RFC-0984."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  pair: 2-Cycle Atomic Promotion
  depends_on:
    - RFC-0985
    - RFC-0984
    - RFC-0983
    - RFC-0979
    - RFC-0978
    - mission:0983-authorized-writes-to-a-did-document
---

# Mission `0985-the-configuration-carrier` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Created 2026-12-17 from Accepted RFC-0985 v0.3.5 and RFC-0984 v0.3.12.
This mission is the pair owner for the RFC-0984 / RFC-0985 2-cycle and the
fourth mission in the post-0981 precedence order.

## 2-Cycle Atomic Promotion gate

RFC-0984 and RFC-0985 are one mechanism split across two documents: RFC-0984
requires RFC-0985's `ChainGenesis` to bind a regime to a chain, and RFC-0985
requires RFC-0984's `RetentionStrength`. Both are Accepted (2026-12-16), so the
gate is satisfied and both missions are claimable together. This mission's YAML
lists both RFC numbers under `depends_on` and carries the
`pair: 2-Cycle Atomic Promotion` metadata block, as the gate requires. Sister
mission `0984-the-epoch-retention-policy-seam` names this mission as the pair
owner and carries the same block plus a cross-sibling `depends_on` entry.

## RFC

RFC-0985 (Networking): The Configuration Carrier

## Precedence and dependencies

- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) and **RFC-0984**
  (Accepted 2026-12-16, v0.3.12) — the paired half.
- **Requires RFC-0983**, whose authorized write §C7 routes ledger records
  through — mission `0983-authorized-writes-to-a-did-document`.
- **Requires RFC-0979** for the derivation and the `revoked_at` epoch unit §C8
  defines, and RFC-0978 for the apply contract.
- **Also relies on** RFC-0853, RFC-0855, RFC-0975, RFC-0976, RFC-0126,
  RFC-0009, RFC-0010 and RFC-0137 as named in RFC-0985 §Dependencies.

## What exists, measured

| Fact                                                                                                                                                                                                  | Where                                                                                                                     | State                                                |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| `ScopeKind::IDENTITY`                                                                                                                                                                                 | `crates/octo-scope/src/lib.rs`                                                                                            | present — §C10 already landed                        |
| `revoked_at` epoch unit on `VerificationMethod`                                                                                                                                                       | `crates/octo-ident/src/rich_document.rs`                                                                                  | present — §C8 already landed                         |
| `ChainId` and the RFC-0010 chain-namespace table                                                                                                                                                      | `crates/octo-ident/src/chain.rs`                                                                                          | present; `ChainParams` and `ChainGenesis` are absent |
| `ProposalPayload`, derived `proposal_id`, `PendingAmendment`, `ProposalExecutor`, `PayloadApplier`, `MissionParams`, `MissionBounds`, `EpochRetentionRecord`, `SignedEpochRecord`, `ConsistencyProof` | `crates/octo-governance-core/src/proposal.rs`, `crates/octo-governance/src/`, `crates/octo-network/src/mon/governance.rs` | absent                                               |

## Target

Bring the code to RFC-0985's phases as stated in its §Implementation Phases and
§Specification:

- **Phase 1** — `ChainParams`, `ChainGenesis`, `validate`, the unconfigured-chain
  refusal (§C1, §C11).
- **Phase 2** — `ProposalPayload`, the derived `proposal_id`, the
  storage-against-derivation test (§C4).
- **Phase 3** — `PendingAmendment`, the active/pending pair, the epoch boundary
  (§C3).
- **Phase 4** — `PayloadApplier` registry, `ProposalExecutor`, the
  `Approved → Executed` transition (§C5).
- **Phase 5** — `MissionParams`, `MissionBounds`, `validate_against` (§C6).
- **Phase 6** — `EpochRetentionRecord`, `SignedEpochRecord`, `ConsistencyProof`,
  `WholeChainRewrite` (§C7, §C9).
- **Phase 7** — the `revoked_at` epoch unit and `ScopeKind::IDENTITY` are
  already landed; this phase confirms them against §C8 and §C10.

## Acceptance Criteria

- [x] §C1 and §C11: a chain with no genesis refuses; a configured chain's params
      bind to its genesis.
- [x] §C2: a privileged write is refused unless the caller's authority matches a
      value fixed at genesis.
- [x] §C4: `ProposalPayload` produces a derived `proposal_id` over everything
      that determines its outcome, and a storage-against-derivation test pins it.
- [x] §C3: a pending amendment activates at its declared epoch boundary, and the
      active/pending pair never holds two active amendments.
- [x] §C5: `ProposalExecutor` applies an approved payload through the
      `PayloadApplier` registry and holds no independent authority.
- [x] §C6: mission-scoped settings narrow and never widen against
      `MissionBounds`.
- [x] §C7 and §C9: the retention record chains to its predecessor, a rewrite is
      detectable, and an extension policy's strength is recorded, not trusted.
- [x] §C8 and §C10: `revoked_at` is an epoch index and `ScopeKind::IDENTITY`
      remains the canonical value.
- [x] The RFC-0985 §Test Vectors entries are exercised by tests, and the
      workspace lints clean.

## Key Files to Modify

- `crates/octo-ident/src/chain.rs` — genesis binding alongside the namespace
  table.
- `crates/octo-governance-core/src/proposal.rs` — the payload field and the
  derived identity.
- `crates/octo-governance/src/` — the executor and the applier registry.
- `crates/octo-network/src/mon/governance.rs` — the `Approved → Executed`
  caller.
- `crates/octo-scope/src/lib.rs` — `ScopeKind::IDENTITY` (verify, already
  present).
- `crates/octo-ident/src/rich_document.rs` — `revoked_at` epoch unit (verify,
  already present).

## Notes

- Each phase is one claimable slice per RFC-0985 §Implementation Phases; this
  mission owns all seven so the RFC target is reached in one scope. A claimant
  may split the phases into follow-up missions if the scope is too large.
- RFC-0985 §Dependencies records that `request_context` has no Accepted RFC;
  RFC-0983 §Algorithms specifies its construction. This mission does not invent
  a second specification.
