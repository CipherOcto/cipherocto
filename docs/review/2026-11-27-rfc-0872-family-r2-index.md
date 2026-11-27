# Adversarial review — RFC-0873 Phase 2 wallet identity migration (commit `591bd041`)

Repository: `/home/mmacedoeu/_w/ai/cipherocto` (branch `next`). Read-only review; no repository file was modified.
Oracle: `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` (RFC-0873), plus RFC-0010 (canonical DID derivation) and `crates/octo-ident/src/did_forms.rs` (vocabulary).

## 1. Findings table

| id   | severity | file:line                                                                                                                 | RFC section                                                                              | one-line statement                                                                                                                                                                                                                                                                       |
| ---- | -------- | ------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-01 | HIGH     | `crates/octo-wallet/src/identity_store.rs:422` (write) vs `:456-467` (validation)                                         | §Data Migration Mechanism (items 4–5), §Lifecycle Requirements                           | The migrated index is written to disk **before** the reader's duplicate-record validation, so a version-1 index whose records collide on the canonical DID is destroyed (overwritten as version 2) and the wallet then refuses to open — forever.                                        |
| F-02 | MEDIUM   | `crates/octo-wallet/src/index_migration.rs:85,101-103,179`                                                                | §Data Migration Mechanism ("running it on already-migrated state is a no-op"), TV-0873-7 | `migrate_index_to_v2` never reads the input index's `old_to_new`, so migrating an already-migrated index **drops the recorded Rule F10 mapping**; migrate-twice bytes ≠ migrate-once bytes.                                                                                              |
| F-03 | MEDIUM   | `crates/octo-wallet/src/index_migration.rs:253-258`                                                                       | §A6 (abort rule), §Error Handling                                                        | A version-1 index whose `active_did` names no record **panics** (`assert!`) inside the migration instead of returning a typed error; the panic escapes `WalletStore::open_at`.                                                                                                           |
| F-04 | MEDIUM   | `crates/octo-wallet/src/identity_store.rs:1142-1147` (unlock check) vs `crates/octo-wallet/src/index_migration.rs:92-107` | §A6 (rewrite from `pubkey_bytes`), §Implicit Assumptions Audit                           | The migration rewrites every record's DID from its key, which erases a stored DID/key mismatch — so the "record whose DID and public key disagree" integrity check in `unlock` can never fire again, and `old_to_new` then points the pre-migration DID at a _different_ key's identity. |
| F-05 | LOW      | `crates/octo-wallet/tests/tv_0873_wallet_index.rs:150-162`                                                                | TV-0873-7                                                                                | The idempotence vector asserts the implementation (and enshrines F-02) instead of the property the RFC states (byte-identical output for migrate-twice vs migrate-once).                                                                                                                 |
| F-06 | LOW      | `crates/octo-wallet/src/index_migration.rs:110-119`                                                                       | §A6 ("reporting the offending record's DID and key width")                               | The abort diagnostic names the offending DID but never the offending **key width**, which A6 requires.                                                                                                                                                                                   |
| F-07 | LOW      | `crates/octo-wallet/src/index_migration.rs:78-83`                                                                         | §A6 (rotation events are marked, not an error)                                           | The function's `# Errors` doc claims a rotation event whose successor is not among the records is an error; the code marks it non-lookup-bearing (which is what A6 requires).                                                                                                            |
| F-08 | LOW      | `crates/octo-wallet/src/index_migration.rs:222-229,245-259`                                                               | §A2 note (signature form is byte-indistinguishable)                                      | `is_canonical_identity_did` returns `true` for a **signature-form** DID, so the assertion it backs cannot detect one; the doc claim "already in the canonical identity form" is false of the code.                                                                                       |
| F-09 | LOW      | `crates/octo-wallet/src/index_migration.rs:56,176` vs `crates/octo-wallet/src/identity_store.rs:47,400-407`               | §Lifecycle Requirements (wallet index v1 → v2)                                           | The migrated file is stamped with a **second** version constant (`MIGRATED_WALLET_INDEX_VERSION`), not `WALLET_INDEX_VERSION`; the two are equal today, but a future bump makes the migration write a version the reader refuses.                                                        |
| F-10 | LOW      | `crates/octo-wallet/src/identity_store.rs:428`                                                                            | —                                                                                        | The write-failure diagnostic contains a run of stray spaces (`"could not be                          written back"`).                                                                                                                                                                    |
| F-11 | LOW      | `crates/octo-wallet/tests/tv_0873_wallet_index.rs` (whole file)                                                           | §Test Vectors, §A6                                                                       | Missing negative cases: an empty version-1 index, a version-1 record whose DID does not match its `pubkey_bytes`, a version-1 index whose `active_did` is dangling (F-03), a version-1 index whose records collide (F-01), and a version-2 file that lacks `old_to_new`.                 |

Counts: **1 HIGH, 3 MEDIUM, 7 LOW**. No finding survived that is only a style preference.

## 2. Findings in full

### F-01 — HIGH — the migration writes before the reader validates; the pre-migration file is destroyed and the wallet is permanently unopenable

**Code** (`crates/octo-wallet/src/identity_store.rs:414-435`):

```rust
let mut index = if index.version == crate::index_migration::LEGACY_WALLET_INDEX_VERSION
{
    let outcome = crate::index_migration::migrate_index_to_v2(&index)?;
    // The migrated index is written back so the next open reads
    // version 2 and the migration is not repeated. ...
    if let Err(e) = write_index_atomically(root, &outcome.index) {
        return Err(WalletError::IndexMigrationAborted { detail: format!(...) });
    }
    outcome.index
} else {
    index
};
```

and, **after** that write (`crates/octo-wallet/src/identity_store.rs:456-467`):

```rust
let mut seen = std::collections::BTreeSet::new();
for record in &index.records {
    if !seen.insert(record.did.as_str().to_owned()) {
        return Err(WalletError::IndexCorrupt {
            detail: format!(
                "store.json index contains duplicate records for {}; refusing to open \
                 rather than resolve that DID differently for reads and writes",
                record.did
            ),
        });
    }
}
```

**RFC-0873 §Data Migration Mechanism**:

> 4. record the old-to-new mapping required by Rule F10. The mapping is written to a migration record owned by the artifact's crate — for the wallet index, a `did_migration` map in the index file itself (version 2 carries `old_to_new`) … The mapping is written in the same transaction as the rewrite;
> 5. **abort the whole migration on any row it cannot canonicalize, leaving the artifact unmigrated and readable in its pre-migration form.**

and §Lifecycle Requirements:

> wallet index v1 → wallet index v2 | the wallet store opens a version-1 index | yes | the index is rewritten in memory and written back as version 2; the records are re-sorted by the canonical DID

**Why they disagree.** The migration is written to disk _before_ the reader's structural validation runs. Two version-1 records that carry the same 32-byte public key (a v1 index whose stored DIDs were hand-edited, or written by a build that predates the duplicate check) are re-minted to the **same** canonical DID. The migration output is therefore an index with duplicate DIDs — which the reader refuses. But the refusal happens _after_ `write_index_atomically`, so the version-1 file has already been replaced by the version-2 file. The next open reads version 2 (accepted by the gate), runs the same duplicate check, and refuses again. There is no path back: the pre-migration artifact is gone and the store can never open.

Measured (throwaway probe program outside the repository, since deleted; the fixture was a version-1 `store.json` with two records carrying the same `pubkey_bytes`):

```
P2 first open  -> Some("wallet index is inconsistent: store.json index contains duplicate records for
                    did:octo:z7zr1DR5HiuUvX1X6QC81h9w7h43nXYQPkkGmamsZFVLd; refusing to open ...")
P2 on-disk version after failed open = 2
P2 second open -> Some("wallet index is inconsistent: ... duplicate records ...")
```

The artifact is left migrated (version 2 on disk) and unreadable — the exact state §Data Migration Mechanism item 5 forbids ("leaving the artifact unmigrated and readable in its pre-migration form"), and it breaks the §Design Goals G3 "No live break".

**Smallest correct fix.** Validate the migrated index _before_ writing it: move the duplicate-DID check (and the ordering repair) ahead of the write-back, or re-run the duplicate check on `outcome.index` inside `migrate_index_to_v2` and return `WalletError::IndexCorrupt` (leaving the file at version 1) instead of writing. I.e. in `read_or_init_index`, run the `seen`/duplicate validation on the migrated index and `return Err(...)` **before** `write_index_atomically`.

### F-02 — MEDIUM — re-migrating an already-migrated index drops the recorded old-to-new mapping

**Code** (`crates/octo-wallet/src/index_migration.rs:85-107`, `:175-180`):

```rust
let mut old_to_new: BTreeMap<String, String> = BTreeMap::new();
...
for record in &index.records {
    let old = record.did.as_str().to_owned();
    match canonical_did_of_record(record) {
        Some(canonical) => {
            canonical_by_old.insert(old.clone(), canonical.clone());
            if *canonical != old {
                old_to_new.insert(old, canonical);
            }
        }
        None => uncanonicalizable.push(old),
    }
}
...
let migrated = WalletIndex {
    version: MIGRATED_WALLET_INDEX_VERSION,
    active_did,
    records,
    old_to_new: old_to_new.clone(),   // <-- the input index's old_to_new is never read
};
```

The function also never inspects `index.version`.

**RFC-0873 §Data Migration Mechanism**:

> A migration MUST be idempotent: running it twice produces the same state, and running it on already-migrated state is a no-op.

**TV-0873-7**:

> Migrating a version-1 index twice produces byte-identical output to migrating it once, and the migrated index contains no legacy form.

**Why they disagree.** On an already-migrated (version-2) index, every record's DID is already canonical, so `canonical == old` and the freshly built `old_to_new` is **empty**. The function then writes that empty map into the result, discarding the mapping the first migration recorded. The migrated-twice index is therefore _not_ byte-identical to the migrated-once index — the Rule F10 mapping (the thing that lets a legacy DID arriving after the switch still resolve to its identity, §Data Migration Mechanism item 4) is lost, and `WalletIndex::record` / `canonical_did_for` (`identity_store.rs:128-154`) stop resolving legacy spellings.

Measured:

```
P1 migrate(v1).old_to_new = {"did:octo:1111…": "did:octo:z7zr1DR5HiuUvX1X6QC81h9w7h43nXYQPkkGmamsZFVLd", …}
P1 migrate(v2).old_to_new = {}            <-- mapping dropped
P1 migrate-once bytes == migrate-twice bytes ? false
```

**Smallest correct fix.** Seed the map from the incoming index and merge: `let mut old_to_new = index.old_to_new.clone();` and insert only genuinely-moved DIDs into it (or, equivalently, return the input index unchanged when `index.version == MIGRATED_WALLET_INDEX_VERSION`). The unit test then compares the two serializations.

### F-03 — MEDIUM — a dangling `active_did` panics the migration instead of producing a typed error

**Code** (`crates/octo-wallet/src/index_migration.rs:142-146` and `:253-258`):

```rust
let active_did = index.active_did.as_ref().map(|did| {
    canonical_by_old
        .get(did.as_str())
        .map_or_else(|| did.clone(), |canonical| Did(canonical.clone()))
});
...
if let Some(active) = &self.active_did {
    assert!(
        is_canonical_identity_did(active.as_str()),
        "migrated index active DID {active} is not in the canonical identity form"
    );
}
```

**RFC-0873 §A6**:

> if index.active_did in map:
> index.active_did = map[index.active_did]

and §Implicit Assumptions Audit (aborting is the specified failure mode):

> A6 MUST abort rather than skip, so that a migrated index never carries a legacy spelling.

**Why they disagree.** A6 says the active pointer is rewritten _only_ when it is in the map. A version-1 index whose `active_did` names no record (a dangling pointer — `store.json` is explicitly operator-editable, see the comment at `identity_store.rs:437-441`) therefore keeps its legacy spelling, and the migration's own invariant assertion fires. The assertion is a `panic!`, not an error: it escapes `migrate_index_to_v2` → `read_or_init_index` → `WalletStore::open_at` → the CLI. The file is left at version 1 (nothing was written), but the operator gets a process panic instead of the typed `WalletError::IndexMigrationAborted` the rest of the migration uses.

Measured:

```
thread 'main' panicked at crates/octo-wallet/src/index_migration.rs:254:13:
migrated index active DID did:octo:2222…2222 is not in the canonical identity form
P4 PANIC during open
P4 on-disk version = 1
```

**Smallest correct fix.** Validate the active pointer before asserting: if `active_did` is not in `canonical_by_old`, return `Err(WalletError::IndexCorrupt { detail: … })` (a dangling active pointer is exactly what `IndexCorrupt` is for) or rewrite it through A2 (`legacy_hex_did_to_key` → re-mint). Replace the `assert!` with a returned error either way — a library must not panic on operator-editable input.

### F-04 — MEDIUM — the migration erases the DID/key mismatch, neutralizing `unlock`'s integrity check and re-pointing a DID at a different key

**Code** (`crates/octo-wallet/src/index_migration.rs:90-107`, rewrite from the key only):

```rust
let old = record.did.as_str().to_owned();
match canonical_did_of_record(record) {
    Some(canonical) => {
        canonical_by_old.insert(old.clone(), canonical.clone());
        if *canonical != old { old_to_new.insert(old, canonical); }
    }
```

**Code** (`crates/octo-wallet/src/identity_store.rs:1142-1147`, the check the migration removes):

```rust
if key.did() != record.did {
    return Err(WalletError::IndexCorrupt { … });
}
```

**Code** (`crates/octo-wallet/src/index_migration.rs:11-18`, the claim):

> The rewrite is `canonical_did_from_key(record.pubkey_bytes)`, not a re-parse of the record's stored DID. … Deriving from the key therefore cannot resurrect a DID that the record's own key contradicts.

**Why they disagree.** A version-1 record whose stored DID names key B while its `pubkey_bytes` is key A is silently re-minted to `canonical(A)`, and `old_to_new[did:octo:<hex(B)>] = canonical(A)`. Two consequences: (a) `unlock`'s "DID and public key disagree" check can no longer fire for any migrated record — it is dead code for every wallet that has been migrated, so the integrity check the module doc leans on does not exist after the migration; (b) the pre-migration DID that named key B now resolves, through the recorded mapping, to a record whose key is A — the identity is silently reassigned to a different key's owner. RFC-0873 A6 prescribes the rewrite from `pubkey_bytes` and is silent on the mismatch case, so this is a residual the RFC does not cover; but the module's own documentation presents the integrity check as a live guarantee, and that claim is false of the migrated artifact.

**Smallest correct fix.** Before rewriting, verify that the record's stored DID is the legacy hex form of its own `pubkey_bytes` (`legacy_hex_did_to_key(record.did) == Some(key)`); if it is not, abort the migration with `WalletError::IndexCorrupt` naming the record — which is the RFC §Data Migration Mechanism item-5 shape ("abort the whole migration on any row it cannot canonicalize").

### F-05 — LOW — the idempotence vector asserts the implementation, not the property

**Code** (`crates/octo-wallet/tests/tv_0873_wallet_index.rs:150-162`):

```rust
// And migrating the migrated index again is a no-op.
let outcome = octo_wallet::index_migration::migrate_index_to_v2(&index_after_first)
    .expect("migrate an already-migrated index");
assert_eq!(outcome.index.version, WALLET_INDEX_VERSION, …);
assert!(
    outcome.old_to_new.is_empty(),
    "an already-migrated index has nothing left to map: {:?}",
    outcome.old_to_new
);
```

**RFC-0873 TV-0873-7**:

> Migrating a version-1 index twice produces byte-identical output to migrating it once, and the migrated index contains no legacy form.

**Why they disagree.** The vector never compares the bytes of "migrate once" with the bytes of "migrate twice" — the property the RFC states. The "second open" half of the test only proves that a version-2 file is not rewritten on open (the gate short-circuits), which is a different property. The assertion `outcome.old_to_new.is_empty()` asserts the _current_ behaviour, which is exactly the defect in F-02: the correct behaviour is that the mapping is **preserved**, not emptied. As written, the test would fail once F-02 is fixed.

**Smallest correct fix.** Serialize `outcome.index` and the once-migrated index and assert byte equality; assert that `outcome.old_to_new` still contains the legacy→canonical entries.

### F-06 — LOW — the abort diagnostic omits the offending key width

**Code** (`crates/octo-wallet/src/index_migration.rs:109-119`):

```rust
return Err(WalletError::IndexMigrationAborted {
    detail: format!(
        "the wallet index holds {} record(s) whose public key is not 32 bytes, and \
         RFC-0873 defines no identity form for such a key: {}. The index is left at \
         version {} and nothing was written.",
        uncanonicalizable.len(),
        uncanonicalizable.join(", "),
        LEGACY_WALLET_INDEX_VERSION
    ),
});
```

**RFC-0873 §A6**:

> abort the migration, leaving the index at version 1 and reporting the offending record's DID and key width

**Why they disagree.** The offending record's DID is named; its key width is not (the message states the generic "not 32 bytes", never the record's actual width, e.g. 48). The operator is asked to replace the offending identity with a 32-byte key; the width is the datum that tells them which one is wrong.

**Smallest correct fix.** Carry the width alongside the DID in `uncanonicalizable` (e.g. `Vec<(String, usize)>`) and render `"<did> (48-byte key)"`.

### F-07 — LOW — the `# Errors` doc claims an error the code does not raise

**Code** (`crates/octo-wallet/src/index_migration.rs:78-83`):

```rust
/// # Errors
///
/// Returns [`WalletError::IndexMigrationAborted`] when a record's key is
/// not 32 bytes — RFC-0873 defines no identity form for such a key — or
/// when the index names a rotation event whose successor is not among the
/// records and so cannot be rewritten.
```

**RFC-0873 §A6**:

> for each record's rotation_history event:
> if event.successor_did in map:
> event.successor_did = map[event.successor_did]
> else:
> mark the event non-lookup-bearing # the successor is not in the record set

**Why they disagree.** The code implements A6 (the successor is marked non-lookup-bearing, `index_migration.rs:155-173`; verified by the repository's own test `a_rotation_event_whose_successor_is_not_a_record_is_not_lookup_bearing` and by my probe: `lookup_bearing = false`, spelling kept). The doc comment is the part that is wrong: it describes a second error condition that does not exist and would contradict A6 if an implementer took it literally.

**Smallest correct fix.** Delete the second clause from the `# Errors` paragraph.

### F-08 — LOW — `is_canonical_identity_did` cannot distinguish the signature form

**Code** (`crates/octo-wallet/src/index_migration.rs:222-229`):

```rust
pub fn is_canonical_identity_did(did: &str) -> bool {
    matches!(
        octo_ident::did_forms::parse_identity_did(did),
        Ok(wire) if wire.as_str() == did
    )
}
```

**RFC-0873 §A2 note**:

> The first branch accepts a Signature DID, because the two forms are indistinguishable from the bytes. … A Signature DID names the key and a canonical DID names a hash of the key, so the two never compare equal for the same key (Rule F8).

**Why they disagree.** `parse_identity_did` returns a signature-form DID unchanged, so `is_canonical_identity_did("did:octo:z<base58(pk)>")` is `true` for a signature-form DID — the function's doc ("Whether a DID string is already in the canonical identity form") and the assertion it backs ("migrated index record … is not in the canonical identity form") cannot detect one. In the migration's own output this is unreachable (record DIDs are derived from keys), but the helper is `pub` and is the wrong tool for the assertion it is used in.

**Smallest correct fix.** Rename it to `is_parseable_identity_did` (or add a doc note that a signature form is indistinguishable, per §A2's note), and — for the assertion — compare against `canonical_did_from_key(record.pubkey_bytes)` rather than a shape test.

### F-09 — LOW — the migrated file is stamped with a second version constant

**Code** (`crates/octo-wallet/src/index_migration.rs:56`, `:176`):

```rust
pub const MIGRATED_WALLET_INDEX_VERSION: u32 = 2;
...
version: MIGRATED_WALLET_INDEX_VERSION,
```

versus the gate (`crates/octo-wallet/src/identity_store.rs:47`, `:400-407`):

```rust
pub const WALLET_INDEX_VERSION: u32 = 2;
...
if index.version != WALLET_INDEX_VERSION
    && index.version != crate::index_migration::LEGACY_WALLET_INDEX_VERSION
{ return Err(WalletError::KeystoreVersion { … }); }
```

**Why they disagree (latent).** The two constants are equal today (2), so the gate accepts {1, 2} exactly as required. But the migration writes `MIGRATED_WALLET_INDEX_VERSION`, not `WALLET_INDEX_VERSION`: the next time `WALLET_INDEX_VERSION` is bumped to 3, the gate accepts {3, 1}, the migration stamps the file **2**, and the reader refuses the file the migration just wrote — a self-inflicted version gate failure. The RFC's §Lifecycle Requirements tie the transition to "wallet index v2".

**Smallest correct fix.** Use `crate::identity_store::WALLET_INDEX_VERSION` in the migrated index (or make `MIGRATED_WALLET_INDEX_VERSION` an alias of it), and add a `debug_assert_eq!` that the two agree.

### F-10 — LOW — stray whitespace in the write-failure diagnostic

**Code** (`crates/octo-wallet/src/identity_store.rs:426-430`):

```rust
"the version-1 wallet index was migrated in memory but could not be                          written back: {e}. The index on disk is still version 1 and will be                          migrated again on the next open."
```

The message contains runs of spaces inside a single-line string literal (an artefact of a wrapped literal that was not joined). It is operator-facing text.

**Smallest correct fix.** Re-wrap the string as a `concat!` of per-line literals (or a `format!` over several lines) without the padding.

### F-11 — LOW — missing negative cases in the new vector file

**RFC-0873 §Test Vectors / §A6** require the migration's failure and edge behaviour to be pinned. `crates/octo-wallet/tests/tv_0873_wallet_index.rs` covers the abort (wrong key width), an unknown version, an orphan successor, the mapping, and the legacy-DID select/bind. It does **not** cover:

- an **empty** version-1 index (zero records, `active_did: null`) — the migration's `records.sort_by` / `active_did` paths with nothing to sort;
- a version-1 record whose **stored DID does not match its `pubkey_bytes`** (the F-04 case);
- a version-1 index whose `active_did` is **dangling** (the F-03 panic);
- a version-1 index whose **records collide** on the canonical DID (the F-01 write-before-validate path);
- a **version-2 file that lacks the `old_to_new` field** — the serde default is present (`identity_store.rs:100-101`, `#[serde(default)]`), but nothing pins that a v2 file written by another producer still parses.

**Smallest correct fix.** Add the five cases as vectors; each of the first four currently fails (F-01, F-03, F-04) or passes for the wrong reason (F-02).

## 3. Verified clean

Each item below was re-read in the code and, where behavioural, exercised.

1. **The version gate is exactly "accept 1 and 2, refuse anything else."** `crates/octo-wallet/src/identity_store.rs:400-407` compares against `WALLET_INDEX_VERSION` (2) and `LEGACY_WALLET_INDEX_VERSION` (1) only; any other value returns `WalletError::KeystoreVersion { expected, got }`. The repository test `an_unknown_version_is_still_refused` (`tests/tv_0873_wallet_index.rs:366-381`) pins it for version 99.
2. **A6 rewrites exactly the three fields it must.** Record `did` (`index_migration.rs:122-130`), the active pointer (`:142-146`), and each rotation event's `successor_did` (`:155-173`). The rotation event's successor is rewritten **through the same map** as the records, per A6.
3. **A successor that is not among the records is marked non-lookup-bearing and keeps its spelling** — `index_migration.rs:163-168` (`event.lookup_bearing = false`), confirmed by my probe (`lookup_bearing = false`, spelling `did:octo:9999…` kept) and by `tests/tv_0873_wallet_index.rs:257-279`.
4. **Records are re-sorted by the new DID** — `index_migration.rs:136` (`records.sort_by(|a, b| a.did.as_str().cmp(b.did.as_str()))`), and `read_or_init_index` re-sorts on every open (`identity_store.rs:476-478`).
5. **The abort for a non-32-byte key is atomic and leaves the file at version 1.** The abort is decided in memory (`:109-120`) and returns before any write; `read_or_init_index` writes only on success (`identity_store.rs:416-431`). The repository test `a_record_whose_key_is_not_32_bytes_aborts_the_migration` (`tests/tv_0873_wallet_index.rs:306-339`) asserts the file bytes are unchanged and the version is still 1.
6. **`old_to_new` records only DIDs that actually moved** — `index_migration.rs:101-103` inserts only when `canonical != old`, so the map holds no identity entries and cannot make "is this DID known?" ambiguous. The repository test `the_old_to_new_mapping_is_recorded_in_the_index_file` pins the two legacy→canonical entries.
7. **The lookup and select paths resolve through the mapping, and `select` writes the canonical DID.** `WalletIndex::record` (`identity_store.rs:128-138`) falls back to `old_to_new`; `canonical_did_for` (`:145-154`) resolves the same way; `WalletStore::select` (`:712-716`, `:753`) resolves through `canonical_did_for` and sets `self.index.active_did = Some(resolved)` — the canonical spelling. Covered by `a_legacy_did_still_selects_the_identity_it_names` and `tv_0873_06_a_legacy_did_in_the_index_still_binds`.
8. **`IdentityKey::did()` and `<IdentityKey as CapabilitySigner>::did()` return the same string.** `crates/octo-wallet/src/identity.rs:736-743` (canonical for a 32-byte key) and `:1159-1161` (`fn did(&self) -> String { IdentityKey::did(self).0 }`) — the trait method is an **override**, not the default, and delegates to the single implementation, so the two cannot drift.
9. **The legacy hex fallback for a non-32-byte key does not contradict §A1.1.** `identity.rs:739-742` returns `did:octo:<hex>` (the form the wallet "already reports today"), matching A1.1's "returns the retired hex form the signer already reports today, and the caller MUST treat that value as unverified (Rule F8)". The trait default in `crates/octo-cap-macaroon/src/signer.rs:112-120` makes the same A1.1 fallback. The two accessors still agree (F6.1 holds for both widths).
10. **No other producer in the wallet still emits the retired bare-hex form.** A grep for `did:octo:` across `crates/octo-wallet/src` shows only `identity.rs:741` (the A1.1 fallback) plus unrelated placeholder/test strings (`did:octo:r1`, `did:octo:placeholder`, `did:octo:pending`); the CLI's dev signer derives the canonical DID (`crates/octo-cli/src/commands/identity.rs`, `active_signer_for_did`), and `octo_cap_macaroon::signer::did_from_pubkey`/`pubkey_from_did` are gone as RFC-0873 §A1's vocabulary requires.
11. **`old_to_new` is backward-compatible and `lookup_bearing` uses a serde default.** `identity_store.rs:100-101` (`#[serde(default)] pub old_to_new: BTreeMap<String, String>`) and `identity_record.rs:218-228` (`#[serde(default = "default_lookup_bearing")] pub lookup_bearing: bool`, defaulting to `true` for pre-existing events). The repository test `a_rotation_event_without_the_flag_parses_as_lookup_bearing` pins the latter.
12. **The version-2 file round-trips through serde.** The migrated index is produced by `serde_json::to_vec` in `write_index_atomically` (`identity_store.rs:1849`) and re-read by `serde_json::from_slice` in `read_or_init_index` (`:390`); the repository's own vectors read the written file back and compare bytes.
13. **The migrated index carries no legacy spelling in a lookup-bearing position** — asserted by `index_migration.rs:187` / `:245-259` over the records and the active pointer (with the F-03 and F-08 caveats above).

## 4. Commands run and their exact results

| command                                                                                                                                                                                                                                                         | result                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `git -C /home/mmacedoeu/_w/ai/cipherocto show --stat 591bd041`                                                                                                                                                                                                  | 21 files changed, 1932 insertions(+), 114 deletions(-); the file list in the briefing is a subset (the commit also touches `octo-cap-macaroon/src/holder_persist.rs`, `octo-governance*`, `octo-wallet/src/agent*.rs`, `agent_id.rs`, `cli_fns.rs`, `lib.rs`, `missions/`, `rfcs/`, `scripts/`).                                                                                                                                                     |
| `cargo test -p octo-wallet`                                                                                                                                                                                                                                     | **All green.** `unittests src/lib.rs`: `test result: ok. 354 passed; 0 failed; 1 ignored`. Every integration binary: `test result: ok` (e.g. 3, 3, 5, 6, 1, 8, 4, 6, 13, 13, 3, 6, 5, 23, 8, 13, 8, 18 passed; 0 failed). Doc-tests: `0 passed; 0 failed; 1 ignored`. No failures, no panics, no `FAILED` lines.                                                                                                                                     |
| `grep` over `crates/octo-wallet/src`, `crates/octo-cap-macaroon/src`, `crates/octo-cli/src`, `crates/octo-ident/src` for `did:octo:`, `hex::encode`, `impl.*CapabilitySigner for`, `fn did(&self)`, `is_canonical_identity_did`, `old_to_new`, `lookup_bearing` | As cited in §3 and §2 (F-06…F-11, items 6, 9, 10).                                                                                                                                                                                                                                                                                                                                                                                                   |
| throwaway probe program in `/tmp/probe` (a `Cargo.toml` with `octo-wallet`/`octo-ident` as path dependencies), **outside** the repository; the repository was not modified and the probe has been deleted                                                       | P1: `migrate(v2).old_to_new = {}` and `migrate-once bytes == migrate-twice bytes ? false` (F-02). P2: duplicate-DID version-1 index → first open `Err(IndexCorrupt)`, on-disk version `2`, second open `Err(IndexCorrupt)` (F-01). P3: orphan successor → `lookup_bearing = false`, spelling kept (verified clean #3). P4: dangling `active_did` → `panicked at crates/octo-wallet/src/index_migration.rs:254:13`, on-disk version stays `1` (F-03). |
| `git show 591bd041 -- crates/octo-wallet/src/{identity.rs,identity_record.rs,error.rs,cli_fns.rs}`                                                                                                                                                              | Diff review for the F6.1 override, the `lookup_bearing` field, the `IndexMigrationAborted` variant, and the `agent_id` extraction. No further findings.                                                                                                                                                                                                                                                                                              |

No file in `/home/mmacedoeu/_w/ai/cipherocto` was created, modified or deleted; no formatter was run; `scripts/validate_cites.sh` was not run.

## Summary

The highest-severity finding is **F-01 (HIGH)**: `WalletStore`'s reader writes the RFC-0873 A6 migration output to `store.json` **before** it runs the reader's own structural validation, so a version-1 index whose two records re-mint to the same canonical DID (two records sharing a public key, or a hand-edited `store.json` — a file the code itself documents as operator-editable) is overwritten as version 2 and _then_ refused by the duplicate-record check; the pre-migration artifact is destroyed and the wallet can never be opened again, in direct violation of RFC-0873 §Data Migration Mechanism item 5 ("abort the whole migration on any row it cannot canonicalize, leaving the artifact unmigrated and readable in its pre-migration form") and of the RFC's "no live break" goal — the fix is to validate the migrated index before `write_index_atomically`, or to run the duplicate check inside `migrate_index_to_v2` and abort with `IndexCorrupt` instead of writing. Three MEDIUM findings sit alongside it: re-migrating an already-migrated index silently drops the recorded Rule F10 `old_to_new` mapping (so TV-0873-7's byte-identity property is false and legacy DIDs stop resolving), a version-1 index with a dangling `active_did` panics inside the migration's `assert!` instead of returning a typed error, and the migration erases a stored DID/key mismatch, which retires `unlock`'s "DID and public key disagree" integrity check and lets `old_to_new` point a pre-migration DID at a different key's identity.
