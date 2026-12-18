---
name: 0985-a-second-chain-namespace
description: "RFC-0985 §Future Work records that nothing in the configuration carrier assumes one chain and nothing makes a second chain easy, because RFC_CHAIN_NAMESPACES is a one-entry RFC allocation. A second chain namespace needs an Accepted RFC to allocate its tag and state its genesis binding before any code can carry it; this mission is deferred on that allocation."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - RFC-0010
    - RFC-0984
    - mission:0985-the-configuration-carrier
---

# Mission `0985-a-second-chain-namespace` v1.0

> **DEFERRED — blocked on an RFC allocation of a second chain namespace.**
>
> `RFC_CHAIN_NAMESPACES` is an RFC allocation and holds one entry. Nothing in
> RFC-0985 makes a second chain easy, and adding a second namespace tag is a
> normative allocation that only an Accepted RFC can make.

## Status

Deferred (2026-12-17). Owner: the RFC maintainers for chain-namespace allocations
(RFC-0010). Unblocking condition: an Accepted RFC adding a second tag to
`RFC_CHAIN_NAMESPACES` and specifying that chain's genesis and configuration
binding; this mission then moves to `missions/open/` and implements it.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C1.2, §C3, §Future Work
("A second chain namespace"); RFC-0010 (Process): Canonical DID Codec — §2
chain-namespace allocation.

## Precedence and dependencies

- **Requires RFC-0985** §C1.2 and §C3 for chain genesis and chain configuration.
- **Requires a new RFC allocation**: `RFC_CHAIN_NAMESPACES` is an RFC allocation
  and no Accepted RFC holds a second tag.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for
  `ChainParams`, `ChainGenesis` and `ChainConfigStore`.

## The blocker, measured

| Fact                                                                                                                                                    | Where                                                        | State                |
| ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | -------------------- |
| `RFC_CHAIN_NAMESPACES` holds one entry, `CIPHEROCTO_MAINNET_TAG`                                                                                        | `crates/octo-ident/src/chain.rs`                             | one namespace        |
| `ChainNamespace` classifies a tag as `Rfc` only when it is in `RFC_CHAIN_NAMESPACES`                                                                    | `crates/octo-ident/src/chain.rs`                             | one RFC tag          |
| RFC-0985 §Future Work records that nothing assumes one chain and nothing makes a second chain easy, because `RFC_CHAIN_NAMESPACES` is an RFC allocation | `rfcs/accepted/networking/0985-the-configuration-carrier.md` | no second allocation |
| An Accepted RFC allocating a second chain-namespace tag                                                                                                 | none                                                         | absent — blocked     |

## Target

Once an Accepted RFC allocates the second namespace:

- **Add the allocated tag.** Add the allocated tag to `RFC_CHAIN_NAMESPACES` in
  `crates/octo-ident/src/chain.rs`, with its pinned derivation bytes and a test
  that derives and asserts them.
- **Bind the second chain's configuration.** Give the second chain its own
  genesis record and active params through `ChainConfigStore`
  (`crates/octo-ident/src/chain_config.rs`) without sharing another chain's
  active params, pending amendments or `retention_scope_policy` mapping.
- **Keep chain-scoped lookups isolated.** Every config, genesis and policy
  lookup is keyed by chain so a document or amendment resolved for one chain
  cannot read another chain's configuration.
- **Extend the classification tests** so the second tag classifies as `Rfc`, the
  first tag still classifies as `Rfc`, and a `User` tag still does not.

## Acceptance Criteria

- [ ] The allocated second tag is in `RFC_CHAIN_NAMESPACES` with pinned bytes and
      a test that derives and asserts them.
- [ ] The two chains hold independent genesis, active params, pending amendments
      and `retention_scope_policy`; a configuration read for one chain never
      returns the other's.
- [ ] A document on one chain cannot be admitted under the other chain's policy
      mapping, and an amendment naming one chain cannot amend the other.
- [ ] Chain-namespace classification tests cover both RFC tags and a user tag.
- [ ] No second chain namespace is added before the RFC allocation is accepted.

## Key Files to Modify

- `crates/octo-ident/src/chain.rs` — `RFC_CHAIN_NAMESPACES`, the tag constant and
  its pinned derivation.
- `crates/octo-ident/src/chain_config.rs` — chain-keyed genesis, params and
  amendment state.
- `rfcs/accepted/process/0010-canonical-did-codec.md` — the allocation the
  Accepted RFC amendment updates.
- `crates/octo-ident/tests/chain_namespace_tv.rs` — the namespace test vectors.

## Notes

- `"cipherocto-mainnet"` is the only RFC-allocated namespace today; arbitrary
  tags fall in `NamespaceVariant::User`, not `Rfc`.
- The allocation and its genesis binding belong in an RFC first; this mission
  implements the accepted allocation and adds no tag of its own.
