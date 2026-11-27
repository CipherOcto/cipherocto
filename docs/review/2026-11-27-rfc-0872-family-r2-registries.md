# Adversarial review — RFC-0873 Phase 2 registry & attestation migrations (commit 591bd041)

Repo: /home/mmacedoeu/_w/ai/cipherocto (branch `next`). Read-only review; no repository file was
created, modified or deleted. Oracle: `rfcs/accepted/networking/0873-did-string-forms-and-migration.md`
(RFC-0873) and `rfcs/accepted/networking/0874-did-forms-are-told-apart-by-shape.md` (RFC-0874).

## 1. Findings table

| id   | severity | file:line                                                                                                   | RFC section                                                                        | one-line statement                                                                                                                                                                                                                                    |
| ---- | -------- | ----------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-01 | HIGH     | `crates/octo-wallet/src/agent_persist.rs:166-173` (+ `crates/octo-wallet/src/agent.rs:144`)                 | §Data Migration Mechanism item 4; Rule F10                                         | The agent registry's old→new `agent_id` mapping is computed fresh on every open and the previously recorded mapping is overwritten with an empty map — the mapping survives exactly one process lifetime.                                             |
| F-02 | HIGH     | `crates/octo-wallet/src/agent_persist.rs:157`                                                               | §Data Structures, inventory row "agent registry" (`agent_registry.json`); Rule F1  | The migration never rewrites `manifest.holder_did` nor recomputes the manifest digest, so the stored record keeps a retired legacy-hex spelling in an identity field and the recomputed `agent_id` is derived over that retired spelling.             |
| F-03 | MEDIUM   | `crates/octo-wallet/src/agent.rs:721-741`                                                                   | Rule F10 ("MUST record the old-to-new mapping"); `agent_persist.rs:94-100`         | No lookup path consults the recorded mapping — a caller holding the old `agent_id` still gets `AgentNotFound`.                                                                                                                                        |
| F-04 | MEDIUM   | `crates/octo-cap-macaroon/src/holder_persist.rs:145,151,271-277`; `crates/octo-wallet/src/agent.rs:133-144` | §Data Structures, inventory row "capability holder registry"; §Version History 1.7 | The "left untouched / uncanonical" reports are computed and then discarded — the CLI never reports an uncanonical holder entry.                                                                                                                       |
| F-05 | MEDIUM   | `crates/octo-wallet/src/agent.rs:141-144`; `crates/octo-cap-macaroon/src/holder_persist.rs:267-276`         | §Data Migration Mechanism items 4 and 5                                            | The migration does not abort on a row it cannot canonicalize, and the write-back failure is swallowed, so a half-migrated artifact persists silently.                                                                                                 |
| F-06 | MEDIUM   | `crates/octo-wallet/src/agent_persist.rs:150`                                                               | §Data Structures, inventory row "agent registry"                                   | The rewrite's key source is keyed by the index's _spelling_, not by the key: the other legacy spelling of a key the index knows is left untouched.                                                                                                    |
| F-07 | MEDIUM   | `crates/octo-governance/src/attest.rs:267-272`; `crates/octo-cap-macaroon/src/holder_persist.rs:92-111`     | §A2, §A3; TV-0873-8; Rule F8                                                       | The new canonicalization is a re-implementation of A2 that leaves every non-legacy-hex value unchanged, so a signature-form or non-DID value is recorded in the receipt's identity fields; the tree's own vote path uses `parse_identity_did`.        |
| F-08 | MEDIUM   | `crates/octo-governance-core/src/receipt.rs:88-99` vs `crates/octo-governance/src/attest.rs:356-358`        | §Implementation Phases, Phase 2                                                    | The attestation mapping cannot cover the wallet DID switch it documents: with `IdentityKey::did()` canonical, `signer_moved` is always false for the wallet signer, so `did_migration` is `None` for exactly the attestations the doc says it covers. |
| F-09 | LOW      | `crates/octo-wallet/src/agent_id.rs:27-29`                                                                  | —                                                                                  | The namespace doc claims the value is "salted with the cipherocto-agent domain tag (BLAKE3-derived)"; it is the verbatim RFC 4122 URL namespace.                                                                                                      |
| F-10 | LOW      | `crates/octo-wallet/src/agent_persist.rs:30,40`                                                             | —                                                                                  | Stale doc: the `agent_id` derivation "lives in `cli_fns::register_agent`"; it lives in `crate::agent_id` and this module calls it.                                                                                                                    |
| F-11 | LOW      | `crates/octo-cap-macaroon/src/holder_persist.rs:262-265`                                                    | —                                                                                  | Doc claim "such an entry still matches the holder it names" is false for an entry left untouched in the signature form.                                                                                                                               |
| F-12 | LOW      | `crates/octo-wallet/tests/tv_0873_registries.rs:207-234`                                                    | §Data Migration Mechanism item 4                                                   | The idempotence test asserts that the second pass produces an **empty** mapping — it encodes F-01 as expected behaviour; several negative cases are absent.                                                                                           |

Counts: **2 HIGH, 6 MEDIUM, 4 LOW**.

---

## 2. Findings in full

### F-01 (HIGH) — the recorded old→new `agent_id` mapping is erased on the next open

**RFC.** §Data Migration Mechanism item 4: _"record the old-to-new mapping required by Rule F10. The
mapping is written to a migration record owned by the artifact's crate … The mapping is written in the
same transaction as the rewrite"_. Rule F10: _"A content address computed over a DID string changes when
the form changes. The migration MUST recompute it, and MUST record the old-to-new mapping."_

**Code.** `crates/octo-wallet/src/agent_persist.rs:141-174` — the migration builds a _new_ mapping from
the records it moved and never reads the incoming `registry.old_to_new_agent_id`:

```rust
pub fn migrate_registry_to_canonical(
    registry: &PersistedRegistry,
    key_source: &BTreeMap<String, String>,
) -> RegistryMigration {
    let mut records: BTreeMap<Uuid, PersistedRecord> = BTreeMap::new();
    let mut old_to_new_agent_id: BTreeMap<Uuid, Uuid> = BTreeMap::new();   // :146  <- fresh, not seeded
    ...
    RegistryMigration {
        registry: PersistedRegistry {
            records,
            old_to_new_agent_id: old_to_new_agent_id.clone(),             // :169  <- only THIS pass
        },
        old_to_new_agent_id,
        untouched_holder_dids,
    }
}
```

`crates/octo-wallet/src/agent.rs:137-144` then writes that registry back unconditionally:

```rust
let persisted = migrated.registry;                 // :137
let _ = agent_persist::save(&root, &persisted);    // :144
```

**Why they disagree.** After the first migration the file holds canonical records and a populated
mapping. On the _second_ open the migration finds nothing to move (the records are already canonical),
so the mapping it produces is **empty** — and that empty map replaces the recorded one on disk and in
memory (`agent.rs:162` → `HydratedRegistry.old_to_new_agent_id`). The mapping therefore survives exactly
one process lifetime. The doc on the field itself (`agent_persist.rs:94-100`: _"A caller that knew an
agent under its old id must be able to find it under the new one, and the mapping is what says which is
which"_) is therefore false for every wallet process after the first.

The new test encodes the defect as expected behaviour:
`crates/octo-wallet/tests/tv_0873_registries.rs:218-222` asserts `twice.old_to_new_agent_id.is_empty()`
(_"a second pass moves nothing"_), and the "mapping is recorded" test
(`tv_0873_registries.rs:183-204`) only checks the mapping inside the value returned by the migration,
never a second pass over the _persisted_ registry.

**Smallest correct fix.** Seed the mapping from the registry that was read and extend it with the
pass's own moves, e.g. in `migrate_registry_to_canonical`:

```rust
let mut old_to_new_agent_id: BTreeMap<Uuid, Uuid> = registry.old_to_new_agent_id.clone();
```

and add a test that migrates a persisted registry twice and asserts the mapping is still present after
the second pass (the property, not the implementation).

---

### F-02 (HIGH) — the manifest digest is not recomputed; the record keeps a retired DID spelling

**RFC.** §Data Structures, inventory row for the agent registry (line 392): _"rewrite `holder_did` on load
when it is a legacy hex form of a key known to the wallet's identity index (the rewrite's key source);
**the manifest digest and the record's `agent_id` are recomputed**, and the old-to-new `agent_id` mapping
is recorded (Rule F10)"_. Rule F1: _"A field whose meaning is 'which identity' carries the **canonical
DID**. No other form may appear in such a field."_ Rule F3: _"No producer emits a legacy hex DID."_

**Code.** `crates/octo-wallet/src/agent_persist.rs:149-163`:

```rust
for (agent_id, record) in &registry.records {
    let canonical = if let Some(canonical) = key_source.get(&record.holder_did) { ... };
    let new_agent_id = crate::agent_id::agent_id_for(&record.manifest, &canonical); // :157
    ...
    let mut record = record.clone();
    record.holder_did = canonical;   // :162  <- only the record's own field
    records.insert(new_agent_id, record);
}
```

`record.manifest` is passed through unchanged. `AgentManifest::digest_hex()`
(`crates/octo-wallet/src/agent.rs:301-311`) is `BLAKE3(canonical_json(manifest))`, and the manifest's
JSON contains `holder_did` (`agent.rs:270`), so the digest embeds the _old_ spelling.

**Why they disagree.**

1. The stored record's `manifest.holder_did` still holds the retired legacy-hex DID — a retired spelling
   in a field whose meaning is "which identity" (Rule F1), in the very artifact whose migration exists
   to remove it.
2. The RFC's specified "the manifest digest … recomputed" is not implemented at all; the digest over
   the legacy-spelled manifest is what the new `agent_id` is derived from.
3. Consequence: the migrated `agent_id` is **not** the id the register path derives for the same agent.
   `register_agent` derives `derive_agent_id(manifest.digest_hex(), active_did)`
   (`crates/octo-wallet/src/cli_fns.rs:119-120`). Once the operator canonicalises their manifest (the
   manifest is signed, so the holder must re-sign it with the canonical `holder_did` — Rule F1), the
   digest changes and the register path yields a _different_ `agent_id` for the same agent: the registry
   then holds two records for one agent (a record split, Goal G4 / Rule F9's partitioning concern).

**Smallest correct fix.** In the migration, rewrite the manifest's `holder_did` to the canonical form
before hashing it, and derive the id over that rewritten manifest:

```rust
let mut manifest = record.manifest.clone();
manifest.holder_did = canonical.clone();
let new_agent_id = crate::agent_id::agent_id_for(&manifest, &canonical);
record.manifest = manifest;
```

(the manifest's `signature_hex` is over the manifest as authored — that is a separate, RFC-0010-level
question this review does not adjudicate; the RFC text requires the digest to be recomputed, which is
what the fix does).

---

### F-03 (MEDIUM) — nothing resolves an old `agent_id` through the mapping

**RFC.** Rule F10 (mapping MUST be recorded) and the field's documented purpose
(`agent_persist.rs:94-100`): _"A caller that knew an agent under its old id must be able to find it
under the new one, and the mapping is what says which is which."_

**Code.** `crates/octo-wallet/src/agent.rs:721-741`:

```rust
pub fn lookup_agent(caller_did: &Did, uuid: Uuid) -> Result<AgentManifest, WalletError> {
    let registry = registry().lock()...;
    let record = registry.records.get(&uuid).ok_or(WalletError::AgentNotFound(uuid))?;
```

The mapping (`state.old_to_new_agent_id`, `agent.rs:76`) is carried through `persist_state`
(`agent.rs:217-221`) and nowhere read for a lookup — a repository-wide grep for
`old_to_new_agent_id` finds only persistence and construction, no resolution.

**Why they disagree.** The mapping is recorded but inert: a caller that knows the pre-migration id
still gets `WalletError::AgentNotFound`, so the "find it under the new one" property is unimplemented.

**Smallest correct fix.** Resolve through the mapping before the miss, e.g. in `lookup_agent` (and the
state lookup at `agent.rs:743+`): `let uuid = state.old_to_new_agent_id.get(&uuid).copied().unwrap_or(uuid);`
and re-check the holder DID against the canonical holder.

---

### F-04 (MEDIUM) — the "uncanonical / untouched" reports are computed and thrown away

**RFC.** §Data Structures, inventory row for the capability holder registry (line 393): _"an entry whose
`holder_did` is not a legacy hex form is left untouched **and the CLI reports it as uncanonical**"_.
§Version History 1.7 (the entry this commit implements): _"the capability holder registry rewrites a
`holder_did` that is a legacy hex form by A2, **reports the entries it leaves untouched**, and the list
path compares canonically"_.

**Code.** `crates/octo-cap-macaroon/src/holder_persist.rs:138-153` computes the report, and
`holder_persist.rs:271-277` drops it:

```rust
let migrated = migrate_registry_to_canonical(&registry);   // :271
if !migrated.registry.entries.iter().zip(registry.entries.iter()).all(|(a, b)| a.holder_did == b.holder_did) {
    let _ = save_registry(wallet_root, &migrated.registry); // :275
}
Ok(migrated.registry)                                       // :277  <- uncanonical_holder_dids discarded
```

The same is true on the wallet side: `crates/octo-wallet/src/agent.rs:133-144` takes
`migrated.untouched_holder_dids` and never reads it (only `migrated.old_to_new_agent_id` is used, at
`agent.rs:162`). A repository-wide grep for `uncanonical_holder_dids` / `untouched_holder_dids` finds
only the definition sites and the tests — no CLI surface.

**Why they disagree.** The RFC-specified report never reaches an operator. A capability minted against a
signature-form or scoped holder DID (the mint path "accepts any `did:octo:` suffix", inventory row)
leaves an entry the list path cannot match (§F-11 below) with no diagnostic whatsoever — the operator
sees an empty capability list.

**Smallest correct fix.** Surface the report: have `load_registry` (or a public wrapper) return it, and
have `crates/octo-cli/src/commands/capability.rs:313` (`list_for_holder_disk`) print the uncanonical
entries with a diagnostic naming the retired form (Rule F3's "a diagnostic that names the retired form").

---

### F-05 (MEDIUM) — no abort on an uncanonicalizable row; the write-back failure is swallowed

**RFC.** §Data Migration Mechanism item 5: _"abort the whole migration on any row it cannot canonicalize,
leaving the artifact unmigrated and readable in its pre-migration form."_ Item 4: the mapping is written
in the same transaction as the rewrite.

**Code.** `crates/octo-wallet/src/agent.rs:139-144`:

```rust
// The rewritten registry is written back ... A write failure is not fatal — the in-memory
// registry is already canonical, and the next open migrates again and lands on the same records.
let _ = agent_persist::save(&root, &persisted);
```

and `crates/octo-cap-macaroon/src/holder_persist.rs:267-276`:

```rust
// A write failure is **not** fatal ...
let _ = save_registry(wallet_root, &migrated.registry);
```

**Why they disagree.** (a) A row whose holder DID is a legacy hex form of a key the index does not
know is _not_ canonicalizable by the index key source, yet the migration neither aborts nor reports
(it is pushed to `untouched_holder_dids` and the migration continues) — item 5 says abort, and A6's own
stated rationale (RFC line 754: _"aborting keeps a migrated index free of legacy spellings"_) is the
same principle. The registry is then written back **half-migrated**, with the legacy spelling still in
the file. (b) Both write-back errors are discarded with `let _ =` — the operator is never told that the
Rule F10 mapping was not recorded, nor that the file still carries a retired spelling.

**Smallest correct fix.** Treat an uncanonicalizable legacy-hex row as an abort (return a
`WalletError::AgentPersist` / `PersistError` naming the row), and stop discarding the write-back error:
propagate it (or at minimum log/return it) instead of `let _ =`.

---

### F-06 (MEDIUM) — the key source is the index's _spelling_, not the key

**RFC.** Inventory row (line 392): _"rewrite `holder_did` on load when it is a legacy hex form of **a key
known to the wallet's identity index**"_ — the property is about the key.

**Code.** `crates/octo-wallet/src/agent_persist.rs:150-156`:

```rust
let canonical = if let Some(canonical) = key_source.get(&record.holder_did) { canonical.clone() }
else { untouched_holder_dids.push(record.holder_did.clone()); record.holder_did.clone() };
```

`key_source` is the index's `old_to_new` map, whose keys are the _stored spellings_ the index itself
held (the unmarked legacy hex, per A6). A registry entry carrying the **other** retired spelling of the
same key (`did:octo:0x<64 hex>`, the marked form of RFC-0873 §Data Structures) is a legacy hex form of
a key the index knows, but the string lookup misses → the entry is left in the retired spelling and
reported as "untouched". (The capability holder registry does not have this gap: it re-mints by A2 from
the key the hex carries, `holder_persist.rs:92-95`.)

**Smallest correct fix.** Resolve the key, not the spelling: for a legacy-hex `holder_did`, decode the
key it carries (`octo_ident::did_forms::legacy_hex_did_to_key`) and look the key up in the index's key
set (the index keeps `pubkey_bytes` per record), or key `old_to_new` by key bytes as well as by
spelling.

---

### F-07 (MEDIUM) — the new canonicalization is not A2; a signature-form value can be recorded as an identity

**RFC.** §A2 (`parse_identity_did`): a legacy hex re-mints, a canonical/signature form is returned
unchanged, **everything else is `Err(UnrecognizedShape)`**. §A3: _"A comparison of two DIDs is made only
through this function, never by string equality on the raw values."_ TV-0873-8: _"The test pins that no
identity field stores a value that `parse_identity_did` returned unchanged from a signature-form input …
a boundary that holds only the string MUST treat the value as unverified and MUST NOT record it as an
identity."_ Rule F8: _"A boundary that holds only the string MUST treat the value as unverified and MUST
NOT record it as an identity."_

**Code.** `crates/octo-governance/src/attest.rs:267-272`:

```rust
fn canonicalize_attestation_did(did: &str) -> String {
    match octo_ident::did_forms::legacy_hex_did_to_key(did) {
        Some(key) => octo_ident::did_forms::canonical_did_from_key(&key).to_string(),
        None => did.to_owned(),          // <- everything else is passed through
    }
}
```

and the same shape at `crates/octo-cap-macaroon/src/holder_persist.rs:92-111`
(`legacy_hex_canonical_did` / `canonicalize_holder_did`). The value then lands in an identity field:
`attest.rs:421` (`subject_did: subject_did_canonical.clone()`), `attest.rs:423`
(`signer_did: signer_did_canonical.clone()`), whose own doc says _"Subject DID the attestation attests
to (RFC-0010 canonical wire form)"_
(`crates/octo-governance-core/src/receipt.rs:67-68`).

The tree's own established pattern for this is different —
`crates/octo-governance/src/vote.rs:489-506`:

```rust
fn canonical_voter_did(did: &str) -> Result<String, GovernanceError> {
    octo_ident::did_forms::parse_identity_did(did).map(|wire| wire.to_string())
        .map_err(|e| GovernanceError::InvalidArgument { ... })
}
```

**Why they disagree.** Two parallel canonicalization implementations now exist for the same vocabulary
(one in the vote path, one in the new attestation/holder paths). The new one is not A2: a
signature-form DID (indistinguishable from canonical at the byte level, RFC-0873 A2 note) or an
arbitrary non-DID string is copied unchanged into an identity field, which TV-0873-8 and Rule F8
forbid. The new test `crates/octo-governance/src/attest.rs:757-790`
(`a_did_that_is_not_an_identity_form_is_left_untouched`) asserts exactly that the scoped DID
`did:octo:peer:alice` is recorded in `receipt.subject_did` — i.e. the test pins the violation. The
holder path has the same hole in its _comparison_ (`holder_persist.rs:228` compares the
canonicalised-or-raw strings), so a non-legacy entry is compared by raw string equality, which A3
forbids.

**Smallest correct fix.** Use the vocabulary function in both places — `octo_ident::did_forms::parse_identity_did`
— and fail closed on an unrecognized shape (the vote path's pattern), or, where the value is genuinely
not an identity (scoped DIDs), record it in a separate, explicitly non-identity field.

---

### F-08 (MEDIUM) — the attestation mapping cannot cover the wallet DID switch it documents

**RFC.** §Implementation Phases, Phase 2: _"The governance attestation path … canonicalizes the
envelope's `subject_did` and `signer_did` and recomputes `attestation_id` in the same phase as the
wallet's `IdentityKey::did()` switch, because that switch moves the signer's DID and therefore moves
every attestation's content address (Rule F10). The old-to-new `attestation_id` mapping is recorded by
the artifact's crate in the same phase."_

**Code.** `crates/octo-governance-core/src/receipt.rs:88-99` (the field's doc):

> _"The switch of the wallet's DID to the canonical form moved the signer's DID, and the signer's DID is
> inside the canonical envelope, so the attestation's **content address** moved with it. A ledger that
> recorded the old address holds a row under a key that no longer names the attestation; the mapping is
> what lets it find the new one."_

versus `crates/octo-governance/src/attest.rs:356-358`:

```rust
let signer_did_canonical = canonicalize_attestation_did(&signer_did_raw);
let subject_moved = subject_did_canonical != subject_did;
let signer_moved  = signer_did_canonical != signer_did_raw;   // false for the wallet signer
```

`IdentityKey::did()` now returns the canonical form
(`crates/octo-wallet/src/identity.rs:736-742`, and `<IdentityKey as CapabilitySigner>::did()` returns the
same string, `identity.rs:1159-1161`), so for every wallet-signed attestation `signer_moved` is `false`
and `did_migration` is `None` (`attest.rs:394`). The mapping is produced only when a DID moves _at
attest time_ (a legacy-spelled subject, or a signer implementation that still reports the retired form).

**Why they disagree.** The doc describes a mapping that covers the wallet switch; the code cannot
produce one for it, because the "before" envelope is rebuilt from the signer's **current** DID
(`attest.rs:399` uses `signer_did_raw`) — the retired signer spelling is gone, so the pre-switch content
address is unrecoverable. The Phase 2 sentence "the old-to-new `attestation_id` mapping is recorded by
the artifact's crate" is therefore not delivered for the case it names. (The attestation ledger is
in-memory — `crates/octo-governance/src/attest.rs:149-153` — so no pre-switch row survives to be
migrated; the defect is that the documented mechanism does not exist.)

**Smallest correct fix.** Either narrow the field's doc to what the code does (a mapping for DIDs that
move at attest time), or make the artifact record the switch explicitly: when the wallet's identity DID
changes, record the old→new `attestation_id` mapping for the attestations signed under the old spelling
(a wallet-scoped migration record, owned by the artifact's crate, as §Data Migration Mechanism item 4
requires).

---

### F-09 (LOW) — the namespace doc is false of the code

`crates/octo-wallet/src/agent_id.rs:27-29`:

```
/// A stable namespace UUID — RFC 4122 §4.3 URL namespace, salted with the
/// cipherocto-agent domain tag (BLAKE3-derived). The exact value
/// is reproducible from the input below.
```

`6ba7b811-9dad-11d1-80b4-00c04fd430c8` **is** the RFC 4122 URL namespace verbatim — it is not salted
and not BLAKE3-derived. (The derivation itself is correct: one UUIDv5 over
`<manifest_digest>:<holder_did>` in that namespace, `agent_id.rs:40-43`, and the RFC's inventory row
requires exactly this input shape.)

**Fix.** Delete "salted with the cipherocto-agent domain tag (BLAKE3-derived)".

---

### F-10 (LOW) — stale doc on where the derivation lives

`crates/octo-wallet/src/agent_persist.rs:30-33`:

```
//! `agent_id` derivation lives in `cli_fns::register_agent`
//! (UUIDv5 over `(manifest_digest, holder_did)`). This module
//! receives the `agent_id` from the caller rather than re-deriving
//! it, so the on-disk shape matches the in-memory shape exactly.
```

False twice over: the derivation now lives in `crate::agent_id` (`agent_id.rs`), and this module
re-derives it itself (`agent_persist.rs:157`). Also `agent_persist.rs:40` ("the substrate's `agent_id`
derivation (called from `cli_fns`)"). **Fix.** Point at `crate::agent_id` and say the module derives
the id through it.

---

### F-11 (LOW) — a doc claim about the list path is false

`crates/octo-cap-macaroon/src/holder_persist.rs:262-265`:

```
//! An entry whose holder DID is not a legacy hex form is left untouched and reported; the
//! lookup path compares canonically, so such an entry still matches the holder it names.
```

For a scoped DID the claim holds (both sides are the same raw string). For an entry left untouched in
the **signature form** it does not: `canonicalize_holder_did` returns the signature form unchanged
(`holder_persist.rs:109-111`) while the holder's own DID is canonical, so `list_for_holder`
(`holder_persist.rs:224-230`) filters the entry out — the capability silently disappears from the
holder's list, with the report discarded (F-04). **Fix.** Narrow the doc, and surface the report.

---

### F-12 (LOW) — test quality: the implementation is asserted, and the negative cases are missing

- `crates/octo-wallet/tests/tv_0873_registries.rs:218-222` asserts `twice.old_to_new_agent_id.is_empty()`
  — i.e. it asserts the mapping **is** erased on a second pass (F-01). The property the RFC states
  ("the mapping is recorded") is not asserted at all across a second pass.
- `tv_0873_registries.rs:183-204` ("the mapping is recorded in the registry") only inspects the value
  the migration _returns_; it never round-trips through a second migration, which is where the mapping
  dies.
- No negative case for the **marked** legacy spelling (`did:octo:0x<64 hex>`) of a key the index knows
  (F-06); no case for the manifest digest being recomputed (F-02 — the RFC requires it and the code
  does not do it); no case that a persisted registry keeps its mapping across two opens (F-01); no case
  that the CLI surfaces the uncanonical report (F-04); no case that the migration aborts on an
  uncanonicalizable row (F-05).
- The attestation tests pin the wrong behaviour for a non-identity subject
  (`crates/octo-governance/src/attest.rs:757-790`, see F-07) and there is no signature-form
  (TV-0873-8) case in the attestation path at all.

**Fix.** Assert the RFC properties (mapping survives a second pass; the manifest digest is recomputed;
the report reaches the operator), and add the missing negative cases.

---

## 3. Verified clean (properties that DO hold)

- **Exactly one `agent_id` derivation.** `crates/octo-wallet/src/agent_id.rs:31-49` is the only
  implementation in the tracked tree; a repo-wide `git grep -n "6ba7b811\|new_v5" -- crates` finds the
  namespace literal only there (`agent_id.rs:32`). The register path calls it
  (`cli_fns.rs:119-120`) and the migration calls it (`agent_persist.rs:157`). It is a UUIDv5 over
  `<manifest_digest>:<holder_did>` in namespace `6ba7b811-9dad-11d1-80b4-00c04fd430c8`, which is the
  shape RFC-0873's inventory row requires.
- **The agent registry migration really does use the wallet's identity index as the key source**
  (`agent.rs:133-136` passes `store.index().old_to_new`, the map A6 recorded in the index file), and
  the index's map is persisted, so the key source survives across processes
  (`crates/octo-wallet/src/identity_store.rs:101`, `index_migration.rs`).
- **The determinism placeholder is left untouched and is named** — `did:octo:determinism-<uuid>` is not
  a legacy-hex form, so `legacy_hex_did_to_key` returns `None` and the entry keeps its id
  (`agent_persist.rs:150-156`; test `tv_0873_registries.rs:127-152`).
- **The capability holder registry re-mints by A2** from the key the hex form carries, without a key
  source (`holder_persist.rs:92-95`, `138-153`; test `tv_0873_registries.rs:243-274`).
- **The capability list path canonicalises on both sides** — `wanted` and the entry's `holder_did` are
  both run through `canonicalize_holder_did` (`holder_persist.rs:224-230`), so a legacy-hex entry and a
  canonical holder match.
- **The attestation envelope has a single byte-layout definition**, `attestation_envelope`
  (`attest.rs:227-254`), used for both the new and the "old" envelope (`attest.rs:378`, `attest.rs:395`);
  no other crate re-implements that layout.
- **Canonicalization happens before the content address is computed** (`attest.rs:355-388`): the
  envelope is built from the canonical DIDs and `attestation_id = blake3_256(&envelope)` is taken over
  that canonical envelope. No path hashes a pre-canonicalization envelope for the _new_ id — the
  pre-canonicalization envelope is used only for `attestation_id_before` (`attest.rs:395-409`).
- **The receipt records the old-to-new mapping**, including the old content address
  (`receipt.rs:100-158`, `attest.rs:404-410`), and the mapping is `None` when nothing moved.
- **One identity, one attestation**: two attestations that differ only in the spelling of one DID
  collapse to one envelope and the second is refused as a duplicate
  (`crates/octo-governance/src/attest.rs:707-757`).
- **Backwards compatibility of the on-disk registry**: `old_to_new_agent_id` is `#[serde(default)]`
  (`agent_persist.rs:101-102`), so a registry written before the migration (whose shape was
  `{"records": {...}}`) still parses.
- **Rule F6.1 holds for the wallet's identity type**: `IdentityKey::did()`
  (`crates/octo-wallet/src/identity.rs:736-742`) and `<IdentityKey as CapabilitySigner>::did()`
  (`identity.rs:1159-1161`) return the same string; a non-32-byte key falls back to the retired hex
  form per A1.1 and is documented as unverified.
- **A6's index migration aborts on a non-32-byte key** and writes the mapping into the index file
  (`crates/octo-wallet/src/index_migration.rs`, `identity_store.rs:416`).

---

## 4. Commands run and exact results

```
$ git -C /home/mmacedoeu/_w/ai/cipherocto show --stat 591bd041      # commit under review
$ git grep -n "6ba7b811\|new_v5" -- crates docs rfcs                # single derivation confirmed
$ cargo test -p octo-wallet -p octo-cap-macaroon -p octo-governance
    octo_cap_macaroon   unittests src/lib.rs : test result: ok. 432 passed; 0 failed
    octo_cap_macaroon   bundle_v2_tv           : ok. 10 passed; 0 failed; 1 ignored
    octo_cap_macaroon   tv_0957_verify_time    : ok. 22 passed; 0 failed
    octo_cap_macaroon   tv_c1_verify_time      : ok. 7 passed; 0 failed
    octo_cap_macaroon   tv_cf_* (5 suites)     : ok. 3/5/6/4/1 passed; 0 failed
    octo_governance     unittests src/lib.rs   : test result: ok. 52 passed; 0 failed
    octo_wallet         unit lib               : ok. 354 passed; 0 failed; 1 ignored
    octo_wallet         integration suites      : all suites ok, 0 failed (e.g. tv_0873_registries 8 passed)
    doc-tests           : 0 passed, 2 ignored
$ cargo test -p octo-wallet --test tv_0873_registries
    running 8 tests ... test result: ok. 8 passed; 0 failed; 0 ignored
```

No `cargo fmt`, no `scripts/validate_cites.sh`, no writes inside the repository.

---

## 5. Summary

The highest-severity finding is F-01: the agent registry's old→new `agent_id` mapping — the artefact
Rule F10 requires and the field's own doc promises as the way for a caller to find an agent under the
id it knew — is not durable. `migrate_registry_to_canonical`
(`crates/octo-wallet/src/agent_persist.rs:146,166-173`) builds a fresh map from the rows that moved in
_that_ pass and never seeds it from the registry it read, while `hydrate_from_disk`
(`crates/octo-wallet/src/agent.rs:144`) writes that registry back on every open; so the second open of
a migrated wallet replaces the recorded mapping with an empty one, on disk and in memory, and the new
test (`tv_0873_registries.rs:218-222`) pins that loss as expected behaviour. F-02 is the second HIGH:
the migration rewrites only the record's `holder_did` and never the manifest's own `holder_did` or the
manifest digest, so the stored record keeps a retired legacy-hex spelling in an identity field (Rule F1)
and the recomputed `agent_id` is derived over that retired spelling — not the id the register path
derives once the holder canonicalises their (signed) manifest, which is exactly the record split the
RFC's "the manifest digest and the record's `agent_id` are recomputed" clause exists to prevent.
