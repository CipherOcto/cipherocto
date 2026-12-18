---
name: 0985-cross-chain-params-migration
description: "CLOSED — RFC-0985 v0.6.0 §C1.4.2 settles cross-chain params migration as an amendment to the destination chain, not a protocol operation: there is no migration payload, write path or source-chain authority. Moving a chain's configuration to another chain is an ordinary amendment to the destination through §C2 and §C5, inheriting the destination's genesis-fixed authority, proof context, epoch boundary, conflict rules, UnconfiguredChain refusal and per-chain isolation. Store-level and executor-level tests cover the success path and each refusal, with the source and a third chain left unchanged."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - mission:0985-the-configuration-carrier
---

# Mission `0985-cross-chain-params-migration` v1.0

## Status

**Closed 2026-12-18.** RFC-0985 v0.6.0 §C1.4.2 settles cross-chain params
migration as an amendment to the destination chain and defines no migration
payload, write path or source-chain authority. The existing §C2 `amend_params`
path and §C5 executor carry the migration, so the implementation adds tests
rather than a new write path.

> **History — the blocker when this mission was filed.**
>
> RFC-0985 §Future Work put cross-chain params migration out of scope: a
> chain's params are its own. Moving a chain's configuration to another chain
> had no authority, epoch boundary, conflict rule or refusal case in any
> Accepted RFC, so this mission was deferred until an Accepted RFC specified
> them. RFC-0985 v0.6.0 settles that question without inventing a new path.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C1.4.1, §C1.4.2, §C2,
§C3, §C5.3 and §Future Work ("Cross-chain params migration").

## Precedence and dependencies

- **Requires RFC-0985 v0.6.0** §C1.4.2 for the migration rule.
- Depends on `missions/archived/completed/0985-the-configuration-carrier.md` for
  `ChainConfigStore`, `amend_params` and `PayloadApplier`/`ProposalExecutor`.

## What was implemented

- **The rule is stated.** §C1.4.2 says a chain's params are its own, so moving
  configuration values from one chain to another is an ordinary amendment to
  the **destination** chain through §C2 and §C5. The migration inherits the
  destination's genesis-fixed authority and governance model, a proposal whose
  `chain_id` names the destination, a proof over the destination's amendment
  context, the destination's `amendment_delay_epochs` boundary, the
  destination's pending-amendment conflict rules, `UnconfiguredChain` for a
  destination with no genesis record, and per-chain isolation. RFC-0985 defines
  no migration `PayloadKind` and no call that writes to two chains, and an
  implementation must not add a cross-chain write path.
- **The success path is tested at both layers.** A store test amends the
  destination with the source chain's params through `amend_params`, and an
  executor test executes an `Approved` destination proposal through
  `ChainParamsApplier` and `GovernanceProposalExecutor`, producing a pending
  destination amendment at `10 + 3 = 13` while the source chain and a third
  chain stay unchanged.
- **Each refusal is tested.** The destination's own authority is required
  (`InvalidAuthority` for the source authority's DID), a proof over the source
  chain's context is refused (`ProofRejected`), a proposal naming the source
  chain is refused (`ChainMismatch`), a destination with no genesis refuses
  (`UnconfiguredChain`) at the store and executor, an early boundary is refused
  (`DelayNotElapsed`), and a second entry for the destination epoch is refused
  (`AmendmentConflict`).
- **Other chains stay isolated.** The tests assert the source and a third
  chain keep their active params and empty pending lists through the
  destination's amendment and boundary resolution.

## Acceptance Criteria

- [x] The accepted RFC specifies migration authority, epoch boundary, conflict
      handling and refusal cases.
- [x] The implementation routes through the authority-checked amendment path and
      the executor, with no bypass.
- [x] Tests cover the success case and each named refusal, including a
      destination chain with no genesis record.
- [x] A migration between two chains leaves every other chain's params,
      pending amendments and scope mappings unchanged.
- [x] No cross-chain params mutation exists before the RFC decision was
      accepted.

## Key Files Modified

- `rfcs/accepted/networking/0985-the-configuration-carrier.md` — §C1.4.2, the
  Future Work resolution and v0.6.0 Version History row.
- `crates/octo-ident/src/chain_config.rs` —
  `cross_chain_migration_is_an_amendment_to_the_destination`.
- `crates/octo-governance/src/executor.rs` —
  `cross_chain_params_migration_routes_through_destination_executor`.

## Notes

- No production code path changed; the migration uses the existing
  `amend_params` and `ChainParamsApplier` write.
- A third chain is never read or written by a migration between two chains
  because `ChainConfigStore` keys all state by `ChainId`.
