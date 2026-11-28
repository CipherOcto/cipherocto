---
name: 0975e-artifacts-take-the-key
description: "The artifacts that store an identity — the registries, the vault's owner, the specialized node record and the ZK capability's public inputs — either take the identity as a string or derive it from a hint the caller supplies. RFC-0975 makes their write paths take the key and derive, and it classifies the tree's stored rows as rewritable or markable so that the first data is handled by a rule rather than by an improvisation."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-27T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0975
    - RFC-0976
    - 0976a-derived-identity-and-key-holder-proof
    - 0976c-unverified-identity-marker
---

# Mission `0975e-artifacts-take-the-key`

> **CLAIMED 2026-11-28.**
>
> RFC-0975 was promoted to Accepted on 2026-11-28, so the RFC-pending blocker that
> held this mission is cleared. The mission is claimed and ready to implement, and
> the claim is the maintainer's, per `docs/05-process/engineering-rules.md` §Git
> workflow — the user initiates the claim.

## Status

**Claimed 2026-11-28.** RFC-0975 was promoted to Accepted on
2026-11-28, which cleared this mission's blocker. This mission implements **RFC-0975 Phase 2
(the artifacts)**.

**The phase lands with the first data that needs it.** There is no stored DID and no
artifact holding an identity today, so the migration has nothing to migrate. The
mechanism is implemented and inert, and the classification is decided now.

## RFC

RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

## Dependencies

Missions that must be completed before this one:

- `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` — the derived
  identity the write paths take.
- `missions/claimed/0976c-unverified-identity-marker.md` — the marker the migration
  writes.
- `missions/claimed/0975b-paid-query-payload-derives-the-ledger-holder.md` — the
  ledger's convention this phase amends.

## Scope

### In Scope

- The registries' write paths in `crates/octo-ident-storage/src/did_registry.rs`: they
  take the key, and the consistency check binds the document to the derived identity.
- The vault's owner in `crates/octo-vault/src/lib.rs`: the owner is derived at the
  boundary, and the vault's primary key is written from the derived value.
- The specialized node record's holder in
  `crates/octo-network/src/specialized/node_record.rs`: the record's `holder_did` is
  the derived value.
- The ZK capability's public inputs in `crates/octo-cap-zk/src/lib.rs`: they carry the
  derived DID.
- The **migration classification** — rewrite what derives, mark what does not — and the
  ledger's convention amendment.

### Out of Scope

- The protocols that carry the key, which are the other RFC-0975 missions.
- The **adjudication** of a marked row, which is an operator's audited decision.
- Destroying, rewriting or refunding a marked row automatically.

## Acceptance Criteria

- [x] Each write path takes the **key**, and writes the derived identity. A caller
      cannot file a spelling, because a caller cannot supply one.
- [x] The registry's write path binds the document's key to the identity it stores, and
      refuses a document whose key does not derive the DID it names.
- [x] The vault's owner is derived at the boundary, and the vault's primary key is
      written from the derived value. The vault's owner is a **subject of the record
      and the actor that created it**, so Rule G1 applies to it.
- [x] The specialized node record's holder is the derived value, and the bind path
      that writes it derives it rather than copying it.
- [x] The ZK public inputs carry the derived DID, and the ZK mint derives it locally
      from the holder's key rather than being handed a string.
- [x] The migration classifies every row: **rewrite** where the identity derives, and
      **mark** where it does not. A row that cannot be **read** still aborts the
      migration as a whole.
- [x] A migration that aborts leaves the artifact **unmigrated and readable** in its
      pre-migration state, and the abort is reported.
- [x] The ledger's convention is amended so that a holder it cannot derive is refused on
      the write path, and a stored row it cannot canonicalize is marked rather than
      fatal.

### Type Coverage

| RFC type                          | Implemented by |
| --------------------------------- | -------------- |
| The registries' write paths       | This mission   |
| The vault's owner                 | This mission   |
| The node record's holder          | This mission   |
| The ZK public inputs              | This mission   |
| The migration classification      | This mission   |
| The ledger's convention amendment | This mission   |

No RFC type is left unaccounted for.

### Implementation Guide

- `docs/07-developers/key-travel-implementation-guide.md`

## Claimant

@mmacedoeu (claimed 2026-11-28)

## Implementation

**The registry's write path takes the key.** `crates/octo-ident/src/registry.rs`:
`DidRegistry::register` now takes the **public key** beside the document, and the row's
key is **derived** from it (`canonical_hash_for_key`). `revoke` takes the key alone —
the row it names is the derived identity, so there is no spelling to supply and no
spelling to get wrong. The A5 binding survives in the only form that is left: a
document whose key is not the key passed is refused with `HashMismatch`, because a
record whose contents belong to another key is a record filed under the wrong
identity. The RFC-0010 cutover placeholder (a row whose key field carries the hash)
is now a **stored** row's shape rather than a write path's: the write path derives
the canonical hash, and the migration rewrites the stored placeholders.

`crates/octo-identity-resolver-node/src/handlers/registration.rs`: the registration
path now **binds the named DID to the document's key** at the boundary — the derived
hash and the DID the request names must be the same identity, and the refusal names
both values.

**The vault's owner is derived.** `crates/octo-cli/src/commands/identity.rs`:
`derived_active_did` computes the wallet's DID from the key the wallet holds and
checks the wallet's index against it; a store whose index and key disagree is a store
nobody may scope an owner by. `crates/octo-cli/src/commands/vault.rs`: the vault's
owner is that derived value.

**The node record's holder is derived.** `crates/octo-network/src/specialized/node_record.rs`:
`HolderDid::from_key` derives the holder's canonical DID from the node's own key.
`crates/octo-cli/src/commands/network.rs`: the bind path derives the holder and
treats `--holder-did` as an **echo** (RFC-0976 Rule G5) — a value that does not name
the identity the node's own key derives is refused.

**The ZK public inputs carry the derived DID.** `crates/octo-cap-zk/src/lib.rs`: the
mint takes the holder's **public key**, derives the canonical DID, and refuses a
public input whose holder is not that derivation (`ZkMintError::HolderDidNotDerived`,
which names both values). The public inputs' holder is therefore a derived value on
the wire, and the message root binds it.

**The migration classifies: rewrite what derives, mark what does not.**
`crates/quota-router-storage/src/stoolap_spend_ledger.rs`: a row the migration cannot
canonicalize is **marked** (`NoKeyAvailable`) and kept, and the migration continues.
Two rows that would land on one key, and two spellings of one identity, are both
**marked** (`ContradictsItsKey`) and neither is rewritten — the migration cannot merge
two balances, so it keeps both and records the doubt. The marks are written in the
**same transaction** as the rewrites, so a committed migration never leaves a
rewritten row unmarked. The abort-as-a-whole rule survives for a row the migration
cannot **read** (a storage failure), and only for that.

**The ledger's convention is amended.** The write path refuses a holder it cannot
derive (mission 0975b), and a stored row it cannot canonicalize is marked rather than
fatal. The vectors that pinned the old rule are amended: TV-0862-14c/-14d/-14f/-14g
now assert the marking, and TV-0862-14 asserts that the write path takes no spelling
at all.

**The gate's baseline is empty.** The three findings this mission migrated — the ZK
public inputs, the verifier's copy of them, and the settlement envelope's holder — are
now **reviewed exemptions**, each naming the rule it rests on and why the value is
derived rather than asserted. The gate reports **zero** findings.

## Pull Request

#

## Notes

**Why the classification is decided now.** The tree has no stored identity, so the
migration is a no-op today and the tempting thing is to leave it unwritten until there
is something to migrate. That is how a classification gets decided twice: once in a
hurry, against live data. Deciding it now costs a paragraph.

**The marker is the answer to "what if it does not derive".** The alternatives are to
destroy the row or to leave it silently wrong. Both are worse than marking it.

**What must not happen.**

**Do not destroy a row that does not derive.** Mark it, keep it, and report the
balance it holds.

**Do not abort the whole migration on one doubtful row.** Abort only on a row that
cannot be **read**. A doubt about a spelling must not strand every other row's
migration, and it must not cost a holder a balance.
