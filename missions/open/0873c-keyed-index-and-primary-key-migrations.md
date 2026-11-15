---
name: 0873c-keyed-index-and-primary-key-migrations
description: "Implements RFC-0873 Phase 3 (DID String Forms — One Identity Form and a Migration). A DID that keys an index is not protected by a canonical comparison: the governance vote ledger's proposal-to-voter index is keyed by the raw voter DID string and its duplicate-vote check consults that key, so two spellings of one voter are two keys and the same identity can vote twice on one proposal; the role binding store is keyed by (operator_did, role_id, chain_id), so a legacy spelling files a second binding; the role-nonce counter namespace is keyed by the DID string, so a spelling change resets a counter and a nonce can be reissued. This mission re-keys those three and installs the boundary rules on the two tables whose DID column is part of a primary key (the spend ledger and the vault table). Open since RFC-0873 was Accepted on 2026-11-15."
status: OPEN
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0873
    - RFC-0010
    - mission-0873a
    - mission-0873b
---

# Mission `0873c-keyed-index-and-primary-key-migrations` — OPEN

> **OPEN.** RFC-0873 was Accepted on 2026-11-15 after a 4-round adversarial
> review, so the deferral trigger is resolved and this mission is available
> to claim.
>
> This mission rewrites indexes and installs boundary rules whose exact
> behaviour depends on the elected form. It is deferred with the RFC.

## Status

Open (2026-11-15). RFC-0873 is Accepted; the deferral trigger is resolved.
Unclaimed.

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

- [ ] The vote ledger's index and the receipt's `voter_did` are stored in the
      canonical form (Rule F11). The ledger is **in-memory** — there is no
      stored row to rewrite — so the rule is a write-time canonicalization,
      not a data migration.
- [ ] `vote_id` is a BLAKE3 address over `voter_did`, so it is recomputed
      over the canonical DID (Rule F10).
- [ ] A second vote by the same identity under a different spelling is
      refused as a duplicate (RFC-0873 TV-0873-8).
- [ ] The role binding store's key and the stored `operator_did` are replaced
      by the canonical DID, and a legacy binding is re-keyed rather than
      duplicated (Rule F11). The store is **in-process**, so nothing is
      persisted and there is no migration to run.
- [ ] The role-nonce counter's map is re-keyed in memory on read. The counter
      is process-local and resets on every restart, so no high-water mark is
      carried across processes and the "nonce reissue" is routine rather than
      spelling-specific.
- [ ] The mesh peer table canonicalizes `peer_did` on load and re-keys the
      record (Rule F11). The table's validator accepts the legacy base32
      spelling and the signature form, so two spellings of one peer are two
      records today.
- [ ] The CLI's capability mint path rejects a holder DID that is not a
      canonical identity DID (Rule F8). This is a deliberate break — a holder
      whose capability was minted against a legacy-hex holder DID must
      re-mint — and it lands in the same change as the spend-ledger's
      boundary rule.
- [ ] The ZK capability message root's holder-DID binding is recomputed when
      the holder DID is canonicalized (Rule F10), and the old-to-new mapping
      is recorded.
- [ ] The stoolap `spend_ledger` (`quota-router-storage` — the name names
      two unrelated tables in this tree) rejects a non-canonical holder DID on
      seed and on deduct, and evicts any pre-existing non-canonical row
      (Rules F8, F9).
- [ ] The spend ledger's holder DID is the canonical DID of the presented
      holder, and a caller-supplied hint that is not that is refused rather
      than used (Rule F5). The paid-query payload carries no holder today, so
      the derivation itself belongs to the RFC that gives the path one
      (RFC-0873 FW-4); what this mission installs is the refusal.
- [ ] The boundary ships **before** any producer can write a second spelling:
      `seed()` upserts on the exact `(holder_did, macaroon_id)` pair, so the
      key alone does not prevent the same macaroon being seeded under two
      spellings.
- [ ] The vault table rejects a non-canonical owner DID, and its data
      migration rewrites a row by delete-and-insert under the new
      `(chain_id, owner_did, asset_id)` primary key with a recomputed
      `vault_id`, recording the old-to-new mapping (Rules F9, F10).
- [ ] Each migration is idempotent and aborts as a whole on a row it cannot
      canonicalize, leaving the artifact unmigrated and readable in its
      pre-migration form (RFC-0873 §Data Migration Mechanism).
- [ ] The DID registry's write path verifies that the stored canonical hash is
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

## Claimant

Unclaimed.

## Pull Request

#

## Notes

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
