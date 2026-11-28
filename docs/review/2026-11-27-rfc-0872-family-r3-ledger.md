# Round 3 — adversarial review of the spend ledger's DID migration (RFC-0872 family)

**Reviewed change:** `caf6b6cb` — "fix(0862): rewrite the spend ledger's migrated rows instead of evicting them"
**Oracle:** RFC-0873 v1.9 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md`), RFC-0862 v2.0.14 (`rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md`)
**Scope:** `crates/quota-router-storage/src/stoolap_spend_ledger.rs`, `migrations/v021__create_did_migration_map.sql`, `src/migrations.rs`, `tests/tv_0862_spend_ledger.rs`, `tests/stoolap_idempotent_alter.rs`, `tests/stoolap_migration_chain.rs`
**Mode:** read-only. No file in the repository was modified. (`git archive caf6b6cb | tar -x -C /tmp/orr-src` was used to build the reviewed code outside the repo; `git status` shows only pre-existing modifications in four unrelated crates.)

## 0. State of the branch (read this first)

While the review was running, `next` moved: `HEAD` is now `fbdf6c8a`, i.e. two commits sit on top of the reviewed `caf6b6cb`:

```
fbdf6c8a fix(0873b): migrate a signature-form DID instead of refusing it   (octo-wallet index only)
2d407cc3 fix(0862): make the spend ledger's migration atomic, and catch every collision
861ef9fa fix(0862): move the migration catalog's version pins to v021
caf6b6cb <-- the reviewed change
```

`2d407cc3` already closes **R3-01** (it wraps the whole migration in one `tx`) and **R3-02** (it computes every row's _target_ key and checks the targets against each other, so the collision check is symmetric) and adds TV-0862-14d. The findings below are stated against the **reviewed change `caf6b6cb`** (as the assignment specifies) and each one records whether it is still open at `HEAD`. R3-03 … R3-07 are still open at `HEAD`.

## 1. Findings table

| id    | severity | file:line (at `caf6b6cb`)                                                                                 | RFC section                                                                                      | one-line statement                                                                                                                                                                                                                                                                 |
| ----- | -------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R3-01 | HIGH     | `crates/quota-router-storage/src/stoolap_spend_ledger.rs:844-874`                                         | RFC-0873 §Data Migration Mechanism, item 4 + preamble                                            | The apply loop is three independent autocommit statements (DELETE, INSERT, mapping INSERT) with no transaction, so a storage failure midway leaves the ledger half migrated and can destroy the prepaid balance outright.                                                          |
| R3-02 | HIGH     | `stoolap_spend_ledger.rs:780, 812-823`                                                                    | RFC-0873 Rule F9, §Data Migration Mechanism item 5, artifact-table row `spend_ledger.holder_did` | The collision check compares only against rows _already visited_, so a legacy row scanned before the canonical row it collides with is not caught: the migration splits one balance across two rows with the same primary key and reports success.                                 |
| R3-03 | MEDIUM   | `stoolap_spend_ledger.rs:721-728` (+ `501`, `594`)                                                        | RFC-0873 Rule F2, Rule F8, TV-0873-8                                                             | `require_canonical_holder` cannot distinguish the canonical form from the signature form, so `seed`/`try_deduct` accept and store a signature-form DID — an identity form the RFC forbids in a stored record — and the same key can then live under two spellings (Rule F9 split). |
| R3-04 | MEDIUM   | `migrations/v021__create_did_migration_map.sql:17-21`                                                     | RFC-0873 §Data Migration Mechanism item 4                                                        | The mapping's key is `(artifact, old_did)` while the ledger's key is `(holder_did, macaroon_id)`: a holder with two prepaid macaroons produces two _identical_ mapping rows, so the mapping cannot say which balance moved.                                                        |
| R3-05 | MEDIUM   | `tests/tv_0862_spend_ledger.rs:1033-1087`                                                                 | RFC-0873 §Data Migration Mechanism items 4-5; RFC-0862 TV-0862-14b/14c                           | TV-14c's fixture contradicts its own comment (only the bad row is inserted), nothing asserts that the mapping table is empty after an abort, and the vectors miss the legacy+canonical collision, the signature form and the two-macaroon mapping.                                 |
| R3-06 | LOW      | `stoolap_spend_ledger.rs:83, 932`; `rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md:1212` | —                                                                                                | Documentation claims false of the code: the migration "evicts", the module cites v2.0.13, and the rewrite is said to "only read" the legacy rows.                                                                                                                                  |
| R3-07 | LOW      | `stoolap_spend_ledger.rs:770-776, 813`                                                                    | RFC-0873 §Roles and Authorities (Migrator: "one-shot per artifact; idempotent")                  | The migration runs on **every** open with an unfiltered full scan, and the collision test is a linear scan inside a loop (O(n²)).                                                                                                                                                  |

## 2. Findings in full

### R3-01 (HIGH) — the rewrite is not atomic; a mid-apply failure destroys the balance

**Code** (`crates/quota-router-storage/src/stoolap_spend_ledger.rs`, at `caf6b6cb`):

```rust
844:            self.db
845:                .execute(
846:                    "DELETE FROM spend_ledger WHERE holder_did = ? AND macaroon_id = ?",
847:                    (old_holder.clone(), macaroon_id.clone()),
848:                )
849:                .map_err(|e| SpendLedgerError::Storage(format!("migrate: delete: {e}")))?;
850:            self.db
851:                .execute(
852:                    "INSERT INTO spend_ledger \
853:                     (holder_did, macaroon_id, balance, updated_at_unix_ms) \
854:                     VALUES (?, ?, ?, ?)",
...
862:                .map_err(|e| SpendLedgerError::Storage(format!("migrate: insert: {e}")))?;
863:            self.db
864:                .execute(
865:                    "INSERT INTO did_migration_map (artifact, old_did, new_did) \
866:                     VALUES (?, ?, ?)",
...
873:                .map_err(|e| SpendLedgerError::Storage(format!("migrate: map: {e}")))?;
```

Three separate `Database::execute` calls, each autocommitted; no `begin()`/`commit()` anywhere in `migrate_non_canonical_rows`.

**RFC-0873 §Data Migration Mechanism:**

> "A DID migration MUST therefore be implemented as a **Rust-side data migration** owned by the artifact's crate, **run inside the substrate's transaction where the artifact supports one**. This RFC does not extend the `Migration` trait."
>
> "4. … The mapping is written **in the same transaction as the rewrite**;"

The artifact _does_ support a transaction — the same file uses one for the drain (`stoolap_spend_ledger.rs:629-677`: `self.db.begin()` → `tx.query` → `tx.execute` → `tx.commit()`).

**Why they disagree.** Item 4 is explicit that the mapping and the rewrite share one transaction; the code writes them in three independent transactions, and the substrate it depends on has the transaction API it needs.

**Exactly what happens on a storage failure midway (the assignment's question 1).** Let the ledger hold three legacy rows; the disk errors on the third:

1. Row 1: `DELETE` (committed) → `INSERT` under the canonical key (committed) → mapping row (committed).
2. Row 2: same, committed.
3. Row 3: `DELETE` commits, then the `INSERT` fails (disk full) → `Err(SpendLedgerError::Storage)`.

The ledger is now **half migrated**: rows 1-2 sit under the canonical key with their mappings, row 3's row has been **deleted** and its balance is **gone** (the insert never landed), and rows 4+ were never touched. The error is `Storage`, not `MigrationAborted`, so `open_path` returns `Err` (`stoolap_spend_ledger.rs:448-455`: only `MigrationAborted` is swallowed into `migration_abort`; every other error is `return Err(e)`). The ledger therefore **does not open at all**, and the reason is not recorded on the ledger — the operator gets a bare `Storage` error and cannot tell that a balance was destroyed. The next open _does_ re-run the migration, so the surviving legacy rows are eventually rewritten — but the balance destroyed at step 3 is unrecoverable, and a row whose `INSERT` landed while its mapping `INSERT` failed is left under the canonical key with **no mapping**, and the next open will never repair it (the row is canonical, so it is not migrated again).

**Smallest correct fix.** Wrap the whole migration in one transaction (`let mut tx = self.db.begin()?;` … `tx.execute(...)` for the three statements … `tx.commit()?;`); every early return (both `MigrationAborted` paths) then drops the transaction and rolls back, so "the ledger is left exactly as it was" becomes true for _every_ failure, not just the canonicalization one. _(This is what `2d407cc3` does.)_

**Status at `HEAD`:** fixed by `2d407cc3`.

### R3-02 (HIGH) — the collision check is one-sided; the migration can split a balance in two

**Code** (`stoolap_spend_ledger.rs`, at `caf6b6cb`):

```rust
780:        let mut taken: Vec<(String, Vec<u8>)> = Vec::new();
...
792:            let canonical = match Self::require_canonical_holder(&holder_text) {
793:                Ok(()) => {
794:                    taken.push((holder_text, macaroon_id.clone()));
795:                    continue;
796:                }
...
812:            let key = (canonical.clone(), macaroon_id.clone());
813:            if taken.contains(&key) {
814:                return Err(SpendLedgerError::MigrationAborted { … });
822:            }
823:            taken.push(key);
```

`taken` only holds the rows **already visited**, so the guard fires only when the _occupying_ row was scanned first.

**RFC-0873:**

> Rule F9 — "A table whose DID column is part of the primary key MUST have its rows rewritten by a data migration. **Dual-writing the two spellings is forbidden:** the two spellings partition one identity's records, and **every allowance or balance filed under the identity is then counted per spelling.**"
>
> §Data Migration Mechanism, item 5 — "abort the whole migration on any row it cannot canonicalize, leaving the artifact unmigrated and readable in its pre-migration form."
>
> Artifact table, `spend_ledger.holder_did` — "the migration **rewrites** a non-canonical row onto the canonical key and records the old-to-new mapping (Rule F9, §Data Migration Mechanism); a row it cannot canonicalize aborts the migration as a whole and the ledger is left unmigrated".

**Why they disagree.** A legacy row and an existing canonical row for the same identity and the same macaroon are two rows that must become one; the RFC's artifact table requires the _refusal_ (abort, nothing written), and Rule F9 forbids the alternative (two rows, balance counted per row). The code's refusal is conditional on the scan order.

**Reproduction (against the reviewed commit, built from `git archive caf6b6cb` into `/tmp/orr-src`).** A ledger holding one retired hex spelling of a key and the canonical spelling of the same key, with the same macaroon id (plus three filler rows so that the retired row is scanned first):

```
BEFORE rows=5
   AFTER row did:octo:z5kWR… bal=5      (filler)
   AFTER row did:octo:z2MsPG… bal=5      (filler)
   AFTER row did:octo:zCv58F… bal=5      (filler)
   AFTER row did:octo:z2EdVM… bal=222    (the pre-existing canonical row)
   AFTER row did:octo:z2EdVM… bal=111    (the rewritten legacy row — SAME key, second row)
AFTER rows=5 abort_is_some=false
legacy balance=None canonical balance=Some(222)
   map did:octo:0304…0122 -> did:octo:z2EdVM…   (map count=1)
```

The migration **reported success** (`migration_abort() == None`), wrote the mapping, and left **two rows with the same primary key** `(holder_did, macaroon_id)` — one carrying the holder's original 222 and one carrying the legacy 111. Consequences, all confirmed by reading the code:

- `balance()` (`stoolap_spend_ledger.rs:684-705`) is `SELECT balance … LIMIT 1` → it reports **222**; the 111 is invisible to every read.
- `try_deduct` (`stoolap_spend_ledger.rs:660-669`) is `UPDATE spend_ledger SET balance = ? WHERE holder_did = ? AND macaroon_id = ?` with **no `LIMIT`** → it updates **both** rows, so the holder's spendable budget is the sum of two rows: the split balance Rule F9 forbids, and the §Security Considerations spelling-split hazard the RFC calls a present cap bypass.
- The substrate does not enforce the primary key (a duplicate-key `INSERT` succeeds and creates a second row — verified), so nothing downstream rejects the duplicate.

The same fixture sometimes aborts cleanly (`abort_is_some=true`, 5 rows before → 5 rows after, `map count=0`), because the storage iteration order is not stable between processes: **whether the holder's balance is split or the migration refuses is not deterministic**.

The doc claims are false of the code for the missed order: `stoolap_spend_ledger.rs:751-755` ("or a row whose canonical key is already taken — leaves the ledger exactly as it was") and `761-765` ("`MigrationAborted` when a row cannot be canonicalized **or when its canonical key is already taken** — in which case nothing was written").

**Smallest correct fix.** Compute every row's _target_ key `(canonical_holder, macaroon_id)` first — including the rows that do not move — and check the targets against each other, so the refusal does not depend on the order. _(This is what `2d407cc3` does; it also adds TV-0862-14d.)_

**Status at `HEAD`:** fixed by `2d407cc3`; re-running the reproduction against `HEAD` aborts symmetrically (12/12 runs).

### R3-03 (MEDIUM) — the "canonical" check cannot tell the canonical form from the signature form

**Code** (`stoolap_spend_ledger.rs:721-728`, used by `seed` at `501` and `try_deduct` at `594`):

```rust
721:    fn require_canonical_holder(holder_did: &str) -> Result<(), SpendLedgerError> {
722:        match octo_ident::did_forms::parse_identity_did(holder_did) {
723:            Ok(canonical) if canonical.as_str() == holder_did => Ok(()),
724:            _ => Err(SpendLedgerError::NonCanonicalHolder { … }),
```

`parse_identity_did` returns a `did:octo:z…` string **unchanged** (`crates/octo-ident/src/did_forms.rs:170-175`), so the comparison is a tautology for every `did:octo:z` string — including the **signature form**, which carries the key itself instead of the key's hash.

**RFC-0873:**

> Rule F2 — "the signature form may appear only in the envelope's `from_did` and `signer_did` fields. It **MUST NOT** be used as an identity identifier, in an operator-facing string, **in a stored record**, or in a CLI argument."
>
> Rule F8 — "A boundary that **cannot distinguish** the accepted value from another form **MUST NOT store it in an identity field**: it MUST obtain the identity form from the key holder (Rule F5) instead."
>
> TV-0873-8 — "parse_identity_did(signature_did_from_key(pk)) = Ok(signature_did_from_key(pk)) # A2 cannot distinguish … The test pins that **no identity field stores a value that `parse_identity_did` returned unchanged from a signature-form input.** A boundary that cannot make that distinction MUST obtain the identity form from the key holder (Rule F5) instead of recording the parsed value."

**Why they disagree.** `spend_ledger.holder_did` _is_ an identity field (Rule F5: "a spend-ledger row's holder DID MUST be the canonical DID of the holder whose capability is presented"), and the ledger cannot distinguish the two forms — so it must not store the string it was given as an identity. It does.

**Reproduction (against `caf6b6cb`):**

```
seed(signature-form) -> true
seed(canonical)       -> true
try_deduct(signature-form) -> Ok(490)
   row did:octo:zLcNR2RPX9mMG1a23dfG6yQNvLUctx4sniKXKH9TV3ym bal=490   (signature form)
   row did:octo:zEEBKfMzghGxongQsXEfQuJxMiEvyW28qvXH3Bvvw8sUB bal=500   (canonical form, same key)
   migration_abort=None
```

Two spellings of one key, two rows, two balances — the Rule F9 split the ledger exists to prevent, produced by the ledger's own boundary. The migration also classifies the signature-form row as "already canonical", so it is neither rewritten nor aborted: the RFC-0873 artifact row ("the migration rewrites a non-canonical row onto the canonical key") and the code's own claim ("aborting as a whole on a row it cannot canonicalize", `stoolap_spend_ledger.rs:751-755`; RFC-0862 v2.0.14's amendment note) are false for this form. The row _cannot_ be canonicalized — the ledger holds no key material, so `canonical_did_from_key` is not derivable from the row.

**Smallest correct fix.** The boundary must not accept an identity it cannot prove canonical. Either (a) the wallet-node boundary hands the ledger the canonical DID it derived from the holder's key (Rule F5 / TV-0873-8's "obtain the identity form from the key holder") and the ledger refuses everything else, or (b) the ledger takes the holder's key and derives the canonical DID itself. In the migration, a row whose holder DID is a `did:octo:z` string that is not the canonical form of a known key must **abort** the migration (item 5), not be silently accepted. Note that `fbdf6c8a` applies exactly this reasoning to the _wallet index_ (a record that holds the key can be rewritten to the canonical form); the spend ledger's row holds no key, so the same reasoning ends in a refusal, not a rewrite.

**Status at `HEAD`:** still open.

### R3-04 (MEDIUM) — the mapping's key omits the macaroon id

**Code** (`crates/quota-router-storage/migrations/v021__create_did_migration_map.sql:17-21`):

```sql
CREATE TABLE IF NOT EXISTS did_migration_map (
    artifact BLOB NOT NULL,
    old_did BLOB NOT NULL,
    new_did BLOB NOT NULL,
    PRIMARY KEY (artifact, old_did)
);
```

The ledger's key is `(holder_did, macaroon_id)` (`migrations/v007__create_spend_ledger.sql:35-41`); the mapping's key is `(artifact, old_did)`.

**RFC-0873 §Data Migration Mechanism, item 4** — "record the old-to-new mapping required by Rule F10. … for a SQL table, a `did_migration_map` row in the same schema." The artifact table's spend-ledger row treats the ledger's row as the unit ("the migration **rewrites** a non-canonical row onto the canonical key"): the unit that moves is `(holder_did, macaroon_id)`.

**Why they disagree.** A holder prepaid under two macaroons produces two rows that both move, with the same `old_did` and the same `new_did`; the mapping therefore cannot say _which balance_ went where.

**Reproduction (against `caf6b6cb`)** — one legacy holder, two macaroon ids:

```
two-macaroon case: abort=None
   map did:octo:090a…2828 -> did:octo:z8YDHGL…Rqy
   map did:octo:090a…2828 -> did:octo:z8YDHGL…Rqy
   map count=2
   row did:octo:z8YDHGL…Rqy bal=111
   row did:octo:z8YDHGL…Rqy bal=222
```

Two **identical** mapping rows — the primary key is not enforced by the substrate (a duplicate-key insert succeeds and creates a second row; verified), so the duplicates accumulate silently instead of being rejected. A consumer resolving "where did my balance go?" gets two indistinguishable answers, and the mapping's declared key contradicts the artifact's key.

**Smallest correct fix.** Add the macaroon id to the mapping (`macaroon_id BLOB NOT NULL`) and make the key `(artifact, old_did, macaroon_id)`, so one mapping row names one moved ledger row.

**Status at `HEAD`:** still open.

### R3-05 (MEDIUM) — test coverage: the vectors do not pin the properties that broke

**Code** (`crates/quota-router-storage/tests/tv_0862_spend_ledger.rs`):

- `tv_0862_14b_the_migration_rewrites_a_row_onto_the_canonical_key` (line 949) **asserts the property**, not the implementation: the balance survives (`Some(dqa(777))`), the retired spelling names no row, the mapping row names the artifact, the old spelling and the new spelling. Good.
- `tv_0862_14c_a_row_that_cannot_be_canonicalized_aborts_the_whole_migration` (line 1033) — its comment says _"One good legacy row and one row whose holder is not a DID form"_, but **only the bad row is inserted**. The abort path that matters — a good row _and_ a bad row, where an implementation that writes as it goes would leave the good row rewritten — is never exercised. The vector also never asserts that `did_migration_map` is empty after the abort; it only counts `spend_ledger` rows ("the abort wrote no rows").

**RFC-0873 §Data Migration Mechanism, items 4-5** require that the mapping be written _with_ the rewrite and that an abort write nothing at all. Neither is pinned for the abort path.

Missing negative cases (assignment question 8):

| case                                                                                                               | pinned?                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------- |
| two legacy rows that re-mint to the **same** canonical DID                                                         | not in `caf6b6cb` (TV-0862-14d, added by `2d407cc3`, covers two _legacy_ spellings — which the old code already caught) |
| a legacy row whose **canonical key is already occupied** by a canonical row (the case that actually broke — R3-02) | **no**                                                                                                                  |
| the mapping table is empty after an abort                                                                          | **no**                                                                                                                  |
| a good row + a bad row (partial-write detection)                                                                   | **no** (the fixture contradicts its own comment)                                                                        |
| the signature-form holder (R3-03)                                                                                  | **no**                                                                                                                  |
| a holder with two macaroons → two distinct mappings (R3-04)                                                        | **no**                                                                                                                  |

**Smallest correct fix.** Fix TV-14c's fixture to insert the good row as its comment says, assert `did_migration_map` is empty after the abort, and add a vector for the legacy+canonical collision in **both** scan orders (or, once the target check is symmetric, one vector that pins "neither balance is touched and no mapping is written").

**Status at `HEAD`:** partially addressed (`2d407cc3` adds TV-0862-14d); the rest is still open.

### R3-06 (LOW) — documentation claims false of the code

- `stoolap_spend_ledger.rs:932` — `raw_execute`'s doc: "a row filed under a non-canonical holder, for instance, which is exactly what **the migration has to evict**". The migration **rewrites**; it never evicts. (This is a leftover from the eviction era the commit removed.)
- `stoolap_spend_ledger.rs:83` — the module header cites "**(RFC-0862 v2.0.13)**" while the amendment in force is v2.0.14 (the file's own body describes the v2.0.14 rewrite).
- `rfcs/accepted/networking/0862-writer-election-bootstrap-v130.md:1212` (§No-DID-validation convention, amended by v2.0.14) — "the refusal is on the **write** path (`seed`, `try_deduct`), while a migration needs only to **read** the legacy rows, **which the rewrite does**". The rewrite _deletes and inserts_ (`stoolap_spend_ledger.rs:844-862`); it does not only read. The sentence is a leftover from the eviction era and is false in the very amendment that introduced the rewrite.

**Smallest correct fix.** Correct the three sentences (the `raw_execute` doc, the module header's version, and the RFC-0862 convention sentence) to describe the rewrite.

### R3-07 (LOW) — the migration runs on every open, at O(n²)

**Code** — `stoolap_spend_ledger.rs:770-776` runs an unfiltered `SELECT … FROM spend_ledger` on **every** `open_path`, and the collision test at line 813 is `taken.contains(&target)` — a linear scan of a `Vec` inside the row loop, i.e. O(n²) in the number of rows.

**RFC-0873 §Roles and Authorities** — the Migrator row: "one-shot per artifact; idempotent"; §Lifecycle — "a migration is operator-initiated". The amended RFC does put the spend-ledger migration on the ledger's open path (artifact table + v1.9), so _running_ it on open is not itself a rule break; the cost is. On a ledger with many rows, every open pays a full table scan (and the quadratic collision check).

**Smallest correct fix.** Record the migration's completion (e.g. a row in `did_migration_map` or a schema-version marker keyed by the artifact) and skip the scan when the ledger is known to be migrated; or keep the scan but make the collision check O(n) with a hash set.

**Status at `HEAD`:** still open (the O(n²) check is now `targets.contains`, same shape).

## 3. Verified clean

- **The plan is computed before any write, so a row that cannot be canonicalized aborts with nothing written.** `stoolap_spend_ledger.rs:767-831` (pass 1) precedes the apply loop at `836`; the unparseable-row abort at `800-807` returns before the first `execute`. Verified: a ledger with 5 rows (one unparseable) reopens with the same 5 rows, `map count=0`, `migration_abort()` naming the offending row. (Pinned by TV-0862-14c.)
- **The abort is reachable and is not fatal to the open.** `stoolap_spend_ledger.rs:448-455` swallows `MigrationAborted` into `ledger.migration_abort` and opens the ledger; `migration_abort()` (`:465`) exposes the reason. Verified for the unparseable-row case.
- **After an abort the legacy rows are inert**: `try_deduct` refuses a non-canonical holder at `:594` (and `seed` at `:501`), so a holder cannot spend through a legacy-spelled row; the balance is stranded, not spendable. Verified.
- **The balance, the macaroon id and the timestamp travel with the row.** The plan carries `macaroon_id`, `balance`, `updated_at` (`stoolap_spend_ledger.rs:824-830`) and the insert re-writes them (`:850-862`). Verified by TV-0862-14b (777 preserved) and by the harness (the rewritten row keeps 111).
- **The Dqa scale invariant holds.** `balance` is a raw `INTEGER` at scale 0 (`migrations/v007__create_spend_ledger.sql:38`); the migration copies the raw `i64` (`:788`, `:858`) without rescaling, so no value changes.
- **No production path writes a non-canonical holder.** The only writers of the _stoolap_ `spend_ledger` are `seed` (`:492`, canonical-checked) and `try_deduct` (`:585`, canonical-checked); `grep` finds no other `INSERT/UPDATE spend_ledger` outside the crate's tests (`crates/quota-router-core/src/storage.rs` writes a _different_, schema-incompatible table of the same name, as `v007` documents). `raw_execute` is a public method whose only callers in the tree are the test fixtures — its "test-only" marking is honest about the code, though it is only a doc comment on a public method (R3-06).
- **The migration is idempotent in the row set**: after a successful rewrite the rows are canonical, so a later open plans nothing and writes nothing (verified: a second reopen leaves the row count and the mapping count unchanged).
- **The catalog entry is correct and the version pins are consistent**: `crates/quota-router-storage/src/migrations.rs:121-126` registers v021 (`create_did_migration_map`), and `tests/stoolap_idempotent_alter.rs` was moved from 20 to 21 for the first apply and the retry.
- **The mapping table is created in the consumer crate** (`migrations/v021__create_did_migration_map.sql`), consistent with the consumer-side schema convention `docs/architecture/stoolap-integration.md` states.

## 4. Commands run and their exact results

```
$ cargo test -p quota-router-storage
   test result: ok. 165 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out   (unit)
   test result: ok. 2 passed; 0 failed   (tests/tv_0862_spend_ledger.rs)
   test result: ok. 16 passed; 0 failed
   test result: ok. 25 passed; 0 failed
   test result: ok. 4 passed; 0 failed
   test result: ok. 30 passed; 0 failed
   test result: ok. 25 passed; 0 failed
   Doc-tests: 0 passed; 1 ignored
   → all green, no failures
```

Harness (built **outside** the repository, against `git archive caf6b6cb` exported to `/tmp/orr-src`, plus a run against the current worktree):

```
$ cargo run   # R3-02 reproduction, reviewed commit caf6b6cb
BEFORE rows=5
   AFTER row did:octo:z5kWR… bal=5
   AFTER row did:octo:z2MsPG… bal=5
   AFTER row did:octo:zCv58F… bal=5
   AFTER row did:octo:z2EdVM… bal=222
   AFTER row did:octo:z2EdVM… bal=111        ← second row under the SAME primary key
AFTER rows=5 abort_is_some=false
legacy balance=None canonical balance=Some(222)
   map did:octo:0304…0122 -> did:octo:z2EdVM…   (map count=1)

$ cargo run   # R3-03, reviewed commit caf6b6cb
seed(signature-form) -> true
seed(canonical)       -> true
try_deduct(signature-form) -> Ok(490)
   row did:octo:zLcNR2RPX9mMG1a23dfG6yQNvLUctx4sniKXKH9TV3ym bal=490
   row did:octo:zEEBKfMzghGxongQsXEfQuJxMiEvyW28qvXH3Bvvw8sUB bal=500
   migration_abort=None

$ cargo run   # R3-04, reviewed commit caf6b6cb
two-macaroon case: abort=None
   map did:octo:090a…2828 -> did:octo:z8YDHGL…Rqy
   map did:octo:090a…2828 -> did:octo:z8YDHGL…Rqy
   map count=2

$ cargo run   # same fixture against the current worktree (HEAD, with 2d407cc3)
… abort_is_some=true, rows before == rows after, map count=0   (12/12 runs)
```

Read-only commands used: `git show`, `git log`, `git status`, `git archive` (export only), `grep`, `sed`, `cargo test`. No repository file was created, modified or deleted; `scripts/validate_cites.sh` was not run.

## 5. Summary

The highest-severity surviving finding against the reviewed change `caf6b6cb` is **R3-02 (HIGH)**: the migration's collision check compares each row's target key only against the rows it has _already scanned_, so a legacy row that is scanned before the canonical row it collides with is not caught — the migration then deletes the legacy row, inserts a **second row under the same `(holder_did, macaroon_id)` primary key**, writes the mapping and reports success, leaving the holder's prepaid balance split across two rows of one key (Rule F9's forbidden dual-write, with `balance()`'s `LIMIT 1` hiding one of them and `try_deduct`'s unlimited `UPDATE` charging both). The reproduction against `caf6b6cb` is deterministic in its consequence and non-deterministic in whether the guard fires, because the storage iteration order is not stable. **R3-01 (HIGH)** — the three-statement, transaction-less apply loop — is the mechanism that turns any mid-apply storage error into a half-migrated ledger or a destroyed balance, and it violates RFC-0873 §Data Migration Mechanism item 4's "the mapping is written in the same transaction as the rewrite". Both HIGH findings are already closed on `next` by the follow-up commit `2d407cc3` (one transaction + a symmetric target-key check, with TV-0862-14d), which this review independently reproduced as working. Still open at `HEAD` are the MEDIUM findings **R3-03** (the ledger's "canonical" check cannot distinguish the signature form, so a signature-form DID is stored and spent as an identity — Rule F2 / Rule F8 / TV-0873-8 — and the same key can then live under two spellings), **R3-04** (the mapping's key omits the macaroon id, so a holder with two prepaid macaroons yields two identical mapping rows) and **R3-05** (the test vectors do not pin the abort's "nothing written" property, and miss the legacy+canonical collision, the signature form and the two-macaroon mapping), plus the LOW documentation and per-open-cost findings.
