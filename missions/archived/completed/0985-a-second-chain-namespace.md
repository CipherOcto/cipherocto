---
name: 0985-a-second-chain-namespace
description: "CLOSED — RFC-0010 v1.8 allocates cipherocto-testnet as the second RFC-allocated chain namespace with pinned tag bytes and the Rfc classification, and RFC-0985 v0.5.0 §C1.4.1 states the per-chain isolation rule: each chain's genesis, active params, pending amendments and retention_scope_policy are keyed by its ChainId and independent of every other chain. The code carries both tags and tests cover both RFC literals, a user literal, independent two-chain configuration, and a scope mapped on one chain being refused on the other."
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

## Status

**Closed 2026-12-18.** RFC-0010 v1.8 allocates `cipherocto-testnet` as the
second RFC-allocated namespace and RFC-0985 v0.5.0 §C1.4.1 states the per-chain
isolation rule. `crates/octo-ident/src/chain.rs` carries both tags and
`crates/octo-ident/src/chain_config.rs` and
`crates/octo-ident/src/in_memory_did_registry.rs` carry tests proving the two
chains' configuration, pending amendments and policy mappings are independent.

> **History — the blocker when this mission was filed.**
>
> `RFC_CHAIN_NAMESPACES` was an RFC allocation and held one entry. Nothing in
> RFC-0985 made a second chain easy, and adding a second namespace tag is a
> normative allocation that only an Accepted RFC can make. The mission was
> deferred on that allocation; RFC-0010 v1.8 has now made it, and this mission
> implements it.

## RFC

RFC-0010 (Process): Canonical DID Codec — §ChainId Namespace Extension,
§Second RFC-allocated namespace; RFC-0985 (Networking): The Configuration
Carrier — §C1.4, §C1.4.1, §Future Work ("A second chain namespace").

## Precedence and dependencies

- **Requires RFC-0010 v1.8** for the second chain-namespace allocation.
- **Requires RFC-0985 v0.5.0** §C1.4 and §C1.4.1 for chain genesis, chain
  configuration and the per-chain isolation rule.
- Depends on `missions/archived/completed/0985-the-configuration-carrier.md` for
  `ChainParams`, `ChainGenesis` and `ChainConfigStore`.

## The blocker, as it stood before the allocation

| Fact                                                                                                                                                    | Where                                                        | State at filing      |
| ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | -------------------- |
| `RFC_CHAIN_NAMESPACES` held one entry, `CIPHEROCTO_MAINNET_TAG`                                                                                         | `crates/octo-ident/src/chain.rs`                             | one namespace        |
| `ChainNamespace` classified a tag as `Rfc` only when it was in `RFC_CHAIN_NAMESPACES`                                                                   | `crates/octo-ident/src/chain.rs`                             | one RFC tag          |
| RFC-0985 §Future Work recorded that nothing assumed one chain and nothing made a second chain easy, because `RFC_CHAIN_NAMESPACES` is an RFC allocation | `rfcs/accepted/networking/0985-the-configuration-carrier.md` | no second allocation |
| An Accepted RFC allocating a second chain-namespace tag                                                                                                 | none                                                         | absent — blocked     |

## What was implemented

- **The allocated tag is in the table.** `CIPHEROCTO_TESTNET` (`cipherocto-testnet`)
  and `CIPHEROCTO_TESTNET_TAG`
  (`BLAKE3-256(b"cipherocto/chain-namespace/v1" || b"cipherocto-testnet")`
  truncated to 15 bytes) are in `RFC_CHAIN_NAMESPACES` next to
  `CIPHEROCTO_MAINNET_TAG`, pinned to the RFC-0010 v1.8 bytes. A test derives
  the tag from the literal and asserts the pinned constant, and TV-11 asserts
  the canonical 17-byte layout.
- **The second chain's configuration is its own.** `ChainConfigStore` keys the
  bound genesis, active params, pending amendments and `retention_scope_policy`
  by `ChainId` (RFC-0985 §C1.4.1). A test binds both RFC namespaces with
  different params and scope maps, proves an amendment naming mainnet leaves
  testnet's active params, pending list and high-water epoch untouched, and
  proves a proof bound to mainnet's context is refused against testnet with
  `ProofRejected`.
- **Chain-scoped lookups stay isolated.** A registry test binds both RFC
  namespaces under `ScopeMapped` with different scope maps: a scope mapped only
  on the sibling chain is refused `ScopeNotMapped` on the chain that names it,
  and a scope mapped on both is admitted on both. An amendment naming one
  chain cannot amend the other (`ChainMismatch` for a proposal naming the other
  chain; `ProofRejected` for a proof over the other chain's context).
- **Classification tests cover both RFC tags and a user tag.** TV-12 asserts
  both RFC literals classify `Rfc` with distinct tags while `partner-mainnet`
  still classifies `User`.

## Acceptance Criteria

- [x] The allocated second tag is in `RFC_CHAIN_NAMESPACES` with pinned bytes
      and a test that derives and asserts them.
- [x] The two chains hold independent genesis, active params, pending
      amendments and `retention_scope_policy`; a configuration read for one
      chain never returns the other's.
- [x] A document on one chain cannot be admitted under the other chain's policy
      mapping, and an amendment naming one chain cannot amend the other.
- [x] Chain-namespace classification tests cover both RFC tags and a user tag.
- [x] No second chain namespace was added before the RFC allocation was
      accepted.

## Key Files Modified

- `crates/octo-ident/src/chain.rs` — `CIPHEROCTO_TESTNET`,
  `CIPHEROCTO_TESTNET_TAG`, `RFC_CHAIN_NAMESPACES` and classification tests.
- `crates/octo-ident/src/lib.rs` — exports of the new constants.
- `crates/octo-ident/src/chain_config.rs` — two-chain isolation test.
- `crates/octo-ident/src/in_memory_did_registry.rs` — per-chain scope-mapping
  refusal test.
- `crates/octo-ident/tests/chain_namespace_tv.rs` — TV-11 and TV-12.
- `rfcs/accepted/process/0010-canonical-did-codec.md` — the v1.8 allocation.
- `rfcs/accepted/networking/0985-the-configuration-carrier.md` — §C1.4.1 and
  the Future Work update.

## Notes

- `"cipherocto-mainnet"` and `"cipherocto-testnet"` are the two RFC-allocated
  namespaces; arbitrary tags still fall in `NamespaceVariant::User`, not `Rfc`.
- The allocation fixes the namespace literal and tag only; it names no genesis
  authority DID, genesis epoch or params value. Each chain's `ChainGenesis` is
  bound by its deployment through `ChainConfigStore`.
