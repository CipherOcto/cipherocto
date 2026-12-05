---
name: 0960-vault-owner-did-is-a-primary-key-over-a-raw-string
description: "The vaults table's primary key is (chain_id, owner_did, asset_id) with owner_did as TEXT, and the derived vault_id hashes the raw owner_did bytes. A canonicalizing variant exists and is correct, but it is not the only path: the unchecked derivation is public, its guards are debug_assert and vanish in release, the column type is a bare String alias documented as opaque, and the read path filters by the raw string. Two spellings of one owner are therefore two vaults, and a vault holds a balance."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0873
    - RFC-0960
    - mission:did-octo-method-specification-and-scoped-namespace
---

# Mission `0960-vault-owner-did-is-a-primary-key-over-a-raw-string` v1.0

## Status

Open. Found while measuring the blast radius of the scoped-DID namespace: the
`vaults` table is the one place where an unconstrained DID string is part of a
primary key, and the row it keys holds a balance.

## The finding

`vaults` is keyed by `(chain_id, owner_did, asset_id)`, and `owner_did` is
`TEXT NOT NULL`. The derived identifier hashes the owner DID's **raw bytes**:

```text
vault_id = BLAKE3("cipherocto/vault/v1/" + chain_id + owner_did + asset_id)
```

with `owner_did.as_bytes()` described in the source as variable-length UTF-8.
The substrate's own type is a bare alias, and its comment says so plainly:

```rust
pub type OwnerDid = String;
```

> At the vault layer we accept either form via the canonical-serialization
> conventions of the calling domain — the `TEXT` column is opaque to the
> substrate.

RFC-0873 Rule F8 says the opposite for a DID in a primary key: the boundary that
holds it MUST NOT record a shape it does not own, and Rule F9 says a DID in a
primary key is migrated, never dual-written — "two spellings of one owner are
two vaults". The vault crate knows this. It has `VaultError::OwnerDidNotCanonical`
and two functions that do the right thing:

| Function              | Canonicalizes | Returns                               |
| --------------------- | ------------- | ------------------------------------- |
| `canonical_owner_did` | yes           | `Err(OwnerDidNotCanonical)`           |
| `vault_id_canonical`  | yes           | `Err(OwnerDidNotCanonical)`           |
| `vault_id`            | **no**        | `VaultId`, guards are `debug_assert!` |
| `vault_id_unchecked`  | **no**        | `VaultId`, no guards                  |

So the correct path exists and the incorrect one is public alongside it. The
guards on `vault_id` are `debug_assert!`, and the source states the consequence:
"release builds trust callers, debug builds catch production bugs early".

Three further surfaces take the raw string:

- `VaultOwnerIndex::vaults_for_owner(owner_did: &str)` filters by the raw
  string, so a caller with a different spelling reads **no vaults** rather than
  the owner's vaults.
- `Vault.owner_did` is typed `OwnerDid`, which is `String`.
- `MAX_OWNER_DID_LEN = 256` is a DoS bound, not an identity check. Its comment
  says it "covers the longest realistic DID form (`did:octo:` + namespace +
  identifier)", which explicitly anticipates a namespace segment — that is, a
  scoped DID.

## Why it matters

A vault holds a balance. Two spellings of one owner produce two primary-key rows
and two `vault_id`s, so the canonicalization that `vault_id_canonical` performs
is defeated one layer down: the derived identifier collapses, but the table's key
does not. The failure is silent — nothing errors, and the owner sees fewer vaults
than they own.

The tree already tracks this class of defect. `scripts/lint-asserted-identity.py`
flags the four string-carrying identity types by name, `WireDid`, `Did`,
`HolderDid` and `OwnerDid`, and notes that the last two are aliases of `String`
so a scanner looking only for `String` would miss them. That gate is the natural
home for the guard this mission needs.

## Scope

1. Make the canonicalizing path the **only** path. `vault_id` and
   `vault_id_unchecked` should not remain public ways to address a vault by an
   uncanonical owner DID.
2. Make the primary key agree with the derived identifier. Either the key is
   over the canonical form, or the table stores the canonical `BLOB(32)` and the
   `TEXT` column stops being a key component. This is the decision that actually
   closes the defect.
3. Replace the `debug_assert!` guards with a release-visible refusal, or remove
   the unchecked entry point so there is nothing to guard.
4. Make the read path agree with the write path. `vaults_for_owner` must not
   return nothing because the caller's spelling differs from the stored one.
5. Decide whether `OwnerDid` stays a `String` alias. If it does, the boundary
   that accepts it must canonicalize; if it does not, the type should carry the
   canonical form so the compiler enforces it.

## Acceptance criteria

- No public path derives a `vault_id` from an uncanonical owner DID.
- The primary key cannot admit two rows for one owner under two spellings, and a
  test proves it.
- A release build refuses an uncanonical owner DID rather than trusting the
  caller.
- `vaults_for_owner` returns the owner's vaults under any accepted spelling of
  the owner's DID.
- The asserted-identity gate's treatment of `OwnerDid` reflects the outcome.

## Why this is filed rather than attempted

Item 2 is a schema decision with a migration, and the tree is pre-production, so
there is no compatibility argument for keeping the `TEXT` key — but there is a
choice between canonicalizing the key in place and moving it to the
`BLOB(32)`-plus-CHECK discipline the rest of the tree already uses for keyed
DIDs. That choice belongs in RFC-0960, not in a commit.
