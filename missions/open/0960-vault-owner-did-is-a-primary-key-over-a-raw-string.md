---
name: 0960-vault-owner-did-is-a-primary-key-over-a-raw-string
description: "The vaults table's primary key is (chain_id, owner_did, asset_id) with owner_did as TEXT, and the derived vault_id hashes the raw owner_did bytes. A canonicalizing variant exists and is correct, but it is not the only path: the unchecked derivation is public, its guards are debug_assert and vanish in release, the column type is a bare String alias documented as opaque, and the read path filters by the raw string. Two spellings of one owner are therefore two vaults, and a vault holds a balance. Measured since filing: the tree's other keyed DIDs are BLOB(32), the fork does not enforce CHECK at all, the canonicalizer refuses every existing vault fixture, and the one cross-RFC join that depended on owner_did being TEXT has already been removed. Measured in v1.2: no production code derives a vault id, and the only production insert into the vaults table cannot write a v013 row at all, so nothing is producing vault rows today."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.2"
  depends_on:
    - RFC-0873
    - RFC-0960
    - mission:did-octo-method-specification-and-scoped-namespace
---

# Mission `0960-vault-owner-did-is-a-primary-key-over-a-raw-string` v1.2

## Status

Open. Found while measuring the blast radius of the scoped-DID namespace: the
`vaults` table is the one place where an unconstrained DID string is part of a
primary key, and the row it keys holds a balance.

v1.1 added four measurements that change the shape of the decision. v1.2 adds
two more (§Measured 5 and §Measured 6) that together show the defect is not
reachable today — there is no production writer of a vault row — while leaving
the finding itself unchanged.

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

## Measured since filing

Six measurements, each of which moves the decision.

### 1. RFC-0960 does specify this shape, and its wording is the defect

The v1.0 filing said the choice "belongs in RFC-0960". RFC-0960 does name the
shape, in §Vault Substrate:

```text
owner_did    TEXT     NOT NULL   -- DID (canonical serialization per calling domain; opaque to substrate)
```

So this is not an unspecified gap — it is a specified one, and "opaque to
substrate" is the sentence that licenses the defect. It contradicts RFC-0873
Rules F8/F9, which the same crate cites in `VaultError::OwnerDidNotCanonical`.
Fixing the substrate therefore means amending that RFC line, not merely
choosing an implementation.

### 2. Every other keyed DID in the tree is `BLOB(32)`

`chain_metadata.operator_did`, `policy_registry.registrant_did`, and
`registered_by_did` / `revoked_by_did` are all `BLOB(32)`. The vault's `TEXT`
owner DID is the outlier, so "canonicalize the key in place" would leave the
vault as the one keyed DID in the tree that stores a spelling.

### 3. The fork does not enforce `CHECK` — so neither option is substrate-enforced

`crates/quota-router-storage/migrations/v020__policy_registry_columns_v2.sql`
records the constraint directly:

```text
3. CHECK clauses are accepted-but-not-enforced at runtime
   (per v017/v019 substrate recon); the BLOB length invariants
   are application-layer load-bearing via the registry's INSERT
   path (column-by-column writes, no fork-side CHECK firing).
```

`v019` repeats it for the bridge table, and adds that the fork does not enforce
a composite `PRIMARY KEY` on BLOB columns either. The v1.0 filing framed
"`BLOB(32)` plus CHECK" as the disciplined alternative; in enforcement terms it
is not. The CHECK is documentation. Whichever column type is chosen, the
guarantee has to be made in the Rust write path, which makes the write path — not
the DDL — the load-bearing part of the fix.

### 4. Making the canonical path the only path breaks every existing fixture

`canonical_owner_did` delegates to `octo_ident::did_forms::parse_identity_did`,
which accepts only a 64-hex-character legacy form and `did:octo:z` plus a 42-44
character base58btc payload, refuses the retired base32 spelling, and answers
`UnrecognizedShape` for everything else. No vault fixture uses a real DID:

- `octo-vault` tests, examples and lib tests: `did:octo:test-alice`,
  `did:octo:alice`, `did:octo:bob`, `did:octo:round-trip-alice`
- `octo-cap-macaroon-vault` tests: `did:octo:test-alice`,
  `did:octo:integration-alice`
- `quota-router-storage` tests: `did:octo:provider-alice` and friends
- `octo-cli` vault tests: `did:octo:alice`, `did:octo:bob`

Every one of those is `UnrecognizedShape` today. So scope item 1 is not a
signature change plus a test: it means re-minting roughly forty fixture sites
onto real DID forms, and `tests/test_vectors.rs` deliberately pins the boundary
with empty and oversized owner DIDs through `vault_id_unchecked`, which has no
canonicalizing equivalent.

### 5. The one cross-RFC consumer of `owner_did` as TEXT is already gone

RFC-0903 and RFC-0959 both still carry
`LEFT JOIN vaults v ON v.owner_did = lu.user_id`. That join is dead prose:
`v019__litellm_user_vault_link.sql` records that the view carrying it was removed
for precisely this reason — "vaults.owner_did TEXT vs litellm_users.user_id
BLOB(16) join incompatibility" — and replaced by the `litellm_user_vault_link`
bridge table keyed on `vault_id`. So changing the column type has no live
cross-RFC consumer to break, and those two RFC SQL blocks should be corrected
when it lands.

### 6. No production code derives a vault id, and no production writer supplies an owner DID

Measured across the tree: `vault_id`, `vault_id_canonical` and
`canonical_owner_did` have **no caller outside tests, examples and their own
unit tests**. The only production `INSERT INTO vaults` is
`octo-vault-storage`'s `insert_vault`, which writes `(vault_id, chain_id, state)`
and supplies no `owner_did` at all — it cannot write a v013 row, and its test
hides that by hand-creating a three-column table. See mission
`vault-storage-insert-cannot-write-a-migrated-vault-row`.

So the defect this mission names is **not reachable today**: two spellings of
one owner would be two vaults, but nothing is writing vault rows. That does not
lower the priority — it raises the value of fixing the key before a writer
lands, because the moment one does, the wrong shape is baked into the schema
the first rows depend on.

## Scope

1. Make the canonicalizing path the **only** path. `vault_id` and
   `vault_id_unchecked` should not remain public ways to address a vault by an
   uncanonical owner DID. Cost: §Measured 4.
2. Make the primary key agree with the derived identifier. Either the key is
   over the canonical form, or the table stores the canonical `BLOB(32)` and the
   `TEXT` column stops being a key component. This is the decision that actually
   closes the defect. Note per §Measured 3 that neither option is enforced by the
   substrate.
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
- RFC-0960's "opaque to substrate" wording no longer licenses an uncanonical
  keyed DID, and the dead `owner_did = user_id` joins in RFC-0903 and RFC-0959
  are corrected.

## Why this is filed rather than attempted

Item 2 is a schema decision with a migration. The tree is pre-production, so
there is no compatibility argument for keeping the `TEXT` key, and the measured
evidence points at `BLOB(32)`: it is what every other keyed DID uses, and a
fixed-width 32-byte key cannot have two spellings, which closes the defect
structurally rather than by convention.

What is still owed before implementing is a decision the tree does not contain:
**what the 32 bytes are**. `parse_identity_did` yields a `WireDid`, and
`CanonicalCodec::wire_to_raw` decodes a canonical DID to a 32-byte payload, so
the natural answer is that `owner_did BLOB(32)` holds those payload bytes — under
which a legacy-hex spelling and its canonical spelling collapse to the same key
and the defect cannot recur. That choice changes `vault_id`'s derivation input
from variable-length UTF-8 to 32 bytes, so it also changes every pinned test
vector in `tests/test_vectors.rs`, and it needs the RFC-0960 amendment in
§Measured 1 to land in the same change.
