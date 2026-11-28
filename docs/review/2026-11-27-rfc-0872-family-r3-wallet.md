# Adversarial review — round 3 — RFC-0872/0876 family: the wallet

Scope: `crates/octo-wallet/src/{index_migration.rs,identity_store.rs,agent_persist.rs,agent.rs}`,
`crates/octo-wallet/tests/{tv_0873_wallet_index.rs,tv_0873_registries.rs}` as produced by
`git show 558ebe00 26dab90a` (branch `next`). Read-only review; no repository file was modified.

Oracle: `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` (v1.9) — §A1.1, §A2, §A6,
Rules F1, F2, F3, F8, F10, F11, §Data Migration Mechanism items 1–6, §Test Vectors TV-0873-1..9,
plus RFC-0010 for the canonical DID derivation.

---

## 1. Findings table

| id   | severity | file:line                                                                                                   | RFC section                                                  | one-line statement                                                                                                                                                                                                                                                                                       |
| ---- | -------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| W-1  | MEDIUM   | `crates/octo-wallet/src/agent_persist.rs:214-215`                                                           | inventory row, agent registry (RFC-0873 line 392); Rule F1   | The rewrite overwrites the **manifest's** holder DID for entries the migration left untouched, so a canonical/scoped manifest holder DID can be replaced by a retired hex spelling and the agent id moves for an entry that was not rewritten.                                                           |
| W-2  | MEDIUM   | `crates/octo-wallet/src/identity_store.rs:481-485`                                                          | Rule F3; Rule F1; TV-0873-7                                  | The read path never applies the canonical-form predicate, so a **version-2** index that still carries a retired hex DID in a lookup-bearing record is served silently (the migration path refuses to write such an index).                                                                               |
| W-3  | MEDIUM   | `crates/octo-wallet/src/agent.rs:105-110`, `160-173`                                                        | RFC-0873 §Data Migration Mechanism item 5                    | The registry write-back failure is **swallowed** by `registry()`'s `Err(_)` arm: the migrated registry is discarded and `octo agent list` reports zero agents, contradicting the comment that says the failure "is reported, not swallowed".                                                             |
| W-4  | MEDIUM   | `crates/octo-wallet/src/agent_persist.rs:200-208`; `crates/octo-wallet/tests/tv_0873_registries.rs:177-187` | Rule F10; RFC-0002 §Agent Manifest                           | The claim that the migrated id "is the id the register path derives for the same agent" is false: the manifest digest covers `signature_hex`, which the rewrite leaves stale, so the id is not reproducible by the register path (and the test asserting it is tautological).                            |
| W-5  | MEDIUM   | `crates/octo-wallet/src/agent_persist.rs:210-215`                                                           | RFC-0002 §Agent Manifest (signature over the canonical JSON) | The rewrite leaves a manifest whose `signature_hex` no longer signs the bytes on disk — the stored artifact now violates the invariant its own type documents; the disclosure is only in an internal comment.                                                                                            |
| W-6  | MEDIUM   | `crates/octo-wallet/src/index_migration.rs:147-178`, `337-347`                                              | §A6; §Data Migration Mechanism item 5                        | The contradiction check and the dangling-active-pointer check abort the whole migration in cases A6 completes (A6's only abort is the non-32-byte key), and the abort makes `WalletStore::open` fail — the artifact stays on disk but is no longer _readable in its pre-migration form_.                 |
| W-7  | LOW      | `crates/octo-wallet/src/agent_persist.rs:140-152`                                                           | — (hygiene)                                                  | A doc-comment block was spliced into the middle of another: the public `migrate_registry_to_canonical` now carries the one-line fragment `/// over a migrated registry changes nothing.` as its documentation, and the substantive RFC-0873 doc is attached to the private `hex_of`.                     |
| W-8  | LOW      | `crates/octo-wallet/src/identity_store.rs:236-238`; `crates/octo-wallet/tests/tv_0873_registries.rs:13-16`  | — (doc claim)                                                | Both still say the agent registry's rewrite uses the index's `old_to_new` mapping as its key source; the code uses `canonical_did_by_key()` (key-hex → canonical DID), which is a different thing.                                                                                                       |
| W-9  | LOW      | `crates/octo-wallet/src/identity_store.rs:463-467`                                                          | — (doc claim)                                                | "A failure to write is not fatal" — the code returns `Err` and the whole wallet open fails.                                                                                                                                                                                                              |
| W-10 | LOW      | `crates/octo-wallet/src/agent_persist.rs:135-138`; `crates/octo-wallet/src/agent.rs:145-148`                | — (doc claim)                                                | "the determinism placeholder the agent path writes" — no such writer exists in the tree; the value appears only in test fixtures (`crates/octo-wallet/src/agent.rs:1117`, `tests/tv_0873_registries.rs:195`).                                                                                            |
| W-11 | LOW      | `crates/octo-wallet/tests/tv_0873_registries.rs:190-245`                                                    | TV-0873-1..9                                                 | Vector gaps on the agent registry: no case for a scoped DID, none for an already-canonical holder DID, none for a signature-form holder DID; the wallet-index vectors assert "canonical" with a `did:octo:z` prefix, which the signature form also satisfies (`tests/tv_0873_wallet_index.rs:184, 371`). |
| W-12 | LOW      | `crates/octo-wallet/src/index_migration.rs:111-119`; `crates/octo-wallet/src/identity_store.rs:92-96`       | Rule F10; §Data Migration Mechanism item 4                   | The carried-forward map is never re-validated against the current record set, so it can name a DID the index no longer holds; the doc claim that the mapping "names an identity the wallet already knows" is then false (the lookup correctly returns `IdentityNotFound`).                               |

No HIGH finding survived verification.

---

## 2. Findings in full

### W-1 — the manifest rewrite mutates entries the migration left untouched (MEDIUM)

RFC-0873, §The stored DID inventory, agent-registry row (line 392):

> rewrite `holder_did` on load when it is a legacy hex form of a key known to the wallet's
> identity index (the rewrite's key source); the manifest digest and the record's `agent_id`
> are recomputed, and the old-to-new `agent_id` mapping is recorded (Rule F10); **a value that
> is not a DID form is left untouched**

Rule F1 (line 556): "A field whose meaning is 'which identity' carries the **canonical DID**.
No other form may appear in such a field."

Code — `crates/octo-wallet/src/agent_persist.rs:177-222`:

```rust
        let canonical = if let Some(key) =
            octo_ident::did_forms::legacy_hex_did_to_key(&record.holder_did)
        {
            let key_hex = hex_of(&key);
            if let Some(canonical) = key_source.get(&key_hex) {
                canonical.clone()
            } else {
                // The key is not one the index knows — left untouched,
                // and reported.
                untouched_holder_dids.push(record.holder_did.clone());
                record.holder_did.clone()
            }
        } else {
            ...
            if octo_ident::did_forms::parse_identity_did(&record.holder_did).is_err() {
                untouched_holder_dids.push(record.holder_did.clone());
            }
            record.holder_did.clone()
        };
        ...
        let mut manifest = record.manifest.clone();
        manifest.holder_did.clone_from(&canonical);      // <-- unconditional
        let new_agent_id = crate::agent_id::agent_id_for(&manifest, &canonical);
```

`canonical` is the **record's** holder DID. `manifest.holder_did` is overwritten with it
_unconditionally_, including for entries the migration deliberately left untouched. The record's
holder DID and the manifest's holder DID are two independent fields
(`crates/octo-wallet/src/cli_fns.rs:129-138`: `manifest: manifest.clone(), holder_did:
active_did.clone()`), and nothing enforces that they are equal — the CLI register path
(`crates/octo-cli/src/commands/agent.rs:567-583`) parses the operator's manifest file and passes
it to `register_agent` without checking `manifest.holder_did == active_did`, even though
`AgentManifest::holder_did` is documented as "Must equal the `active_did` passed to
`register_agent`" (`crates/octo-wallet/src/agent.rs:300-302`).

Consequences when the two differ and the record's holder DID is _not_ rewritten (a legacy hex
spelling of a key the index does not know, or a scoped/non-DID value):

- the manifest's holder DID — which may be the **canonical** DID — is replaced by a retired hex
  spelling or by a non-identity value: the migration _creates_ a Rule F1 violation in stored
  state that was not there before;
- the manifest digest changes and the `agent_id` moves, so an entry the RFC says was "left
  untouched" is re-keyed. Rule F10 (line 615) requires the content address to move "when the
  form changes" — here the form did not change.

The same overwrite is what makes the _rewritten_ case work (the manifest must carry the canonical
DID so the digest is a digest of the canonical spelling), so the fix is not to drop it but to
scope it: rewrite `manifest.holder_did` **only when the record's holder DID was actually
rewritten**, and leave the manifest (and therefore the digest and the id) byte-identical for
every untouched entry.

### W-2 — the reader does not apply the canonical-form predicate (MEDIUM)

RFC-0873, Rule F3 (line 562):

> No producer emits a legacy hex DID. A boundary MAY accept one as input only while the
> artifact it belongs to has not yet been migrated; **after that artifact's migration ships, the
> boundary MUST reject it with a diagnostic that names the retired form** and points at the
> canonical form.

TV-0873-7 (line 1010): "Migrating a version-1 index twice produces byte-identical output to
migrating it once, **and the migrated index contains no legacy form**."

Code — `crates/octo-wallet/src/identity_store.rs:448-486`:

```rust
        let mut index = if index.version == crate::index_migration::LEGACY_WALLET_INDEX_VERSION
        {
            let mut outcome = crate::index_migration::migrate_index_to_v2(&index)?;
            Self::validate_index_structure(&mut outcome.index)?;      // 462
            if let Err(e) = write_index_atomically(root, &outcome.index) { ... }
            outcome.index
        } else {
            index                                                       // 481-483
        };

        Self::validate_index_structure(&mut index)?;                   // 485
```

`validate_index_structure` (identity_store.rs:489-509) rejects duplicate DIDs and re-sorts — it
does **not** look at the DID _form_. The canonical-form predicate
(`WalletIndex::check_no_lookup_bearing_legacy_spelling`, `index_migration.rs:322-349`) is called
from exactly one place: the migration (`index_migration.rs:251`). A `grep` over the tree shows no
other call site.

So the two paths apply different predicates: the **write** path refuses to produce an index with
a retired spelling in a lookup-bearing position, while the **read** path accepts such an index
silently. `store.json` is explicitly treated as untrusted input by the same file
("store.json is not a trusted input. It is operator-editable by documented instruction",
identity_store.rs:492-496) — and it is validated for duplicates but not for DID form. A
hand-edited (or partially written) version-2 index carrying a legacy hex DID is therefore served
to callers, and the wallet then answers questions about an identity field that holds a retired
spelling — the exact state Rule F3 and Rule F1 forbid after the migration ships.

Smallest fix: call the same predicate on the read path (or fold it into
`validate_index_structure`), so a version-2 index with a retired spelling in a lookup-bearing
position is refused with a diagnostic naming the retired form, exactly as the version-1 path is
migrated.

### W-3 — the registry write-back failure is swallowed and empties the registry (MEDIUM)

RFC-0873 §Data Migration Mechanism item 5 (line 647):

> abort the whole migration on any row it cannot canonicalize, leaving the artifact unmigrated
> and readable in its pre-migration form.

Code — `crates/octo-wallet/src/agent.rs:156-173`:

```rust
    // A write failure is **reported**, not swallowed, for the same
    // reason the wallet index's write failure is reported: ...
    agent_persist::save(&root, &persisted).map_err(|e| {
        WalletError::AgentPersist(format!(
            "hydrate_from_disk: the registry was migrated in memory but could not be written \
             back: {e}. ..."))
    })?;
```

and `crates/octo-wallet/src/agent.rs:96-113`:

```rust
pub(crate) fn registry() -> &'static Mutex<AgentRegistryState> {
    AGENT_REGISTRY.get_or_init(|| {
        match hydrate_from_disk() {
            Ok(hydrated) => Mutex::new(AgentRegistryState { ... }),
            Err(_) => Mutex::new(AgentRegistryState {
                records: BTreeMap::new(),          // <-- the registry is emptied
                wallet_root: None,
                old_to_new_agent_id: BTreeMap::new(),
                untouched_holder_dids: Vec::new(),
            }),
        }
    })
}
```

The error is **dropped**: `Err(_)` discards the `WalletError` that `hydrate_from_disk` built, so
the failure is not reported to the operator anywhere, and the in-memory registry is replaced by an
empty map. `octo agent list` (`crates/octo-cli/src/commands/agent.rs:775-786`) then prints
`count: 0` with no diagnostic — a false report: the operator's wallet file holds N agents and the
CLI says there are none, and the untouched-holder-DID report is empty as well.

The previous round deliberately changed this behaviour ("the in-memory registry is already
canonical" is gone from the code), so the round-2 fix intended the failure to be visible; the
`Err(_)` arm defeats it. Smallest fix: keep the error (store it in the state or return it to the
caller) and either serve the migrated in-memory records anyway (as the agent path does for a
persistence failure, `cli_fns.rs:139-148`) or make the CLI report the failure.

### W-4 — the migrated id is not the id the register path derives (MEDIUM)

Code — `crates/octo-wallet/src/agent_persist.rs:200-208`:

```rust
        // The manifest carries the holder DID too, and the manifest's
        // **digest** is computed over the manifest's canonical JSON, which
        // contains that field. ... the manifest's holder DID is rewritten as well,
        // and the id is derived over the rewritten manifest — otherwise the
        // digest would still be a digest of the retired spelling, and the
        // id would not be the id the register path derives for the same
        // agent once its manifest carries the canonical holder DID.
```

The same claim is the test's stated property,
`crates/octo-wallet/tests/tv_0873_registries.rs:177-187`:

```rust
    // And the migrated id is the id the **register path** derives for the
    // same agent once its manifest carries the canonical holder DID. Two
    // ids for one agent would split the record.
    let register_path_id = derive_agent_id(
        &record.manifest.digest_hex(),      // <-- the MIGRATED manifest's digest
        &canonical_did(&KEY_A),
    );
    assert_eq!(new_agent_id, register_path_id, ...);
```

The assertion is tautological: `record.manifest` _is_ the manifest the migration produced, and
`new_agent_id` was computed as `agent_id_for(&manifest, &canonical)` — the same two inputs
(`crates/octo-wallet/src/agent_id.rs:41-49`). It re-asserts the implementation, not the property.

The property is false in production. The manifest digest is a BLAKE3 over the **whole** manifest
(`crates/octo-wallet/src/agent.rs:333-342`, serialising every field including `signature_hex`,
`crates/octo-wallet/src/agent.rs:294-313`), and the register path derives the id from the
**operator's** manifest as submitted (`crates/octo-cli/src/commands/agent.rs:567-583` →
`crates/octo-wallet/src/cli_fns.rs:119-120`). For the register path to reproduce the migrated
id, the operator's manifest would have to hash to the same bytes as the migrated manifest, i.e.
carry the canonical holder DID **and** a byte-identical `signature_hex`. The holder signature
covers the canonical JSON of the manifest (`crates/octo-wallet/src/agent.rs:288-289`), so
changing the holder DID changes the signature, hence the digest, hence the id. The two ids
therefore differ for every manifest that carries a real signature — and re-registering an
already-migrated agent then succeeds instead of hitting
`WalletError::AgentAlreadyExists` (`cli_fns.rs:125-127`), leaving the registry with two records
for one agent. (The vector only passes because its fixture uses `signature_hex: String::new()`,
`tests/tv_0873_registries.rs:52`.)

Smallest fix: either exclude `signature_hex` from the manifest digest (a protocol change beyond
this RFC's scope, so it needs a decision), or state the truth — the migrated id is the id derived
over the _rewritten_ manifest, it is deliberately not the register path's id, and the register
path must be taught to look the agent up by holder DID (or by the recorded old→new mapping) so a
re-registration is detected as a duplicate.

### W-5 — the rewrite leaves a manifest whose signature does not sign the bytes on disk (MEDIUM)

`crates/octo-wallet/src/agent.rs:286-293`:

> `signature_hex` is the holder's Ed25519 signature over the canonical JSON form of the remaining
> fields (RFC-0002 §Agent Manifest wire contract). The 6-step validation pipeline (RFC-0002
> §Capability Validation) verifies this signature at step 1; Phase 1 accepts the field
> structurally and defers signature verification to the macaroon substrate.

`crates/octo-wallet/src/agent_persist.rs:210-215`:

```rust
        // The manifest's `signature_hex` was made over the manifest as it
        // was authored, so after this rewrite it no longer signs the bytes
        // on disk. That is a consequence of the RFC's own instruction, not
        // a choice: the holder re-signs the manifest when it re-registers.
        let mut manifest = record.manifest.clone();
        manifest.holder_did.clone_from(&canonical);
```

So the stored artifact now violates the invariant its own type documents: the signature is over
a manifest that no longer exists. The RFC's inventory row mandates only that "the manifest digest
and the record's `agent_id` are recomputed" — it does not authorise breaking the signature. The
consequence is disclosed only in an internal comment on the migration; nothing a caller can see
(the manifest, the CLI output, the registry file) says the stored signature is stale, and the
next reader that implements the RFC-0002 step-1 verification will fail every migrated entry.

Verified: there is **no** verification path in the tree today — `grep -rn "signature_hex" --include=*.rs crates/`
matches only `crates/octo-cli/src/commands/agent.rs:1946` (a parse error message) and
`crates/octo-wallet/src/agent_persist.rs` — so nothing fails at runtime yet; the defect is
latent but the stored state is already wrong.

Smallest fix: re-sign is impossible (the holder's key is not available), so the honest options
are (a) mark the manifest as re-sign-required in the persisted shape (a field the registry and
the CLI can surface), or (b) obtain RFC's blessing to store an unsigned/legacy manifest and to
reject it at the step-1 verifier, with the diagnostic naming the retired holder DID.

### W-6 — two abort conditions that A6 does not have (MEDIUM)

RFC-0873 §A6 (lines 521-545) — the wallet index migration — has exactly **one** abort:

```
            key = record.pubkey_bytes -> Option<[u8; 32]>
            if key is None:
                abort the migration, leaving the index at version 1 and
                reporting the offending record's DID and key width
```

and it leaves a pointer it cannot rewrite alone:

```
        if index.active_did in map:
            index.active_did = map[index.active_did]
```

§Data Migration Mechanism item 5 (line 647): "abort the whole migration on any row **it cannot
canonicalize**, leaving the artifact unmigrated **and readable in its pre-migration form**."

Code — `crates/octo-wallet/src/index_migration.rs:147-178` adds a second abort (a record whose
stored DID contradicts its own key), and `index_migration.rs:337-347` adds a third (an active
pointer that is not canonical). The second one contradicts the code's own comment a few lines
above it (`index_migration.rs:197-200`):

```rust
    // The active pointer names a record, so it is rewritten through the
    // same map. A pointer that names no record is left alone: it is
    // already dangling, and inventing a target for it would be a second
    // change smuggled into a migration.
```

— and then the check refuses the whole migration for exactly that dangling pointer, if the
pointer's spelling is retired. The vector asserts this behaviour
(`tests/tv_0873_wallet_index.rs:231-258`), so it is deliberate, not accidental.

Two problems with it:

1. **Deviation from the published algorithm.** A record whose DID names a different key _is_
   canonicalizable under A6 (the DID is re-derived from `pubkey_bytes`), and a dangling active
   pointer is explicitly left alone by A6. The code aborts in both cases. The RFC's inventory row
   for the wallet identity index says only "version bump, rewrite each record's DID from its own
   `pubkey_bytes` (A6)" — no refusal.
2. **The artifact stops being readable in its pre-migration form.** On abort, `read_or_init_index`
   returns `Err` (`identity_store.rs:126-135`, `170-178`), so `WalletStore::open`/`open_at`
   fails: the wallet cannot be opened at all, and every command that needs it fails. The file on
   disk is intact and hand-editable, but "readable in its pre-migration form" (item 5) is not
   satisfied by the artifact's own reader — a wallet that used to open now does not.

Note that the RFC's item 5 can be read to support an abort for a row that cannot be canonicalized,
and a self-contradictory record arguably cannot be; the finding is therefore reported at MEDIUM,
not HIGH, and the strongest part of it is the internal contradiction between the comment at
`index_migration.rs:197-200` and the check at `index_migration.rs:337-347`.

Smallest fix: on a migration abort, keep serving the version-1 index as it was found (the
migration is in-memory until it succeeds) and surface the diagnostic, instead of failing the
open — or, at minimum, align the abort set with A6's single condition and document the deviation
in the RFC.

### W-7 — spliced doc comment on the public migration function (LOW)

`crates/octo-wallet/src/agent_persist.rs:125-153` reads, in order: a long RFC-0873 doc block
(125-138), a second doc block (140-141), then `fn hex_of` (143) with the one-line doc
"The lowercase hex of a key — how the identity index names it." (142), then the stray fragment

```rust
/// over a migrated registry changes nothing.
pub fn migrate_registry_to_canonical(
```

The Rust parser attaches consecutive `///` blocks to the next item, so the public function's
documentation is the sentence fragment _"over a migrated registry changes nothing."_ and the
substantive RFC-0873 documentation (including the "The migration is idempotent" paragraph) is
attached to the private helper `hex_of`. Fix: move the `hex_of` helper (and its doc) out of the
middle of the doc block, and restore `/// **The migration is idempotent.** …` above the public
function.

### W-8 — stale "key source" documentation (LOW)

`crates/octo-wallet/src/identity_store.rs:236-238`:

> The index's `old_to_new` mapping (RFC-0873 A6) is what the agent registry's rewrite uses as
> its key source, so the registry migration needs the index and not only a DID lookup.

and `crates/octo-wallet/tests/tv_0873_registries.rs:13-16`:

> The agent registry's rewrite uses the wallet's identity index — the `old_to_new` mapping the
> index migration (A6) recorded.

The rewrite's key source is `WalletStore::canonical_did_by_key()`
(`identity_store.rs:244-276`) — a map from **key hex** to canonical DID, not the `old_to_new`
mapping. The distinction is the point of the round-2 fix (both retired spellings of one key must
land on the same canonical DID), so the stale sentence actively misdescribes the change.

### W-9 — "a failure to write is not fatal" is false of the code (LOW)

`crates/octo-wallet/src/identity_store.rs:463-467`:

> The migrated index is written back so the next open reads version 2 and the migration is not
> repeated. A failure to write is not fatal: the migration is deterministic, so the next open
> migrates again and lands on the same index. The in-memory index is already correct either way.

The code right below returns `Err` (`identity_store.rs:468-479`), so the open **does** fail; the
in-memory index is discarded with it. Same class of stale comment as W-3, on the wallet side.

### W-10 — "the determinism placeholder the agent path writes" (LOW)

`crates/octo-wallet/src/agent_persist.rs:135-138` and `crates/octo-wallet/src/agent.rs:145-148`
both attribute `did:octo:determinism-<uuid>` to "the agent path". `grep -rn "determinism-" --include=*.rs crates/`
matches only `crates/octo-ident/src/did_forms.rs:341,346` (tests) and
`crates/octo-wallet/src/agent.rs:1117` / `crates/octo-wallet/tests/tv_0873_registries.rs:195`
(test fixtures). No production path writes it.

### W-11 — vector gaps (LOW)

In `crates/octo-wallet/tests/tv_0873_registries.rs` the agent-registry section covers: a legacy
hex of a known key (97-131), the manifest rewrite (143-188), a non-DID-form value (193-219), a
legacy hex of an unknown key (224-245), the id mapping (250-271), the other retired spelling
(281-302) and idempotence (305-338). Missing: a **scoped DID** holder (`did:octo:peer:alice`) —
the code path exists (`agent_persist.rs:195-197`) and is only tested for the _macaroon_ holder
registry (`tests/tv_0873_registries.rs:382-414`); an **already-canonical** holder DID (must be
untouched _and_ not reported); a **signature-form** holder DID (left untouched, and — see the
note below — not reported). Also, the wallet-index vectors' "canonical" assertion is a prefix
test (`tests/tv_0873_wallet_index.rs:184`, `:371`): `did:octo:z` is the prefix of the signature
form too, so the assertion is weaker than the property; the accompanying
`canonical_did(&key)` equality at `:381-385` is the strong one and is what actually pins the
property.

Note on the signature form: the code cannot distinguish a signature-form DID from a canonical one
(`octo_ident::did_forms::parse_identity_did` returns it unchanged — RFC-0873 A2 note, line 460),
so _not_ reporting it in `untouched_holder_dids` is defensible under Rule F8 and I did not raise
it as a finding; it is listed here only as a documented gap in the CLI's stated criterion
("…or it is not an identity form", `crates/octo-cli/src/commands/agent.rs:778-780`).

### W-12 — the carried-forward map is not re-validated against the record set (LOW)

RFC-0873 Rule F10 (line 615) and §Data Migration Mechanism item 4 (line 641) require the
old-to-new mapping to be recorded. The code carries it forward
(`index_migration.rs:101`, `agent_persist.rs:166`) so that a second migration is idempotent —
correct, and covered by `tests/tv_0873_wallet_index.rs:158-179` and
`tests/tv_0873_registries.rs:305-338`. What is not checked: a carried-forward entry may name a
DID the index no longer holds (e.g. an operator removed the record from the operator-editable
`store.json`, keeping the map). The lookup path handles it correctly —
`WalletIndex::record` returns `IdentityNotFound` (`identity_store.rs:128-138`) rather than a
wrong record — so this is a documentation defect only: `identity_store.rs:92-96` says the mapping
"is what lets the wallet recognize such a DID as an identity it already knows", which is not true
of a stale entry.

---

## 3. Verified clean (checked, and these hold)

**Write-after-validate ordering.**

- `Self::validate_index_structure(&mut outcome.index)?` runs at `identity_store.rs:462`,
  _before_ `write_index_atomically(root, &outcome.index)` at `:468` — the migrated index is
  validated before it is written, and the write-failure path returns before the file is
  replaced.
- No path can write a version-2 index the reader would refuse: the only writer of a v2 index is
  this migration, and it is validated by `validate_index_structure` (duplicate-DID rejection +
  re-sort, `identity_store.rs:489-509`) _and_ by `check_no_lookup_bearing_legacy_spelling`
  (`index_migration.rs:251`, `322-349`), while the reader applies `validate_index_structure`
  (`:485`). The reader's predicate is a **subset** of the writer's — the writer is strictly
  stricter (see W-2 for the one asymmetry that matters).
- The write is atomic: `write_index_atomically` (`identity_store.rs:1897-1931`) serialises into
  `store.json.tmp` via `fs_perms::create_private` (0o600 from birth), `write_all`, `sync_all`,
  then `fs::rename` over `store.json`, then `sync_parent_dir`. The real file is never truncated
  or opened for writing; a crash leaves the old file intact and a stray temp file.
- An aborted migration writes nothing: the error paths return before the write
  (`index_migration.rs:125-135`, `169-178`, `251`; `identity_store.rs:462` precedes `:468`),
  and the vectors assert the file is byte-identical afterwards
  (`tests/tv_0873_wallet_index.rs:245-257`, `312-324`, `490-512`).

**The contradiction check — verdict per shape.**

- Legacy hex DID whose decoded key differs from `pubkey_bytes` → **aborts**
  (`index_migration.rs:153-156, 169-178`). Defensible (a self-contradicting row), but stricter
  than A6 — see W-6.
- Canonical DID that is not the canonical form of the key → **aborts** (same check). Correct: the
  DID names another identity.
- **Signature-form DID of the record's own key → does _not_ mis-fire.** The check computes
  `signature_did_from_key(&key)` and accepts it (`index_migration.rs:152, 164-167`), and the
  record is then rewritten to the canonical form of its key — pinned by
  `tests/tv_0873_wallet_index.rs:260-294`. This is the right verdict per Rule F8 and A2's note
  (line 460).
- Scoped DID (not an identity form) → **aborts** (it is neither the canonical nor the signature
  form of the key). Stricter than A6 — see W-6.

**The carried-forward `old_to_new` mapping.**

- Only DIDs that actually moved are recorded: `if *canonical != old { old_to_new.insert(...) }`
  (`index_migration.rs:117-119`); identity mappings are excluded, which is what keeps "is this
  DID known?" unambiguous (`index_migration.rs:111-116`).
- The lookup path consults the map **only after** a direct record lookup misses
  (`identity_store.rs:128-138`), so the map cannot shadow a record; a map entry naming a DID the
  index does not hold yields `IdentityNotFound`, not a wrong record.
- Carrying the map forward does not break idempotence: `tests/tv_0873_wallet_index.rs:158-179`
  asserts the second migration produces byte-identical output _and_ the same map.

**The key-keyed source.**

- A legacy hex spelling of a key the index holds → rewritten to that key's canonical DID
  (`agent_persist.rs:177-183`).
- The other retired spelling (`did:octo:0x…`) of the same key → rewritten to the same canonical
  DID, because the source is keyed by the key's hex, not by a spelling
  (`agent_persist.rs:180-181`; vector `tests/tv_0873_registries.rs:281-302`).
- Scoped DID → untouched and reported (`agent_persist.rs:189-198`).
- Canonical DID → untouched and _not_ reported (`agent_persist.rs:189-198`: the `parse_identity_did`
  check succeeds, so nothing is pushed to `untouched_holder_dids`).
- Legacy hex spelling of a key the index does **not** hold → untouched and reported
  (`agent_persist.rs:183-188`; vector `tests/tv_0873_registries.rs:224-245`).

**The untouched report.**

- It cannot be non-empty when nothing is wrong: an entry is reported only if its holder DID is a
  retired hex of an unknown key, or a value `parse_identity_did` rejects (not an identity form).
- It is recomputed on every open (the migration runs in `hydrate_from_disk`,
  `agent.rs:149-154`) and therefore survives across processes; entries left untouched stay
  untouched on disk, so every later process reports them again.
- It is not persisted in the registry file (a reader of `agent_registry.json` cannot see it) — a
  limitation, not a defect.

**The agent id derivation.**

- One implementation is used by both the register path and the migration
  (`crates/octo-wallet/src/agent_id.rs:41-49`; `cli_fns.rs:120` vs `agent_persist.rs:216`), so
  the _formula_ is identical byte for byte — the divergence in W-4 is in the **inputs** (the
  manifest bytes), not in the derivation.
- The old→new `agent_id` mapping is carried forward and persisted
  (`agent_persist.rs:166, 218, 229`; `agent.rs:191`), and `agent_id_after_migration`
  (`agent.rs:804-807`) reads it.

**Phase-2 gate.**

- The version gate accepts version 1 and version 2 and rejects anything else
  (`identity_store.rs:434-441`; vector `tests/tv_0873_wallet_index.rs:540-555`), as Phase 2
  requires ("The version gate in the identity store MUST accept version 1 and version 2 on read").

---

## 4. Commands run and their exact results

```
$ git -C /home/mmacedoeu/_w/ai/cipherocto show --stat 558ebe00 26dab90a
(commit stats inspected; both commits touch crates/octo-wallet/src/{index_migration.rs,
identity_store.rs,agent_persist.rs,agent.rs}, crates/octo-wallet/tests/tv_0873_wallet_index.rs,
crates/octo-wallet/tests/tv_0873_registries.rs and crates/octo-cli/src/commands/agent.rs)

$ cargo test -p octo-wallet --offline
running 355 tests
test result: ok. 354 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 41.33s
… (every integration-test target: "test result: ok", 0 failed)
   Doc-tests octo_wallet
   test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out

$ cargo test -p octo-wallet --offline --test tv_0873_wallet_index --test tv_0873_registries
   Running tests/tv_0873_registries.rs
     10 tests, all ok — test result: ok. 10 passed; 0 failed; 0 ignored
   Running tests/tv_0873_wallet_index.rs
     18 tests, all ok — test result: ok. 18 passed; 0 failed; 0 ignored
```

(An earlier run of `cargo test -p octo-wallet` aborted with a clippy/compile error in
`crates/quota-router-storage` (`tests/tv_0862_spend_ledger.rs`) — an unrelated crate outside the
review scope; the reruns above completed cleanly with every target green. `scripts/validate_cites.sh`
was **not** run, per CLAUDE.md.)

Read-only greps used as evidence: `grep -rn "signature_hex" --include=*.rs crates/`,
`grep -rn "determinism-" --include=*.rs crates/`,
`grep -rn "old_to_new|check_no_lookup_bearing_legacy_spelling" --include=*.rs crates/`,
`grep -n "^#\{1,4\} " rfcs/accepted/networking/0873-did-string-forms-and-migration.md`.

---

## 5. Summary

No HIGH finding survived verification; the surviving findings are six MEDIUM and six LOW.
The strongest is **W-1**: RFC-0873's inventory row for the agent registry says a value that is
not a DID form is "left untouched", but `agent_persist.rs:214-215` overwrites the _manifest's_
holder DID unconditionally, with the record's holder DID — so for an entry the migration
deliberately left untouched, a canonical (or scoped) manifest holder DID can be replaced by a
retired hex spelling (a Rule F1 violation the migration itself creates), the manifest digest
changes and the `agent_id` moves for an entry that was not rewritten. Close behind are **W-2**
(the version-2 read path never applies the canonical-form predicate the write path enforces, so a
hand-edited index with a retired spelling in a lookup-bearing position is served silently, against
Rule F3), **W-3** (the registry write-back failure is dropped by `registry()`'s `Err(_)` arm, so
`octo agent list` reports zero agents), and **W-4**/**W-5** (the migrated `agent_id` is not the id
the register path derives — the manifest digest covers the `signature_hex` the rewrite leaves
stale — and the rewritten manifest no longer satisfies the signature invariant its own type
documents; the vector that "proves" the property is tautological). **W-6** notes two abort
conditions the code adds on top of A6's single one, each of which leaves the wallet unopenable
rather than "readable in its pre-migration form" as §Data Migration Mechanism item 5 requires.
