---
name: 0985-cross-chain-params-migration
description: "RFC-0985 §Future Work puts cross-chain params migration out of scope: a chain's params are its own. Moving a chain's configuration to another chain has no authority, epoch boundary, conflict rule or refusal case in any Accepted RFC, so this mission is deferred until an Accepted RFC specifies them."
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

> **DEFERRED — blocked on an Accepted RFC specifying cross-chain params
> migration.**
>
> RFC-0985 §Future Work states: "Cross-chain params migration. Out of scope; a
> chain's params are its own." Any migration path needs a normative authority,
> epoch boundary, conflict rule and refusal set before an implementation may
> exist; the decision belongs to the RFC review, not to a mission.

## Status

Deferred (2026-12-17). Owner: the RFC-0985 maintainer. Unblocking condition: an
Accepted RFC (an amendment to RFC-0985 or a new RFC) specifying cross-chain
params migration; this mission then moves to `missions/open/` and implements it.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C2, §C3, §C5.3 and
§Future Work ("Cross-chain params migration").

## Precedence and dependencies

- **Requires RFC-0985** for the amendment path and the executor that a migration
  path must route through.
- **Requires an Accepted RFC decision** on cross-chain migration semantics;
  none exists today.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for
  `ChainConfigStore`, `amend_params` and `PayloadApplier`/`ProposalExecutor`.

## The blocker, measured

| Fact                                                                                                      | Where                                                        | State                                   |
| --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | --------------------------------------- |
| RFC-0985 §Future Work records cross-chain params migration as out of scope — a chain's params are its own | `rfcs/accepted/networking/0985-the-configuration-carrier.md` | out of scope                            |
| Chain configuration and amendment paths are per chain                                                     | `crates/octo-ident/src/chain_config.rs`                      | single-chain path only                  |
| Cross-chain migration authority, epoch boundary and refusal cases                                         | none                                                         | absent — no Accepted RFC specifies them |

## Target

Implement the migration path an Accepted RFC specifies, without bypassing the
existing authority checks:

- **Wait for the decision.** The amendment (or new RFC) must specify which
  authority may move params across chains, the epoch at which migrated params
  take effect, how the migration conflicts with the destination's existing
  params and pending amendments, and the refusal cases, including a destination
  with no genesis record.
- **Route through the existing write path.** Implement the migration through the
  authority-checked amendment path and the executor (RFC-0985 §C2, §C5.3); do
  not introduce a parallel write path or a second executor authority.
- **Isolate unrelated chains.** A migration between two chains must not alter a
  third chain's params or mappings.
- **Test every refusal.** Each refusal the accepted RFC names has a test, and
  the success case is exercised end to end.

## Acceptance Criteria

- [ ] The accepted RFC specifies migration authority, epoch boundary, conflict
      handling and refusal cases.
- [ ] The implementation routes through the authority-checked amendment path and
      the executor, with no bypass.
- [ ] Tests cover the success case and each named refusal, including a
      destination chain with no genesis record.
- [ ] A migration between two chains leaves every other chain's params,
      pending amendments and scope mappings unchanged.
- [ ] No cross-chain params mutation exists before the RFC decision is accepted.

## Key Files to Modify

- `rfcs/accepted/networking/0985-the-configuration-carrier.md` — the amendment
  (or the new RFC that supersedes this Future Work bullet).
- `crates/octo-ident/src/chain_config.rs` — the migration path beside
  `amend_params`.
- `crates/octo-ident/src/chain.rs` — chain binding for the migration payload.
- `crates/octo-governance/src/executor.rs` — the executor path the migration
  routes through.

## Notes

- RFC-0985 §C5.3's rule that the executor holds no independent authority applies
  to any migration path; the accepted RFC must say how the source and
  destination authorities are both satisfied.
- This mission does not invent migration semantics; the acceptance criteria are
  conditional on the accepted RFC naming them.
