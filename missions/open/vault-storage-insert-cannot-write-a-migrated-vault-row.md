---
name: vault-storage-insert-cannot-write-a-migrated-vault-row
description: "octo-vault-storage's insert_vault writes three columns, but the v013 migration it expects its caller to have applied declares ten, six of them NOT NULL and two of them part of the composite primary key. Its round-trip test hides the mismatch by hand-creating a three-column vaults table instead of running octo_vault::apply, so the adapter has never been exercised against the schema production uses. The function has no production caller, so nothing is failing today — but the adapter cannot do the one thing it exists to do."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0960
    - RFC-0206
    - mission:0960-vault-owner-did-is-a-primary-key-over-a-raw-string
---

# Mission `vault-storage-insert-cannot-write-a-migrated-vault-row` v1.0

## Status

Open. Found while measuring the vault owner-DID mission's scope item 1 — whether
any production path derives a `vault_id` from an owner DID. The answer is no,
and the reason is this: the only production writer of `vaults` cannot write the
row the migration defines.

## The finding

### The adapter expects the migrated schema

`VaultStore::new` does not migrate, and says so:

```rust
/// Construct a `VaultStore` from a shared `Database` handle.
/// Caller is responsible for running `octo_vault::apply(&db)` (and
/// any other migrations) before construction; this adapter does
/// NOT auto-migrate.
```

So the table it is handed is the one `v013__create_vaults.sql` creates: ten
columns, `PRIMARY KEY (chain_id, owner_did, asset_id)`, and a UNIQUE INDEX on
`vault_id`.

### Its insert writes three of those ten columns

```rust
self.db.execute(
    "INSERT INTO vaults (vault_id, chain_id, state) VALUES (?, ?, ?)",
    (vault_id.as_bytes().as_slice(), chain_id.as_bytes().as_slice(), state_str),
)
```

Against the v013 table that omits `owner_did`, `asset_id`, `balance`, `policy`,
`created_at_unix` and `metadata` — all `NOT NULL`, and the first two are
components of the primary key. So either the insert is rejected for the missing
`NOT NULL` columns, or the fork accepts it and the row lands with a primary key
whose `owner_did` and `asset_id` components are absent. Neither is a vault row
the rest of the tree can read.

### The test hides it by not running the migration

`register_roundtrip.rs` states the production expectation and then does
something else:

```rust
// Create the vaults table directly (the adapter does not auto-migrate;
// production callers run `octo_vault::apply(&db)` first).
db.execute(
    "CREATE TABLE vaults (vault_id BLOB PRIMARY KEY, chain_id BLOB NOT NULL, state TEXT NOT NULL)",
    (),
)
```

It hand-creates a **three-column** table shaped exactly like the insert, so the
round trip passes. The adapter has therefore never been run against the schema
its own doc says production uses, and the passing test is evidence about a table
that does not exist in production.

The test's fixture also uses `vault_id(chain_id, "did:example:alice", ...)`, a
non-`did:octo` string that `parse_identity_did` refuses — so it is not a shape
the canonicalizing path would accept either.

### Nothing calls it

`insert_vault` has no caller outside `register_roundtrip.rs`. That is why this
is a latent defect rather than a live failure: the vault table has no production
writer at all, and `octo-cap-macaroon-vault`'s tests insert the full ten columns
with raw SQL, bypassing this adapter entirely.

## Why it matters

The adapter is the typed, allowlist-guarded write path for `vaults` — the
load-bearing boundary RFC-0206 §Format Bypass Defense relies on. A write path
that cannot write a real row is not a guard; it is a shape that agrees only with
its own test.

It also changes the vault owner-DID mission's picture. That mission's defect is
"two spellings of one owner are two vaults", and it reads as a live hazard. It is
not reachable today: no production code calls `vault_id`, `vault_id_canonical`
or `canonical_owner_did` — every caller is a test or an example — and the only
production `INSERT INTO vaults` supplies no owner DID at all. The PK defect is
real and must be fixed before a writer lands, but nothing is producing rows yet.

## Scope

1. Make the round-trip test run `octo_vault::apply(&db)` so it exercises the
   schema production uses. This will fail against the current three-column
   insert, which is the point — it converts a hidden mismatch into a red test.
2. Decide what a vault row written through this adapter contains. If it is the
   full v013 row, `insert_vault` needs `owner_did`, `asset_id`, `balance`,
   `policy`, `created_at_unix` and `metadata` — which is the same decision as
   the owner-DID mission's scope item 2, since the PK component has to be
   supplied in whatever form that decision lands on.
3. Until item 2 lands, make the adapter refuse rather than write a row the
   schema does not admit, if the fork turns out to accept it.

## Acceptance criteria

- The round-trip test applies the real migration and passes.
- `insert_vault` writes a row that satisfies every `NOT NULL` constraint of
  v013, or refuses rather than writing a partial one.
- The fixture's owner DID is a form the tree's canonicalizer accepts, or the
  test states why it is deliberately not.

## Why this is filed rather than attempted

Item 1 is mechanical and would immediately fail, which is correct and
committable only once item 2 fixes the insert. Item 2 is the owner-DID
mission's blocked decision: the row shape depends on whether `owner_did` stays
`TEXT` or becomes `BLOB(32)`, and that belongs in RFC-0960. Fixing the test
first would leave the tree red for no benefit.
