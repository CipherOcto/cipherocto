---
name: 0873c-keyed-index-and-primary-key-migrations
description: "Implements RFC-0873 Phase 3 (DID String Forms — One Identity Form and a Migration). A DID that keys an index is not protected by a canonical comparison: the governance vote ledger's proposal-to-voter index is keyed by the raw voter DID string and its duplicate-vote check consults that key, so two spellings of one voter are two keys and the same identity can vote twice on one proposal; the role binding store is keyed by (operator_did, role_id, chain_id), so a legacy spelling files a second binding; the role-nonce counter namespace is keyed by the DID string, so a spelling change resets a counter and a nonce can be reissued. This mission re-keys those three and installs the boundary rules on the two tables whose DID column is part of a primary key (the spend ledger and the vault table). Open since RFC-0873 was Accepted on 2026-11-15."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0873
    - RFC-0010
    - mission-0873a
    - mission-0873b
---

# Mission `0873c-keyed-index-and-primary-key-migrations` — CLAIMED 2026-11-27

> **CLAIMED — @mmacedoeu, 2026-11-27.**
>
> RFC-0873 was Accepted on 2026-11-15 after a 4-round adversarial review,
> so the deferral trigger is resolved and this mission is claimed for
> implementation.
>
> The mission's premise has partly moved: a survey of the tree at this
> claim found that the **vote ledger's** index and `vote_id` derivation
> already canonicalize (Rule F11 / Rule F10), that the **role binding
> store's write path** already canonicalizes, and that the **DID
> registry's** write paths already run the A5 check (Rule F7). What is
> still missing is the **read** side of the binding store, the nonce
> counter's re-keying, the peer table's canonicalization, the CLI's mint
> boundary, the ZK message root, the spend ledger's boundary, the paid
> query's holder refusal, and the two storage migrations.

## Status

Claimed (2026-11-27). Claimant: @mmacedoeu. RFC-0873 is Accepted; the
mission is claimed for implementation. **Partially implemented** — the
criteria that are checked below are implemented and tested; the criteria
that are not checked are the remaining work, and §Remaining names them
one by one.

**Progress (2026-11-27).** Twelve of the fourteen criteria are implemented
and tested. The two that remain are the vault's **data migration** and the
**marking** property that depends on it; §Remaining names both and says
what is missing.

**Superseded in part (2026-11-28, RFC-0975).** The rule this mission's
remaining work is specified against changed under it. RFC-0873 §Data
Migration Mechanism item 5 now says a row a migration cannot canonicalize
is **marked** and the migration continues, and that the migration aborts as
a whole only on a row it cannot **read**. RFC-0975 states the replacement
text once, in its own §Status; mission `0975f` applied it to RFC-0873, and
missions `0975e` and `0976e` brought the spend ledger's and the wallet
index's migrations onto it. The two open criteria below are stated against
the amended rule, and §Remaining says what that changes for the vault.

## RFC

RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration

## Dependencies

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — REQUIRED (this mission implements its Phase 3)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — REQUIRED (the canonical DID form and its derivation)

Implementation dependencies (must land before this mission):

- Mission 0873a — the vocabulary module and the canonical default.
- Mission 0873b — the wallet's identity accessor and the stored-form
  migrations this mission's rewrites sit on top of.

## The gap, measured

Three indexes are keyed on a raw DID string, and a key is not a comparison:

1. **The governance vote ledger.** `VoteLog.entries` is
   `BTreeMap<proposal_id, BTreeMap<voter_did, VoteReceipt>>`, and the
   duplicate-vote check consults the inner key. A voter that presents the
   legacy spelling on one vote and the canonical spelling on another produces
   two keys, and the second vote is accepted.
2. **The role binding store.** Its key is
   `(operator_did, role_id, chain_id)`. A binding filed under the legacy
   spelling is unreachable under the canonical spelling, and `upsert` writes
   a second binding for the same operator — with a nonce drawn from a
   different counter namespace.
3. **The role-nonce counter namespace.** The counter is keyed by the DID
   string, so a spelling change restarts it at zero and a role-binding nonce
   can be reissued.

Two tables hold a DID in a **primary key**: `spend_ledger.holder_did` and
`vaults.owner_did`. The ledger's budget is a prepaid per-macaroon balance
filed under `(holder_did, macaroon_id)`, so a spelling change leaves the
balance unreachable; the vault's `vault_id` is
`BLAKE3("cipherocto/vault/v1/" ‖ chain_id ‖ owner_did ‖ asset_id)`, so a
spelling change moves the content address as well.

## Scope

RFC-0873 §Implementation Phases, Phase 3 — the keyed indexes and the
primary-key tables.

## Acceptance Criteria

- [x] The vote ledger's index and the receipt's `voter_did` are stored in the
      canonical form (Rule F11). The ledger is **in-memory** — there is no
      stored row to rewrite — so the rule is a write-time canonicalization,
      not a data migration.
- [x] `vote_id` is a BLAKE3 address over `voter_did`, so it is recomputed
      over the canonical DID (Rule F10).
- [x] A second vote by the same identity under a different spelling is
      refused as a duplicate (RFC-0873 **TV-0873-9** — the vote ledger's
      vector; TV-0873-8 is the signature-form vector).
- [x] The role binding store's key and the stored `operator_did` are replaced
      by the canonical DID, and a legacy binding is re-keyed rather than
      duplicated (Rule F11). The store is **in-process**, so nothing is
      persisted and there is no migration to run.
- [x] The role-nonce counter's map is re-keyed in memory on read. The counter
      is process-local and resets on every restart, so no high-water mark is
      carried across processes and the "nonce reissue" is routine rather than
      spelling-specific.
- [x] The mesh peer table re-keys `peer_did` to the canonical form on load
      (the data migration) and re-keys the record (Rule F11). The table's
      **add** path — operator input — accepts the canonical form and the
      signature form and refuses the retired spellings, the legacy hex form
      and the retired base32 form alike: an operator who types a retired
      spelling is told so rather than having it silently rewritten, so two
      spellings of one peer cannot become two records through the add path.
      (The add path's strictness was corrected after the first pass: it had
      been widened to accept the legacy hex form, and RFC-0873's accepted-
      forms column for this artifact does not list it.)
- [x] The CLI's capability mint path rejects a holder DID that is not a
      canonical identity DID (Rule F8). This is a deliberate break — a holder
      whose capability was minted against a legacy-hex holder DID must
      re-mint — and it lands in the same change as the spend-ledger's
      boundary rule.
- [x] The ZK capability message root's holder-DID binding is recomputed when
      the holder DID is canonicalized (Rule F10), and the old-to-new mapping
      is recorded.
- [x] The stoolap `spend_ledger` (`quota-router-storage` — the name names
      two unrelated tables in this tree) rejects a non-canonical holder DID on
      seed and on deduct, and **rewrites** any pre-existing non-canonical row
      onto the canonical key, recording the old-to-new mapping (Rules F8, F9,
      §Data Migration Mechanism). The rewrite replaced an eviction: the
      ledger's row is a prepaid balance, and deleting it destroyed money the
      holder had paid for. RFC-0873 is amended to v1.9 and RFC-0862 to
      v2.0.14 for this.
- [x] The spend ledger's holder DID is the canonical DID of the presented
      holder, and a caller-supplied hint that is not that is refused rather
      than used (Rule F5). The paid-query payload carries no holder today, so
      the derivation itself belongs to the RFC that gives the path one
      (RFC-0873 FW-4); what this mission installs is the refusal.
- [x] The boundary ships **before** any producer can write a second spelling:
      `seed()` upserts on the exact `(holder_did, macaroon_id)` pair, so the
      key alone does not prevent the same macaroon being seeded under two
      spellings.
- [ ] The vault table rejects a non-canonical owner DID, and its data
      migration rewrites a row by delete-and-insert under the new
      `(chain_id, owner_did, asset_id)` primary key with a recomputed
      `vault_id`, recording the old-to-new mapping (Rules F9, F10).
- [ ] Each migration is idempotent and **marks** a row it cannot
      canonicalize, continuing with the rows it can; it aborts as a whole
      only on a row it cannot **read**, leaving the artifact unmigrated and
      readable in its pre-migration form (RFC-0873 §Data Migration
      Mechanism item 5, as amended by RFC-0975).
- [x] The DID registry's write path verifies that the stored canonical hash is
      the mint of the stored public key and rejects the write otherwise
      (Rule F7, A5).

### Type Coverage

| RFC type                                  | Implemented by |
| ----------------------------------------- | -------------- |
| the vote ledger's canonical index         | This mission   |
| the binding store's re-keying             | This mission   |
| the nonce counter's in-memory re-keying   | This mission   |
| the spend ledger's boundary rejection     | This mission   |
| the vault's boundary rejection and rehash | This mission   |
| the DID registry's A5 write check         | This mission   |
| the `did_forms` vocabulary module         | Mission 0873a  |
| the wallet index migration (A6)           | Mission 0873b  |
| the reputation CLI parsers                | Mission 0873d  |
| the doc sweep                             | Mission 0873d  |

## Remaining

Two criteria are open. They are the same work: the vault's **data
migration**, and the **marking** property that a data migration must have
(RFC-0873 §Data Migration Mechanism, item 5 as amended by RFC-0975).

1. **The vault's data migration.** The **boundary** half is done:
   `octo_vault::canonical_owner_did` refuses an owner DID that is not a
   recognized identity form (`VaultError::OwnerDidNotCanonical`), and
   `octo_vault::vault_id_canonical` derives the content address over the
   canonical owner DID, so two spellings of one owner address one vault.
   The **migration** half is not done: no code rewrites a `vaults` row by
   delete-and-insert under the new `(chain_id, owner_did, asset_id)`
   primary key with a recomputed `vault_id`, and nothing records the
   old-to-new mapping.

   The reason it is not done is not that it is hard but that the
   artifact's **write path does not exist yet**: the `vaults` table's
   only writer is `octo_vault_storage::insert_vault`, and it writes three
   columns (`vault_id`, `chain_id`, `state`) of the ten the table
   declares. There is no `owner_did`, no `asset_id`, no `balance` and no
   `policy` on the row, so a migration has nothing to read a DID from and
   nothing to re-key. RFC-0873's own inventory records this: _"the
   vault-table has no production writer in this tree, so its boundary
   rule and its rehash are specified for the case where a writer
   appears."_ The boundary rule has been installed anyway, because a
   boundary is cheap and the writer is coming; the migration is left for
   the writer, because a migration over a table whose rows do not carry
   the DID would be a migration over nothing.

   The round-trip of the `balance` column is the second reason for
   caution: it is a `DQA(12)` decimal-quantity column, and reading and
   writing it back byte-exactly is a substrate-specific concern that
   deserves its own test rather than an assumption.

2. **Marking and idempotence.** RFC-0873 §Data Migration Mechanism, item 5
   as amended by RFC-0975, requires a migration to read every row, compute
   the new key and content address, write the rewritten row, record the
   old-to-new mapping, and **mark** a row it cannot canonicalize — keeping
   the row, excluding it from the verified set, and reporting it — while
   the migration **continues**. The migration aborts as a whole only on a
   row it cannot **read**, leaving the artifact in its pre-migration form.

   The property is demonstrated where a migration exists in this tree. The
   spend ledger's `migrate_non_canonical_rows` computes the whole plan
   before it writes a single row, **marks** a row it cannot canonicalize
   rather than aborting (the row keeps its balance, it is excluded from the
   verified aggregate, and the mark is reported), and is idempotent (a
   second run finds nothing to migrate). The wallet's index migration
   demonstrates it too: it **marks** a record it cannot canonicalize, keeps
   it under the spelling it was found under, and writes the index back —
   and it validates the migrated index **before** writing it, so a
   migration that would produce an unreadable index leaves the artifact
   alone. Both were brought onto the amended rule by missions `0975e` and
   `0976e`.

   For the vault the property is **specified, not yet demonstrated**,
   because the migration that would demonstrate it is the one that is
   missing.

**What the remaining work needs.** A `vaults` writer that fills the row —
the table's ten columns, including `owner_did`, `asset_id` and the
`DQA(12)` `balance` — and then the migration over it: read every row,
canonicalize `owner_did`, recompute `vault_id` over the canonical DID,
delete-and-insert under the new primary key, record the old-to-new
mapping, and **mark** a row that does not canonicalize rather than
aborting the whole migration over it. That is a substrate change to
`octo-vault-storage` and a new migration step, not a small edit to this
mission.

## Review

This mission was implemented inside the RFC-0872 → RFC-0876 family's
adversarial review round 1, and the record is
`docs/reviews/2026-11-27-rfc-0872-family-adversarial-review-r1.md`. The review
established that a DID-keyed index is a comparison rule that the tree never
applied: the vote ledger's proposal-to-voter index, the binding store's key
and the nonce counter's namespace are all keyed by the raw DID string, so
two spellings of one identity are two keys. The review also found the
fixtures that hid it — three test vectors minted DIDs that are not DIDs: one
of them passed a prefix check that no longer existed, and two were refused
outright by the new boundary.

## Claimant

@mmacedoeu (claimed 2026-11-27).

## Pull Request

#

## Notes

**Superseded in part (2026-11-28, RFC-0975).** The acceptance criterion
above says "the paid-query payload carries no holder today, so the derivation
itself belongs to the RFC that gives the path one (RFC-0873 FW-4)". That was
true when this mission landed, and it is **no longer true**: RFC-0975 gives the
paid-query payload the holder's key and a key-holder proof, the wallet node
derives the holder's canonical DID from it, and RFC-0873 FW-4 is **closed**. What
this mission installed — the **refusal** — is still what it installed; the
derivation is no longer deferred, and RFC-0873's Rule F5 now reads that a
spend-ledger row's holder DID is the canonical DID **derived from the holder's
key**.

**The vote ledger is the security-relevant one.** The comparison rule (F4)
does not reach it: the duplicate-vote check consults a _key_, and a key is
not canonicalized by a comparison rule. This is why RFC-0873 has Rule F11
alongside Rule F9.

**The migrations are Rust-side.** The substrate's `Migration` trait exposes
only `sql()`, and the canonicalization (hex decode → BLAKE3 → base58btc) is
not expressible in the storage dialect. The migration step belongs to the
artifact crate — `octo-governance`, `octo-role`, `octo-wallet`,
`quota-router-storage`, `octo-vault` — and not to the shared storage core.

**The vault rewrite is a delete and an insert.** The `vaults_vault_id_idx`
unique index is rebuilt by the row replacement, so an in-place update of the
primary-key columns is not correct.
