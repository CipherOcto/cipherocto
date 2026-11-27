# RFC-0873 Phase 3 adversarial review (read-only) — re-keying / ZK / ledger family

Repo: `/home/mmacedoeu/_w/ai/cipherocto` (branch `next`, HEAD `0aea3007`; reviewed commits `9abad5be`, `0276cc94`)
Date: 2026-11-27. Mode: read-only (no repo file created/modified/deleted; no `git add/commit/push`; no `cargo fmt`; `scripts/validate_cites.sh` NOT run).
RFCs used as oracle: RFC-0873 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md`), RFC-0874 (`rfcs/accepted/networking/0874-did-forms-are-told-apart-by-shape.md`), RFC-0958 v1.8 (`rfcs/accepted/proof-systems/0958-zk-capability-subclass.md`), RFC-0862 v2.0.13 (`rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md`).

## 1. Findings table

| #   | Severity | Area               | Subject                                                                                                                                                                | Primary code evidence                                                                                                                              |
| --- | -------- | ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | MEDIUM   | spend ledger       | "Migration" evicts (destroys) legacy holder rows instead of rewriting them; no old→new mapping; not abort-as-a-whole; runs automatically on every open                 | `crates/quota-router-storage/src/stoolap_spend_ledger.rs:661-685`, `:676-681`, `:375-379`                                                          |
| F2  | MEDIUM   | role binding store | Store neither canonicalizes the key on write nor re-keys legacy entries on read → a canonical lookup misses a legacy-filed binding (Rule F11)                          | `crates/octo-role/src/select.rs:46-54`, `:63-74`                                                                                                   |
| F3  | MEDIUM   | mesh peer table    | Add path refuses legitimate canonical DIDs whose base58 payload is 42 chars (accepted by the substrate vocabulary), so ~1 in 4096 canonical identities cannot be added | `crates/octo-mesh/src/peer_table.rs:242-250` vs `:216-220`, `:80-82`                                                                               |
| F4  | LOW      | spend ledger       | Module doc still states the substrate performs "NO DID validation" and cites TV-0862-14 as accepting any byte slice — false after RFC-0862 v2.0.13                     | `crates/quota-router-storage/src/stoolap_spend_ledger.rs:83-96`                                                                                    |
| F5  | LOW      | ZK fixtures        | The three ZK mint fixtures' `notes` do not record the old→new holder-DID mapping that RFC-0958 v1.8 requires in each fixture                                           | `crates/octo-wallet/tests/fixtures/capability-zk/zk-mint-self-host.json:28`, `zk-mint-hybrid-no-trace.json:23`, `zk-mint-wholesale-reject.json:23` |
| F6  | LOW      | mission            | Duplicate-vote acceptance criterion cites TV-0873-8; the RFC's duplicate-vote vector is TV-0873-9                                                                      | `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:102`                                                                             |
| F7  | LOW      | mission            | Peer-table criterion states the validator "accepts the legacy base32 spelling", which `0276cc94` deliberately reversed                                                 | `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:111-115`                                                                         |

Counts: HIGH 0 · MEDIUM 3 · LOW 4.

## 2. Findings in full

### F1 — MEDIUM — Spend ledger "migration" deletes legacy rows instead of rewriting them (no mapping, no abort-as-a-whole, runs on every open)

**RFC (normative).** RFC-0873 §Data Migration Mechanism:

> "3. write the rewritten row — for a primary key, as a delete and an insert under the new key, never an in-place update of the key columns; 4. record the old-to-new mapping required by Rule F10. … for a SQL table, a `did_migration_map` row in the same schema. The mapping is written in the same transaction as the rewrite; 5. abort the whole migration on any row it cannot canonicalize, leaving the artifact unmigrated and readable in its pre-migration form."

RFC-0873 Rule F9: _"A table whose DID column is part of the primary key MUST have its rows rewritten by a data migration. Dual-writing the two spellings is forbidden: the two spellings partition one identity's records, and every allowance or balance filed under the identity is then counted per spelling."_

RFC-0873 §Lifecycle Requirements table, row _spend-ledger row, legacy spelling → canonical spelling_: _"the row's key is rewritten; the mapping is recorded"_. RFC-0873 §Roles and Authorities: the **Migrator** is _"the operator running the upgrade"_ and the migration is _"one-shot per artifact"_.

**Code.**

`crates/quota-router-storage/src/stoolap_spend_ledger.rs:661-685` — `evict_non_canonical_rows`:

```rust
676:            self.db
677:                .execute(
678:                    "DELETE FROM spend_ledger WHERE holder_did = ?",
679:                    (raw, Vec::new()),
680:                )
681:                .map_err(|e| SpendLedgerError::Storage(format!("evict: delete: {e}")))?;
```

`crates/quota-router-storage/src/stoolap_spend_ledger.rs:375-379` — the eviction runs on **every** open of the ledger:

```rust
375:        // RFC-0873 Rule F9: a DID in a primary key is migrated, never
379:        ledger.evict_non_canonical_rows()?;
```

**Disagreement.** Three separate deviations from §Data Migration Mechanism: (i) the row is **deleted**, never re-inserted under the canonical key, so a prepaid balance filed under a legacy spelling is destroyed rather than migrated — the ledger's own doc comment at `:646-650` concedes this ("the migration deletes it rather than leaving it beside the canonical row"); (ii) no old→new mapping is recorded anywhere — there is no `did_migration_map` table or row anywhere in the crate (`crates/quota-router-storage/migrations/` contains `v001`…`v020`, none of them a migration-map table; `grep -rn "did_migration_map" crates/` returns nothing); (iii) the operation is neither transactional nor abort-as-a-whole — each row is deleted individually with `?`-propagated errors, so a failure midway leaves the ledger half-migrated, and a row that cannot be canonicalized is deleted rather than aborting the migration. Also, the operation is automatic on every open rather than the operator-initiated, one-shot migration the RFC's role table describes.

**Counter-evidence (stated, because the RFC corpus is internally inconsistent here).** RFC-0873's own artifact table row for this table (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:404`) says _"any non-canonical row is **evicted** by the migration (Rule F9)"_, and RFC-0862 v2.0.13 (`rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md:9-14`, `:1183-1187`) amends §No-DID-validation to say the ledger's open path _"**evicts** any row filed under a non-canonical spelling"_. So the code agrees with two RFC statements and disagrees with Rule F9's "rewritten", with §Data Migration Mechanism items 3–5, and with the lifecycle table row. The defect is therefore real but is partly a specification contradiction; it is scored MEDIUM rather than HIGH for that reason. The data-loss consequence (a legacy-spelled prepaid balance is unreachable and deleted) is the part that is unambiguously bad.

**Smallest fix.** Reconcile the RFC text _and_ the code: amend RFC-0873's artifact-table row and RFC-0862 §No-DID-validation so "evicted" becomes "rewritten (delete + insert under the canonical key)", then implement `evict_non_canonical_rows` as a transactional rewrite that (a) computes the canonical key, (b) deletes + inserts the row with all other columns preserved, (c) writes the old→new pair into a new `did_migration_map` table in the same transaction, and (d) aborts the whole migration (rolling back) on any row it cannot canonicalize. If the eviction semantics are kept deliberately, then at minimum record the mapping and make the operation operator-initiated and transactional, and change the mission criterion at `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:124-127` to say "destroys" rather than "migrates".

### F2 — MEDIUM — The role binding store never re-keys a legacy binding, so a canonical lookup misses it (Rule F11)

**RFC.** RFC-0873 Rule F11: _"Any ledger, map or table whose key includes a DID MUST store and look up the canonical form (A2), and a pre-existing entry whose key is a legacy form MUST be rewritten by the artifact's migration, exactly as a primary-key column is (Rule F9). **A lookup under the canonical spelling MUST NOT miss a record that is filed under a legacy spelling.**"_

RFC-0873 §Lifecycle Requirements table, row _role binding, legacy spelling → canonical spelling_: trigger _"the binding store is read"_; side effect _"the in-process store is re-keyed in memory on read; nothing is persisted, so there is no migration and no stored row to rewrite"_.

**Code.**

`crates/octo-role/src/select.rs:46-54` — the write path keys on the **raw** operator DID and never canonicalizes:

```rust
46:    pub fn upsert(&self, binding: RoleBinding) -> Option<RoleBinding> {
47:        let key = (
48:            binding.operator_did.clone(),
```

`crates/octo-role/src/select.rs:63-74` — the read path canonicalizes only the **lookup key**, and never touches the stored entries:

```rust
69:        let canonical = canonical_operator_did(operator_did).ok()?;
71:        let guard = self.inner.lock().expect("BindingStore mutex poisoned");
72:        guard
73:            .get(&(canonical, role_id.to_string(), *chain_id))
```

**Disagreement.** The store's key includes a DID, so Rule F11 requires the store to _store_ the canonical form — `upsert` stores whatever the caller passed. And it requires a legacy-filed entry to be rewritten: the store never re-keys. Canonicalizing only the lookup key produces exactly the outcome Rule F11 forbids: a binding filed under the legacy spelling is invisible to a lookup under the canonical spelling, and the legacy entry is never removed (so the two spellings of one operator remain two records — the same defect the mission's own gap statement describes at `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:72-76`). The in-tree precedent for the correct shape is `crates/octo-wallet/src/role_nonce.rs:91-111` (`rekey_legacy_entries`), which does move a legacy entry onto the canonical key on read.

**Smallest fix.** In `crates/octo-role/src/select.rs`, (a) canonicalize inside `upsert` before forming the key (returning the previous binding under the canonical key), and (b) on `get`, re-key any entry whose canonical form equals the requested canonical key (mirroring `rekey_legacy_entries` in `crates/octo-wallet/src/role_nonce.rs:91-111`), so a legacy-filed binding is found and moved rather than missed.

### F3 — MEDIUM — Peer table add path refuses canonical DIDs with a 42-character base58 payload

**RFC.** RFC-0873 §A2 defines the identity canonicalizer as `parse_identity_did`, and the artifact table row for the mesh peer table (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:411`) says: _"rewrite on load — `peer_did` is canonicalized and the record re-keyed (Rule F11); the boundary stores the canonical form"_. RFC-0874 §A2 (amended canonicalization) keeps the same vocabulary: canonical and signature forms are returned unchanged; the retired forms are refused.

**Code.** `crates/octo-mesh/src/peer_table.rs:242-250` — the add path validates with the _codec_, not with the vocabulary:

```rust
246:    use octo_ident::DidCodec;
247:    octo_ident::CanonicalCodec::parse(peer_did, false)
248:        .map(|wire| wire.as_str().to_owned())
```

`crates/octo-ident/src/lib.rs:402-410` — the codec's canonical branch requires a **43–44** character payload:

```rust
402:        if let Some(rest) = input.strip_prefix("did:octo:z") {
403:            if rest.len() < 43 || rest.len() > 44 {
404:                return Err(DidError::InvalidLength(
```

`crates/octo-ident/src/did_forms.rs:163-175` — the substrate's own vocabulary documents the opposite, and accepts the shorter payload:

```rust
163:    // 2. The canonical and signature forms. NOT `CanonicalCodec::parse`: the
164:    //    codec's `parse` requires a 43-44 character payload, but a 32-byte
165:    //    base58btc payload is 42-44 characters (42 when the value's leading
166:    //    byte is zero). … so a canonical DID is always
167:    //    parseable — including the ~1-in-256 whose payload is 42
```

**Disagreement.** The peer table's two paths disagree about what a canonical DID is: the load path (`crates/octo-mesh/src/peer_table.rs:80-82` → `canonical_peer_did` at `:216-220`) uses `parse_identity_did` and accepts 42-character canonical DIDs, while the add path (`:242-250`) uses `CanonicalCodec::parse` and refuses them. An operator whose canonical DID has a 42-character payload (a canonical DID whose 32-byte value is below 58^41 — roughly 1 in 4096 keys) is told their canonical DID is an invalid shape, and the peer cannot be added at all. The doc comment at `:243-245` ("accepts the canonical form and the signature form") is therefore false for that subset of canonical DIDs.

**Smallest fix.** Validate the add path with the vocabulary, not the codec: replace `CanonicalCodec::parse(peer_did, false)` with `octo_ident::did_forms::parse_identity_did(peer_did)` plus an explicit refusal of the legacy hex and retired base32 spellings, so the add path accepts exactly the canonical and signature forms the vocabulary accepts (42–44 character payloads included) and still refuses the retired spellings that `0276cc94` intended to refuse.

### F4 — LOW — Spend-ledger module doc still claims "NO DID validation"

**RFC.** RFC-0862 v2.0.13 (`rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md:9-14`, `:1162-1168`, `:1183-1187`): the ledger's `holder_did` column is no longer an unvalidated byte string; `seed` and `try_deduct` refuse a non-canonical holder DID and the open path evicts non-canonical rows; TV-0862-14 is amended accordingly.

**Code.** `crates/quota-router-storage/src/stoolap_spend_ledger.rs:83-96`:

```rust
83: //! ## No DID validation (mission 0862-c6)
85: //! `StoolapSpendLedger` accepts any byte slice as `holder_did` and any
86: //! 16-byte raw slice as `macaroon_id` — the substrate performs NO
87: //! `CanonicalCodec` / DID-format / `did:octo:` prefix check. …
95: //! TV-0862-14 (substrate accepts arbitrary byte slice as
96: //! `holder_did`; no format check; no rejection).
```

**Disagreement.** The module documentation is false of the code it documents: `require_canonical_holder` (`:635-642`) is called by `seed` (`:415`) and `try_deduct` (`:508`), and the open path evicts non-canonical rows (`:379`). The doc also cites TV-0862-14 in its pre-amendment sense ("accepts arbitrary byte slice"), while the amended vector asserts the opposite (`crates/quota-router-storage/tests/tv_0862_spend_ledger.rs:832-897`, TV-0862-14 refuses; `:922-932`, TV-0862-14b evicts).

**Smallest fix.** Replace the §No-DID-validation section of the module doc with the amended rule (ledger refuses a non-canonical holder on seed and deduct; open path evicts non-canonical rows), and update the TV-0862-14 citation to the amended vector.

### F5 — LOW — ZK fixtures do not record the old→new holder-DID mapping in `notes`

**RFC.** RFC-0958 v1.8 (`rfcs/accepted/proof-systems/0958-zk-capability-subclass.md:1409`): _"the fixture holder DIDs of the three ZK mint vectors change from made-up names to the canonical DID of a fixed seed, because the boundary refuses the made-up names; the expected outcomes of every vector are unchanged, and **the old-to-new mapping is recorded in each fixture's `notes`**."_ The same requirement is restated at `:1223` (_"the old-to-new mapping is recorded here and in each fixture's `notes`"_) and in the vector table at `:1219-1223` (before → after).

**Code.** `crates/octo-wallet/tests/fixtures/capability-zk/zk-mint-self-host.json:28`:

```json
"notes": "TV1: SelfHost mint succeeds; verifier accepts canonical stub commitment."
```

`crates/octo-wallet/tests/fixtures/capability-zk/zk-mint-hybrid-no-trace.json:23`:

```json
"notes": "TV2: Hybrid mint with explicit opt-in; verifier accepts canonical stub commitment (no PoI)."
```

`crates/octo-wallet/tests/fixtures/capability-zk/zk-mint-wholesale-reject.json:23`:

```json
"notes": "Defense in depth: Wholesale cannot mint ZK caps per RFC-0958 §NodeType Gating Matrix."
```

**Disagreement.** The three fixtures' `notes` do not contain the required old→new mapping (`did:octo:holder-vector-tv1` → `did:octo:z4SjBq8JWriBDhMuhuUmTGjL4dCpQfBe7JrW4pvpbMAmg`; `did:octo:holder-vector-tv2` → `did:octo:zGmo1ydHqNV5e7trzMhXwSrEwpFF4ycQFUYXwufh7zMaM`; `did:octo:holder-wholesale` → `did:octo:z2AF6okiB77MitZkMArrrZuu6CrZLjcamcoHwtshSDv29`). The fixture `holder_did` values themselves are correct — I independently re-derived BLAKE3→base58 for seeds 118/119/117 and they match the RFC-0958 v1.8 table — but the mapping the RFC requires to be _recorded in each fixture_ is absent. (The mapping is recorded in the mint path's `ProofBundle.holder_did_migration`, `crates/octo-cap-zk/src/lib.rs:740-746`, but that is a different artifact from the fixture `notes` the RFC names.)

**Smallest fix.** Append the old→new pair to each of the three fixtures' `notes` (e.g. `"notes": "TV1: …; holder DID migrated did:octo:holder-vector-tv1 → did:octo:z4SjBq8JWriBDhMuhuUmTGjL4dCpQfBe7JrW4pvpbMAmg (RFC-0958 v1.8)"`).

### F6 — LOW — Mission cites TV-0873-8 for the duplicate-vote criterion

**RFC.** RFC-0873 §Test Vectors: _"### TV-0873-8 — a signature-form DID is never recorded as an identity DID"_ (`:1015`) and _"### TV-0873-9 — the vote ledger rejects a second vote under another spelling"_ (`:1029`).

**Code.** `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:101-102`:

```
- [x] A second vote by the same identity under a different spelling is
      refused as a duplicate (RFC-0873 TV-0873-8).
```

**Disagreement.** The criterion describes the duplicate-vote vector, which is TV-0873-9; TV-0873-8 is the signature-form vector. A reviewer tracing the acceptance criterion lands on the wrong vector.

**Smallest fix.** Change `TV-0873-8` to `TV-0873-9` on line 102.

### F7 — LOW — Mission's peer-table criterion is false after commit `0276cc94`

**Code.** `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:111-115`:

```
- [x] The mesh peer table re-keys `peer_did` to the canonical form on load
      and re-keys the
      record (Rule F11). The table's validator accepts the legacy base32
      spelling and the signature form, so two spellings of one peer are two
      records today.
```

**Disagreement.** `0276cc94` deliberately reversed exactly this: the add path's validator now refuses the retired spellings (`crates/octo-mesh/src/peer_table.rs:242-250`, `validate_peer_did` → `CanonicalCodec::parse`, which refuses the legacy hex forms and the retired base32 spelling — see `crates/octo-ident/src/lib.rs:411-419` and RFC-0873 §A2 note, second paragraph). The mission text still asserts the opposite, and the sentence is garbled ("re-keys `peer_did` … and re-keys the record").

**Smallest fix.** Rewrite lines 111-115 to describe the current behaviour: the load path re-keys legacy rows on read (migration), the add path refuses the retired spellings and stores the canonical form, and two spellings of one peer are one record.

## 3. Verified-clean properties (code agrees with the RFC)

- **ZK mint canonicalizes before the message root is computed** — `crates/octo-cap-zk/src/lib.rs:584` (canonicalize) precedes `:592` (`batch_sig_inputs` / message-root computation), so the root is computed over the canonical holder DID; the mapping is returned as `HolderDidMigration` (`:740-746`, `:763-778`) and refused shapes raise `ZkMintError::HolderDidNotCanonical` (`:361`). Matches RFC-0873 Rule F10 and RFC-0958 v1.8.
- **Verifier's holder-DID comparison is the canonical one, fail-closed** — `crates/quota-router-core/src/zk_verify/capability.rs:283-298` (`holder_did_equal`): both-recognized → canonical byte compare; mixed → not equal; both-unrecognized → raw-byte compare; used from `public_inputs_equal` at `:265` and, in the batch path, with commitment re-derivation at `:445-467`. Matches RFC-0873 Rule F4 / §A3 and RFC-0874's fallible-comparison amendment.
- **Spend ledger refuses a non-canonical holder on both write paths** — `crates/quota-router-storage/src/stoolap_spend_ledger.rs:415` (`seed`) and `:508` (`try_deduct`) call `require_canonical_holder` (`:635-642`), so no second spelling can be written and no double-spend across spellings is possible (the eviction defect in F1 removes reachability, it does not create a second spendable row).
- **Governance vote ledger canonicalizes at write and refuses a second vote under another spelling** — `crates/octo-governance/src/vote.rs:377` (canonicalization before the envelope), `:428` (envelope over the canonical DID), `:448` (`vote_id` = BLAKE3 over the canonical envelope), `:286-293` (duplicate check on the canonical key), `:219` (`get` canonicalizes the lookup key). Matches RFC-0873 Rules F10/F11 and TV-0873-9.
- **Role-nonce counter re-keys legacy entries in memory on read** — `crates/octo-wallet/src/role_nonce.rs:76-81` (canonical key), `:91-111` (`rekey_legacy_entries`, higher counter wins), called at `:60`. Matches RFC-0873 Rule F11 and the lifecycle table's nonce row.
- **Peer table load path re-keys legacy rows and aborts the load on an uncanonicalizable record** — `crates/octo-mesh/src/peer_table.rs:80-82` with `canonical_peer_did` (`:216-220`) using `parse_identity_did`. Matches RFC-0873 Rule F11 ("rewrite on load").
- **DID registry write paths run the A5 consistency check** — `crates/octo-ident-storage/src/did_registry.rs:337-350` (`register`) and the chain registration path, against `crates/octo-ident/src/registry.rs:122-126` (`hash_key_pair_is_consistent`). Matches RFC-0873 Rule F7.
- **Wallet-node paid-query boundary refuses a missing or non-canonical holder** — `crates/octo-wallet-node/src/handlers/paid_query.rs:123-130`, `:158-164`, `:178-193`. Matches RFC-0873 Rule F8 / Rule F5.
- **Fixture holder DIDs are the canonical DIDs of the RFC-0958 v1.8 seeds** — independently recomputed BLAKE3→base58 for seeds 118/119/117 match the RFC's before/after table; `crates/octo-wallet/tests/zk_vectors.rs` exercises them via `sample_did(118/119/117)`.
- **Found nothing in these areas**: the vote ledger's `vote_id` derivation and duplicate-vote refusal (no finding); the ZK verifier's public-input comparison beyond the holder DID (no finding); the wallet index / wallet identity migration (mission 0873b, out of this diff's scope); the vault table's data migration — deliberately absent and recorded as open in `missions/claimed/0873c-keyed-index-and-primary-key-migrations.md:137-143` and `:169-207`, with no production writer of `vaults` rows in the tree, so it is not reported as a code defect.

## 4. Commands run and exact results

1. `git log --oneline -3` →
   ```
   0aea3007 docs(review): record the RFC-0872 family review round 1 and its closure
   cc76c480 fix(docs): repair two table and link defects the linters found
   0276cc94 fix(0873c): keep the peer table's add path strict, and mint the fixtures' DIDs
   ```
   `git status --porcelain` → empty (no working-tree changes; nothing was modified by this review).
2. `cargo test -p octo-wallet-node -p octo-mesh -p quota-router-core` → **exit 0**, all suites ok:
   ```
   octo_mesh unittests           : ok. 11 passed; 0 failed; 0 ignored
   peer_persistence              : ok. 10 passed; 0 failed; 0 ignored
   octo_wallet_node unittests    : ok. 61 passed; 0 failed; 0 ignored
   quota_router_core unittests   : ok. 1752 passed; 0 failed; 1 ignored
   cross_role_data_flow          : ok. 5 passed; 0 failed; 0 ignored
   e2e_proxy                     : ok. 13 passed; 0 failed; 7 ignored
   e2e_wiremock_faults           : ok. 9 passed; 0 failed; 0 ignored
   egress_boundary               : ok. 6 passed; 0 failed; 0 ignored
   eleven_step                   : ok. 23 passed; 0 failed; 0 ignored
   fixtures_asks                 : ok. 11 passed; 0 failed; 0 ignored
   goldens                       : ok. 3 passed; 0 failed; 0 ignored
   key_swap_boundary             : ok. 9 passed; 0 failed; 0 ignored
   marketplace_e2e               : ok. 35 passed; 0 failed; 0 ignored
   marketplace_reputation_async  : ok. 17 passed; 0 failed; 0 ignored
   task_market                   : ok. 32 passed; 0 failed; 0 ignored
   tv_0862_c7_cost_overflow      : ok. 4 passed; 0 failed; 0 ignored
   tv_provider_stake_serde_default: ok. 3 passed; 0 failed; 0 ignored
   zk_vectors                    : ok. 10 passed; 0 failed; 0 ignored
   doc-tests (3 crates)          : ok. 0 passed; 0 failed
   ```
   Total: 2014 passed, 0 failed, 8 ignored.
3. `git show --stat` / `git show` for `9abad5be` and `0276cc94` (diff and file states read, no writes).
4. Read-only greps/reads: `grep -rn "did_migration_map"` (no hits under `crates/`), `grep -rn "TV-0873-8\|TV-0873-9"`, `ls crates/quota-router-storage/migrations/`, JSON dumps of the nine `capability-zk` fixtures, and a Python base58 length census over 200 000 random 32-byte values (43 chars: 11022, 44 chars: 188978; a 42-char payload requires ≥2 leading zero bytes, ≈1/4096).

**Not run / scope limits.** `cargo test -p quota-router-storage` was **not** run (outside the permitted command list), so the spend-ledger vectors TV-0862-14 / TV-0862-14b were inspected by reading, not executed. `scripts/validate_cites.sh` was not run (user-initiated only). No files inside the repository were created, modified or deleted; the only file written is this report, at `/tmp/orr-family-r2-zk-ledger.md` (outside the repository).

## 5. Summary

The RFC-0873 Phase 3 re-keying work is largely faithful: the ZK mint canonicalizes the holder DID before the message root is computed and records the old→new mapping, the verifier compares holder DIDs canonically and fails closed, the governance vote ledger canonicalizes at write and refuses a duplicate vote under another spelling, the role-nonce counter re-keys legacy entries on read, the peer table re-keys on load, and the DID registry's A5 write check is in place; the permitted test command passes with 2014 tests green and zero failures. Three MEDIUM defects remain: the spend ledger's "migration" deletes legacy holder rows instead of rewriting them and records no old→new mapping, runs on every open and cannot abort as a whole (F1 — and the RFC corpus contradicts itself here, since RFC-0873's artifact table and RFC-0862 v2.0.13 both say "evict" while Rule F9 and §Data Migration Mechanism say "rewrite, record the mapping, abort as a whole"); the role binding store neither canonicalizes on write nor re-keys legacy entries on read, so a canonical lookup misses a legacy-filed binding in violation of Rule F11 (F2); and the peer table's add path refuses canonical DIDs with a 42-character base58 payload that the substrate's own vocabulary accepts (F3). Four LOW findings are documentation-only: a stale "NO DID validation" module doc in the spend ledger (F4), ZK fixtures missing the RFC-0958 v1.8 old→new mapping in `notes` (F5), and two stale mission statements — a TV-0873-8/TV-0873-9 mis-citation and a peer-table claim reversed by commit `0276cc94` (F6, F7). No HIGH findings.
