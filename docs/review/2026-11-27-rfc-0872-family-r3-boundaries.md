# RFC-0872/0873/0874 family — round-3 adversarial review of the boundary fixes

Scope: `git show b1eda491 a9ec015b` (branch `next`), files
`crates/octo-role/src/select.rs`, `crates/octo-mesh/src/peer_table.rs`,
`crates/octo-mesh/tests/peer_persistence.rs`, `crates/octo-governance/src/attest.rs`,
`crates/octo-governance-core/src/receipt.rs`, `crates/octo-cap-macaroon/src/holder_persist.rs`.

Oracle: RFC-0873 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md`, v1.9),
RFC-0874 (`rfcs/accepted/networking/0874-did-forms-are-told-apart-by-shape.md`), and
`crates/octo-ident/src/did_forms.rs`.

Read-only review: no repository file was modified; `scripts/validate_cites.sh` was not run.

---

## 1. Findings table

| id   | severity | file:line                                                                                                                              | RFC section                                                                                                                                                | one-line statement                                                                                                                                                                                                                                                                 |
| ---- | -------- | -------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-1  | MEDIUM   | `crates/octo-role/src/select.rs:60-68` (doc `:44-48`)                                                                                  | RFC-0873 TV-0873-8; Rule F8; Rule F1                                                                                                                       | The binding store records a DID it cannot verify as canonical (the signature form) in the `operator_did` identity field instead of minting the canonical DID from the key holder or refusing it.                                                                                   |
| F-2  | MEDIUM   | `crates/octo-role/src/select.rs:104-128`                                                                                               | RFC-0873 §Determinism Requirements; §artifact table row "role binding, and the binding store's `(operator_did, role_id, chain_id)` key"; Rule F1; Rule F10 | The re-key picks a **nondeterministic** winner among legacy spellings, leaves the loser behind (and a later lookup then overwrites the already re-keyed binding), and rewrites neither the stored `operator_did` nor `role_binding_hash`.                                          |
| F-3  | MEDIUM   | `crates/octo-mesh/src/peer_table.rs:74-82`                                                                                             | RFC-0873 §Data Migration Mechanism (item 5); §Recovery                                                                                                     | A row the vocabulary refuses aborts the whole peer-table **read**, leaving the artifact unreadable instead of "unmigrated and readable in its pre-migration form".                                                                                                                 |
| F-4  | MEDIUM   | `crates/octo-cap-macaroon/src/holder_persist.rs:208` (contradicting doc `:262-284`)                                                    | RFC-0873 Rule F1                                                                                                                                           | `register_mint` writes the raw token `holder_did` into the persisted registry, so a non-canonical holder DID is recorded in an identity field immediately after the load-path migration persisted the canonical file.                                                              |
| F-5  | LOW      | `crates/octo-cap-macaroon/src/holder_persist.rs:92-99`, `:128-130`, `:137-139`, `:268-270`                                             | RFC-0873 §artifact table row "capability holder registry (stoolap `holder_registry`)"                                                                      | The migration docs say an entry whose `holder_did` "is not a legacy hex form … is left untouched and reported"; in fact canonical and signature-form entries are rewritten (to themselves) and **not** reported, and the helper name `legacy_hex_canonical_did` is now a misnomer. |
| F-6  | LOW      | `crates/octo-mesh/src/peer_table.rs:240-241` (also `:226-230`)                                                                         | RFC-0873 §artifact table row "mesh peer table (`peers.toml`)"; Rule F2                                                                                     | "The stored value is the canonical form, so two spellings of one peer are one record (Rule F11)" is false for a signature-form input: the table stores the signature form and two spellings of one peer **are** two records.                                                       |
| F-7  | LOW      | `crates/octo-governance-core/src/receipt.rs:69-71`                                                                                     | RFC-0873 Rule F1                                                                                                                                           | The receipt documents `subject_did` as "RFC-0010 canonical wire form"; a scoped subject DID is recorded verbatim by design.                                                                                                                                                        |
| F-8  | LOW      | `crates/octo-governance/src/attest.rs:294`, `:380`                                                                                     | RFC-0873 Rule F1; Rule F8                                                                                                                                  | The "leave an unrecognised value exactly as it is" rule is applied to the **signer** DID as well, but `signer_did` is an identity field, not a free subject string.                                                                                                                |
| F-9  | LOW      | `crates/octo-mesh/tests/peer_persistence.rs:203-236`                                                                                   | RFC-0874 TV-0874-11 and §Error Handling; RFC-0873 §A2                                                                                                      | The new "42-character payload" vector is built from the **signature** form, so it does not exercise the RFC's canonical-form case; it asserts the implementation's "record it" behaviour instead of the RFC's property.                                                            |
| F-10 | LOW      | `crates/octo-governance/src/attest.rs` (tests), `crates/octo-role/src/select.rs` (tests), `crates/octo-mesh/tests/peer_persistence.rs` | RFC-0873 §Test Vectors                                                                                                                                     | Missing negative vectors: the attestation's new base32 refusal (and that the ledger is untouched after it), the peer add path's refusal of the retired hex spelling, two bindings for one operator under two spellings, and a scoped operator DID refused by `upsert`.             |

Severity counts: **0 HIGH, 4 MEDIUM, 6 LOW**.

---

## 2. Findings in full

### F-1 (MEDIUM) — the binding store records a signature-form DID as an identity

RFC-0873 §Test Vectors, TV-0873-8 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:1015-1027`):

> ### TV-0873-8 — a signature-form DID is never recorded as an identity DID
>
> ```
> signature_did_from_key(pk) = "did:octo:z" ‖ base58btc(pk)
> parse_identity_did(signature_did_from_key(pk)) = Ok(signature_did_from_key(pk))   # A2 cannot distinguish
> a binding produced from that input MUST record the canonical DID canonical_did_from_key(pk), or be rejected
> ```
>
> The test pins that no identity field stores a value that `parse_identity_did`
> returned unchanged from a signature-form input.

RFC-0873 Rule F8 (`:600-608`):

> A boundary that cannot distinguish the accepted value from another form MUST NOT store it in an identity field: it MUST obtain the identity form from the key holder (Rule F5) instead. A boundary that holds only the string MUST treat the value as unverified and MUST NOT record it as an identity.

Code (`crates/octo-role/src/select.rs:44-48`, `:60-68`):

```rust
    /// The binding is stored under the **canonical** form of its
    /// operator DID: RFC-0873 Rule F11 says a store whose key includes a
    /// DID must store the canonical form, and the canonical and signature
    /// forms are byte-indistinguishable, so what is stored is the one
    /// spelling of that identity the store holds.
...
    pub fn upsert(&self, binding: RoleBinding) -> Result<Option<RoleBinding>, RoleError> {
        let canonical = canonical_operator_did(&binding.operator_did)?;
        let mut binding = binding;
        binding.operator_did = canonical.clone();
        let key = (canonical, binding.role_id.clone(), binding.chain_id);
```

`canonical_operator_did` (`:395-402`) is `parse_identity_did` verbatim, and
`parse_identity_did` returns the **signature form unchanged** (it cannot tell it from the
canonical form — `crates/octo-ident/src/did_forms.rs`, TV-0874-11). The value is then
written into `binding.operator_did` — the identity field of the binding — and into the
store's lookup key.

Why they disagree: TV-0873-8 states unconditionally that a binding produced from a
signature-form input **MUST record the canonical DID `canonical_did_from_key(pk)`, or be
rejected**. The store does neither: it records the parsed (unchanged) value. RFC-0873's
own adversary table rates exactly this ("A signature-form DID recorded as an identity |
MEDIUM | Rule F8"). The doc comment at `:46-48` states the deviation as if it were the
rule ("byte-indistinguishable, so what is stored is the one spelling of that identity the
store holds"), which is a documentation claim false of the RFC.

Reachability: `BindingStore` and `upsert` are `pub` and re-exported from
`crates/octo-role/src/lib.rs:32`, so any downstream crate can call
`upsert(RoleBinding { operator_did: signature_did_from_key(pk), .. })` and get a signature
form recorded in an identity field. The in-tree producer (`select_with_chain_id`,
`:279`) cannot reach it, because the signer comparison at `:197-216` rejects a signature
form as `SignerMismatch` — that is the _only_ thing keeping the store clean, and it is a
property of the producer, not of the store.

Smallest correct fix: give the store the key, i.e. change the write boundary to take the
operator's public key (Rule F5) and derive the identity itself —

```rust
pub fn upsert(&self, binding: RoleBinding, operator_pubkey: [u8; 32]) -> Result<Option<RoleBinding>, RoleError> {
    let canonical = octo_ident::did_forms::canonical_did_from_key(&operator_pubkey).to_string();
    if canonical_operator_did(&binding.operator_did)? != canonical {
        return Err(RoleError::SigningFailed { reason: format!("operator DID {} is not the canonical DID of the presented key", binding.operator_did) });
    }
    ...
}
```

`select_with_chain_id` already has the key (`operator_pubkey_from_signer`, `:409-418`), so
the change is local. Failing that, `upsert` must refuse a DID it cannot verify as
canonical rather than record it.

### F-2 (MEDIUM) — the re-key is nondeterministic, leaves the loser behind, and rewrites only the key

RFC-0873 §Determinism Requirements (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:686-692`):

> Every derivation in this RFC is deterministic: … The migrations are deterministic functions of the stored state: the same input state yields the same output state …

§Lifecycle Requirements, the role-binding row (`:670`):

> | role binding, legacy spelling | role binding, canonical spelling | the binding store is read | yes | the in-process store is re-keyed in memory on read; nothing is persisted, so there is no migration and no stored row to rewrite | none |

(the "Deterministic?" column reads **yes**).

§artifact table, row "role binding, and the binding store's `(operator_did, role_id, chain_id)` key" (`:399`):

> **rewrite on read/upgrade** — the stored `operator_did` and the store key are replaced by the canonical DID (Rule F11), and `role_binding_hash` is recomputed over the canonical body (Rule F10); legacy bindings are re-keyed, not duplicated

Code (`crates/octo-role/src/select.rs:104-128`):

```rust
        let legacy_key = {
            let mut legacy = None;
            for (k, _) in guard.iter() {          // <-- std HashMap: nondeterministic order
                if k.1 != role_id || k.2 != *chain_id { continue; }
                if k.0 == canonical { continue; }
                if let Ok(re_keyed) = canonical_operator_did(&k.0) {
                    if re_keyed == canonical { legacy = Some(k.clone()); break; }   // <-- first match wins
                }
            }
            legacy
        }?;

        let binding = guard.remove(&legacy_key)?;
        guard.insert(key, binding.clone());       // <-- overwrites whatever is on the canonical key
```

Four concrete defects:

1. **Nondeterministic winner.** `guard` is a `std::collections::HashMap` (`:33-35`,
   `RandomState`), so iteration order varies per process. With two legacy spellings of one
   operator (`did:octo:b<hex>` and the unmarked `did:octo:<hex>`), the re-key picks a
   different one on different runs — the lifecycle table says this transition is
   deterministic ("yes"), and §Determinism Requirements requires "the same input state
   yields the same output state".
2. **The loser is left behind, and the next lookup destroys the winner.** The loop
   `break`s at the first match, so only one legacy entry is moved; the other stays filed
   under its legacy key — "legacy bindings are re-keyed, **not duplicated**" (`:399`) is
   violated. Worse, a second `get(canonical)` finds the still-legacy entry, moves it, and
   `guard.insert(key, …)` **replaces** the binding already stored under the canonical key
   — the operator's binding is silently swapped, and the previous value is dropped
   (`upsert`'s "Returns the previous binding if any (for audit/log callers)" contract at
   `:50-51` does not apply to `get`).
3. **The stored `operator_did` is not replaced.** The re-key moves the _map key_ only; the
   `RoleBinding` value keeps its legacy `operator_did` string, i.e. a retired spelling
   remains in an identity field — Rule F1 (`:556-557`): "A field whose meaning is 'which
   identity' carries the **canonical DID**. No other form may appear in such a field."
   `:399` requires "the stored `operator_did` **and** the store key are replaced".
4. **`role_binding_hash` is not recomputed.** Rule F10 (`:615-617`) and `:399` require the
   content address to be recomputed over the canonical body. The re-keyed binding keeps
   the hash computed at signing time over the legacy body, so the binding's content
   address no longer matches its own body. (No verifier recomputes it in-tree today, so
   this is latent, not live corruption.)

Smallest correct fix: re-key every legacy entry that maps to the canonical DID, in a
deterministic order, and rewrite the value as well as the key:

```rust
let mut moved: Vec<(RoleBindingKey, RoleBinding)> = Vec::new();
for (k, v) in guard.iter() {
    if k.1 == role_id && k.2 == *chain_id && canonical_operator_did(&k.0).as_deref() == Ok(canonical.as_str()) {
        moved.push((k.clone(), v.clone()));
    }
}
moved.sort_by(|a, b| a.0 .0.cmp(&b.0 .0));   // deterministic order
for (k, v) in moved {
    guard.remove(&k);
    let mut v = v;
    v.operator_did = canonical.clone();
    v.role_binding_hash = blake3_256(&canonical_body_bytes(&v.role_id, &v.operator_did, &v.chain_id, v.stake_octo, v.nonce));
    guard.insert((canonical.clone(), v.role_id.clone(), v.chain_id), v);
}
```

Note the reachability caveat: today the store **cannot** hold a legacy-spelled binding —
`upsert` canonicalizes on write (`:61-63`), `inner` is private, and nothing is persisted —
so this branch is currently dead code and the RFC-mandated transition is unobservable.
The defects above are latent; the code is nonetheless the RFC's specified migration, and
it is wrong in three of the four ways `:399` names.

### F-3 (MEDIUM) — the peer table's migration abort leaves the artifact unreadable

RFC-0873 §Data Migration Mechanism, item 5 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:647-648`):

> 5. abort the whole migration on any row it cannot canonicalize, leaving the
>    artifact unmigrated and readable in its pre-migration form.

§Recovery (`:678-680`):

> **Recovery.** A migration that aborts leaves the artifact unmigrated and
> readable in its pre-migration form; the artifact is not left half-written …

Code (`crates/octo-mesh/src/peer_table.rs:74-82`):

```rust
    // RFC-0873 Rule F11: the table's key is a DID, so the records are
    // stored and looked up in the canonical form. A record filed under a
    // legacy spelling is **re-keyed** here rather than duplicated, and a
    // record whose DID cannot be canonicalized aborts the load whole —
    // the table stays as it is on disk, and the operator is told which
    // record is the problem.
    for record in &mut parsed.peers {
        record.peer_did = canonical_peer_did(&record.peer_did)?;
    }
```

`?` propagates the failure out of `load_table`, so the **read** fails, not just the
migration: `list_peers` returns an error and `add_peer`/`remove_peer` cannot run at all.
The RFC requires the artifact to stay "readable in its pre-migration form" after an abort;
the code's comment claims the table "stays as it is on disk" (true) but the operator
cannot read it (false). The RFC's requirement is that the _migration_ aborts; the read
path must still serve the pre-migration rows.

Smallest correct fix: separate the migration from the read. On a row that cannot be
canonicalized, keep the row as it is on disk and report it, rather than failing the load:

```rust
let mut unmigrated = Vec::new();
for record in &mut parsed.peers {
    match canonical_peer_did(&record.peer_did) {
        Ok(canonical) => record.peer_did = canonical,
        Err(e) => unmigrated.push((record.peer_did.clone(), e.to_string())),  // row left as it is
    }
}
```

and surface `unmigrated` to the caller (a warning list), so the table stays readable in its
pre-migration form.

Reachability: rows written by the current `add_peer` are canonical or signature-form and
always parse, so this fires only for a hand-edited or externally written row (e.g. a
scoped DID or a retired base32 spelling). It is a robustness/availability rule rather
than a live data-loss path, but it is a specified behaviour the code does not implement.

### F-4 (MEDIUM) — the mint path writes a non-canonical holder DID back into the registry

RFC-0873 Rule F1 (`:556-557`):

> **Rule F1 — one identity form.** A field whose meaning is "which identity"
> carries the **canonical DID**. No other form may appear in such a field.

Code (`crates/octo-cap-macaroon/src/holder_persist.rs:196-211`):

```rust
pub fn register_mint(
    token: &CapabilityToken,
    wallet_root: &Path,
    now_unix: u64,
) -> Result<(), PersistError> {
    let holder_did = token.holder_did.as_str();
    if holder_did.trim().is_empty() {
        return Err(PersistError::EmptyHolderDid);
    }
    let summary = summary_from_token(token);
    let mut registry = load_registry(wallet_root)?;
    registry.entries.push(HolderEntry {
        holder_did: holder_did.to_owned(),      // <-- the raw token value, un-canonicalized
        summary,
        minted_at_unix: now_unix,
    });
    save_registry(wallet_root, &registry)
}
```

`load_registry` (`:256-284`) migrates the entries and **writes the canonical file back**:

```rust
    // RFC-0873 Rule F10: the registry's holder DIDs are rewritten to the
    // canonical identity form, and the file is written back so the
    // legacy spellings stop being carried.
    let migrated = migrate_registry_to_canonical(&registry);
    if !migrated.registry.entries.iter().zip(registry.entries.iter()).all(|(a, b)| a.holder_did == b.holder_did) {
        let _ = save_registry(wallet_root, &migrated.registry);
    }
```

`register_mint` then appends the **raw** `token.holder_did` and saves the file again, so
the persisted registry once more carries a retired hex spelling in an identity field,
immediately after the migration wrote the canonical file. The module's own doc
(`:264-266`, "the file is written back so the legacy spellings stop being carried") is
false of the code: the next mint puts one back. The lookup path still matches
(`list_for_holder` compares canonically, `:231-235`), so this is not a functional break —
it is a rule-1 break plus a false documentation claim.

Smallest correct fix: write the canonical form on the mint path too, i.e.
`holder_did: canonicalize_holder_did(holder_did),` — the same rewrite the load path
applies (and, per Rule F8, a holder DID that is not an identity form should be refused
here rather than recorded; the CLI already refuses a non-canonical holder DID at mint per
RFC-0873 v1.9 §Version History 1.8).

### F-5 (LOW) — the holder migration's documentation is false of the code

RFC-0873 §artifact table, row "capability holder registry (stoolap `holder_registry`)"
(`rfcs/accepted/networking/0873-did-string-forms-and-migration.md:396`):

> rewrite `holder_did` and `audience_did` where the value is a legacy hex form; the row's `holder_pub` supplies the key

Code (`crates/octo-cap-macaroon/src/holder_persist.rs:92-99`, `:126-131`, `:133-144`, `:266-271`):

```rust
fn legacy_hex_canonical_did(did: &str) -> Option<String> {
    match octo_ident::did_forms::parse_identity_did(did) {
        Ok(canonical) => Some(canonical.as_str().to_owned()),
        Err(_) => None,
    }
}
...
    /// An entry whose `holder_did` is not a legacy hex form has no key
    /// to re-mint from, so it is reported rather than rewritten.
    pub uncanonical_holder_dids: Vec<String>,
...
/// An entry whose `holder_did`
/// is not a legacy hex form is left untouched and reported — a scoped
/// DID is not an identity, and inventing a form for it would be a
/// guess.
```

The docs say "not a legacy hex form ⇒ left untouched **and reported**". The code says
otherwise: `parse_identity_did` succeeds for the **canonical** and the **signature**
forms, so those entries return `Some` and are _rewritten_ (to themselves) and are **not**
reported (`:150-153`); only values the vocabulary _refuses_ (the retired base32 spelling,
a scoped DID, a non-DID string) return `None` and land in `uncanonical_holder_dids`. The
helper's name `legacy_hex_canonical_did` is now a misnomer for the same reason.

The behaviour itself is defensible and matches the RFC's row (only a legacy hex value is
re-minted); the _report_ and the docs are what are wrong. Smallest fix: rename the helper
to `canonical_holder_did_or_none` (or `read_identity_did`) and reword the three doc
blocks to "an entry whose `holder_did` the vocabulary does not read as an identity form is
left untouched and reported; an entry already in the canonical or signature form is left
as it is".

### F-6 (LOW) — the peer table's doc claims a canonical store it does not keep

RFC-0873 §artifact table, row "mesh peer table (`peers.toml`)" (`:402`):

> rewrite on load — `peer_did` is canonicalized and the record re-keyed (Rule F11); **the boundary stores the canonical form**

RFC-0873 Rule F2 (`:558-561`):

> The signature form may appear only in the envelope's `from_did` and `signer_did` fields. It MUST NOT be used as an identity identifier, in an operator-facing string, in a stored record, or in a CLI argument.

Code (`crates/octo-mesh/src/peer_table.rs:226-241`, `:259-267`):

```rust
/// The stored value is the canonical form, so two spellings of one peer
/// are one record (Rule F11).
pub(crate) fn validate_peer_did(peer_did: &str) -> Result<String, MeshError> {
    let wire = octo_ident::did_forms::parse_identity_did(peer_did)
        .map_err(|e| MeshError::InvalidDidShape(format!("{peer_did}: {e}")))?;
    if wire.as_str() != peer_did { … refuse the retired hex spelling … }
    Ok(wire.as_str().to_owned())
}
```

`parse_identity_did` returns the **signature form unchanged** (RFC-0874 §A2 / TV-0874-11:
"a 42-character `did:octo:z` payload … accepted and returned unchanged; byte-indistinguishable
from a canonical DID"), so a signature-form input is stored verbatim in `peer_did` — a
value + lookup key (`:402`) — and two spellings of one peer remain two records. The
doc's "the stored value is the canonical form, so two spellings of one peer are one
record" is therefore false for exactly the form the RFC's own accepted-forms column
includes.

Note that RFC-0873 v1.9 §Version History 1.8 explicitly acknowledges this residual for
this artifact ("the table's validator accepts the signature form, so two spellings of one
peer are two records today"), so the _acceptance_ is sanctioned; the **documentation
claim** is what is false of the code. Smallest fix: reword to "The stored value is the
canonical form when the operator gave one; the signature form is byte-indistinguishable
and is stored as given — the RFC's accepted-forms column for this artifact includes it —
so two spellings of one peer can still be two records."

### F-7 (LOW) — the receipt's `subject_did` doc is false for a scoped subject

Code (`crates/octo-governance-core/src/receipt.rs:69-71`):

```rust
    /// Subject DID the attestation attests to (RFC-0010 canonical
    /// wire form).
    pub subject_did: String,
```

But `crates/octo-governance/src/attest.rs:294` returns any value the vocabulary refuses
**exactly as it is** (`Err(_) => Ok(did.to_owned())`), and the substrate's own test
records a scoped subject verbatim (`attest.rs:789-810`, `"did:octo:peer:alice"`). The
field therefore holds "RFC-0010 canonical wire form" only when the subject is an
identity form. Rule F1 (`:556-557`) requires an identity field to carry the canonical
DID; the doc must state the exception.

Smallest fix: reword to "Subject DID the attestation attests to. A subject that is an
identity form is recorded in its canonical wire form (RFC-0873 Rule F10); a subject that
is not an identity form (a scoped DID) is recorded exactly as supplied — this boundary
holds only the string (Rule F8)."

### F-8 (LOW) — the "leave it as it is" rule is applied to the signer DID too

RFC-0873 Rule F1 (`:556-557`) and Rule F8 (`:600-608`) — quoted above.

Code (`crates/octo-governance/src/attest.rs:276-294`, applied at `:379-380`):

```rust
    // - a value that is not an identity form at all is left exactly as
    //   it is. An attestation's subject may be a scoped DID, and this
    //   boundary holds only the string, so it treats such a value as
    //   unverified (Rule F8) rather than guessing a form for it.
    match octo_ident::did_forms::parse_identity_did(did) {
        Ok(canonical) => Ok(canonical.as_str().to_owned()),
        Err(octo_ident::DidError::LegacyFormExpired) => { … refuse … }
        Err(_) => Ok(did.to_owned()),
    }
```

The justification offered is about the **subject** ("an attestation's subject may be a
scoped DID"). The same rule is applied to the **signer** DID at `:380`, but
`AttestationReceipt.signer_did` _is_ an identity field ("Signer DID (active identity at
attest time)", `receipt.rs:79-80`) and it is hashed into the envelope. A signer whose
DID is not an identity form — for example the wallet's own non-32-byte fallback
`format!("did:octo:{}", hex::encode(...))` (`crates/octo-wallet/src/identity.rs:736-743`,
RFC-0873 A1.1) — is therefore recorded verbatim in an identity field and inside the
content address.

Smallest fix: keep the permissive rule for the subject, and refuse a signer DID the
vocabulary does not read as an identity form:

```rust
let subject_did_canonical = canonicalize_attestation_did(subject_did)?;   // subject may be scoped
let signer_did_canonical = canonicalize_attestation_did(&signer_did_raw)
    .map_err(|_| GovernanceError::InvalidArgument { reason: format!("{signer_did_raw}: the signer DID is not a recognized identity form") })?;
```

### F-9 (LOW) — the new 42-character vector tests the implementation, not the RFC

RFC-0874 TV-0874-11 (`rfcs/accepted/networking/0874-did-forms-are-told-apart-by-shape.md`, §Test Vectors):

> TV-0874-11 — the amended second branch's superset.
> a 42-character "did:octo:z" payload is accepted and returned unchanged
> (the codec's own parse rejects it with InvalidLength), and it is
> byte-indistinguishable from a canonical DID, so a boundary that cannot
> distinguish them MUST NOT record it as an identity.

RFC-0873 §A2 (`:300-306`):

> **A canonical DID is not always accepted by the codec's `parse`.** … a 32-byte base58btc payload is 42–44 characters: it is 42 when the encoded number is small enough … a boundary that validates with `CanonicalCodec::parse` rejects about one key in 256.

Code (`crates/octo-mesh/tests/peer_persistence.rs:196-236`):

```rust
/// A canonical DID whose payload is **42** characters is accepted.
#[test]
fn a_canonical_did_with_a_42_character_payload_is_accepted() {
    ...
    // The canonical and signature forms are byte-indistinguishable, and
    // a signature-form payload is the **key** itself — so a key whose
    // leading bytes are small gives a 42-character payload directly.
    let mut key = [0u8; 32];
    key[0] = 0; key[1] = 1; key[2] = 2;
    let did = octo_ident::did_forms::signature_did_from_key(&key).as_str().to_owned();
    let seed = 0u16;
    ...
    add_peer(&did, &uri, home, 1).expect("a canonical DID is accepted whatever its payload length");
    let peers = list_peers(&PeerFilter::default(), home).unwrap();
    assert_eq!(peers[0].peer_did, did);
```

The fixture is the **signature form** (`signature_did_from_key`), not a canonical DID, so
the vector does not exercise the RFC's case (a canonical DID whose payload happens to be
42 characters) — the test's own comment says so. It therefore pins the implementation's
behaviour (a signature-form value is accepted **and recorded** as the peer's identity)
rather than the RFC's property. Two smaller points: the vestigial `let seed = 0u16;`
exists only to appear in an assertion message, and the vector asserts `peers[0].peer_did
== did`, i.e. that the boundary _records_ an indistinguishable value as an identity —
the very thing TV-0874-11 warns about ("a boundary that cannot distinguish them MUST NOT
record it as an identity"), which the RFC-0873 v1.9 §Version History 1.8 residual
sanctions for this artifact but the test does not acknowledge.

Smallest fix: build the fixture from `canonical_did_from_key` over a key whose canonical
payload is 42 characters (search a fixed seed range and assert the length), and either
drop the `seed` variable or use it in the search.

### F-10 (LOW) — missing negative vectors

Nothing in the changed set asserts:

- the attestation's **new** refusal branch (`attest.rs:286-292`, the retired base32
  spelling) — the only new behaviour in the attestation path has no test, and no test
  asserts that the ledger is untouched after the refusal (`attest.rs:458` is not reached);
- that the **peer add path refuses the retired hex spelling** (the load path accepts and
  rewrites it — `peer_persistence.rs:133-171` covers only the load side);
- the binding store's **re-key** at all (no test in `crates/octo-role/src/select.rs`
  exercises `BindingStore::get`'s legacy branch, consistent with F-2's reachability
  analysis);
- **two bindings for one operator under two spellings** (the case RFC-0873's own
  adversary table rates HIGH, "One operator holding two bindings");
- a **scoped operator DID** refused by `BindingStore::upsert`.

---

## 3. Verified clean

- **The fallible write is propagated.** `crates/octo-role/src/select.rs:279`
  (`store.upsert(binding.clone())?;`) propagates `RoleError::SigningFailed`; the only
  other writer of a `BindingStore` is the CLI, which derives the operator DID from the
  signer (`crates/octo-cli/src/commands/role.rs:182`, `let operator_did = signer_arc.did();`).
  No caller swallows the refusal, and no caller maps it to "not registered": `get` returns
  `None` only for a DID the vocabulary cannot read (`:97`), and the CLI's `select` path
  surfaces `RoleError` (`role.rs:254`).
- **The operator DID is canonicalized before the Rule F4 comparison and before the body
  is hashed** (`crates/octo-role/src/select.rs:197-216`, `:254-262`), so the signed body
  and `role_binding_hash` are computed over the canonical DID — Rule F10 satisfied on the
  write path.
- **The peer table's add path matches RFC-0873 v1.9's accepted-forms column** for this
  artifact: canonical form accepted, signature form accepted (byte-indistinguishable),
  retired hex refused with a diagnostic naming the retired form, retired base32 refused
  by the vocabulary (`crates/octo-mesh/src/peer_table.rs:242-270`; RFC-0873 §Version
  History 1.8: "the operator-facing add path keeps the RFC's accepted-forms column for
  that artifact — the canonical form or the signature form, never the retired hex
  spelling").
- **The load path re-keys a legacy row** (Rule F11) and the mesh test proves two
  spellings of one peer are one record
  (`crates/octo-mesh/tests/peer_persistence.rs:133-171`).
- **The attestation's envelope is hashed over the canonical DIDs** and `attestation_id` is
  the BLAKE3 of that canonical envelope (`crates/octo-governance/src/attest.rs:405-412`);
  the old-to-new mapping carries the old content address computed over the old envelope
  (`:418-437`); the receipt is appended only after every check passes (`:458`), so a
  refusal leaves the ledger untouched.
- **The receipt's `did_migration` documentation is accurate** about the wallet signer:
  `IdentityKey::did()` returns the canonical form for a 32-byte key
  (`crates/octo-wallet/src/identity.rs:736-743`), so a wallet-signed attestation records
  `None` (`crates/octo-governance/src/attest.rs:418`, `receipt.rs:88-107`).
- **The holder registry's lookup compares canonically**
  (`crates/octo-cap-macaroon/src/holder_persist.rs:231-235`), so an entry left untouched
  by the migration still matches its holder, and the migration is idempotent (an entry
  already in the canonical form maps to itself).
- **The holder registry's base32 behaviour matches RFC-0873**: a retired base32 holder DID
  is left untouched and reported (`holder_persist.rs:145-158`), which is what the
  artifact-table row prescribes for an entry that is not a legacy hex form; the
  comparison path reads it as "no holder" (fail-closed), so it cannot match a holder.

---

## 4. Commands run and their exact results

```
$ git -C /home/mmacedoeu/_w/ai/cipherocto show --stat b1eda491 a9ec015b
(b1eda491 fix(0873b): read DIDs with the tree's own vocabulary, not a second copy
   crates/octo-cap-macaroon/src/holder_persist.rs   | 22 +++--
   crates/octo-governance-core/src/receipt.rs         | 20 ++--
   crates/octo-governance/src/attest.rs               | 42 ++++++++--
 a9ec015b fix(0873c): re-key the DID-keyed boundaries with the substrate's vocabulary
   crates/octo-mesh/src/peer_table.rs | ...
   crates/octo-mesh/tests/peer_persistence.rs | ...
   crates/octo-role/src/select.rs | ...)
```

(the exact stat output is reproduced by the command itself; it lists the six in-scope
files and nothing else)

```
$ cargo test -p octo-role -p octo-mesh -p octo-governance -p octo-cap-macaroon
   test result: ok. 432 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 242.26s   (octo-cap-macaroon lib)
   test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s      (octo-role lib)
   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s      (octo-mesh lib)
   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s      (octo-mesh tests/peer_persistence.rs)
   test result: ok. 52 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s      (octo-governance lib)
   test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s      (octo-cap-macaroon tests/bundle_v2_tv.rs)
   test result: ok. 22 passed; 0 failed; ... (tv_0957_verify_time.rs)
   test result: ok.  7 passed; 0 failed; ... (tv_c1_verify_time.rs)
   test result: ok.  3 passed; 0 failed; ... (tv_cf_dqa_hex_round_trip.rs)
   test result: ok.  5 passed; 0 failed; ... (tv_cf_hex_arm_acceptance.rs)
   test result: ok.  6 passed; 0 failed; ... (tv_cf_hex_id_32_round_trip.rs)
   test result: ok.  1 passed; 0 failed; ... (tv_cf_newtype_default_serde.rs)
   test result: ok.  4 passed; 0 failed; ... (tv_cf_payment_canonical_projection.rs)
   Doc-tests: octo_governance 0 passed / 1 ignored; others 0 tests
```

No failures, no warnings emitted by the build.

No `cargo fmt`, no `git add/commit/push/rm`, no file created or deleted inside the
repository; `scripts/validate_cites.sh` was not run.

---

## 5. Summary

No HIGH finding survived verification. The highest-severity surviving finding is
**F-1 (MEDIUM)**: RFC-0873 TV-0873-8 states that "a binding produced from that input
MUST record the canonical DID `canonical_did_from_key(pk)`, or be rejected", but
`BindingStore::upsert` (`crates/octo-role/src/select.rs:60-68`) records exactly the value
`parse_identity_did` returned unchanged — which, for a signature-form DID, is the
signature form — in the binding's `operator_did` identity field and in the store's lookup
key, in direct violation of TV-0873-8 and Rule F8 ("MUST NOT store it in an identity
field"), and its own doc comment presents the deviation as the rule. The remaining
MEDIUM findings are F-2 (the binding store's re-key is nondeterministic, leaves the loser
behind and lets a later lookup overwrite the already re-keyed binding, and rewrites
neither the stored `operator_did` nor `role_binding_hash`, contrary to RFC-0873's
"role binding" artifact row, Rule F1 and Rule F10 — currently latent, because the
in-process store cannot hold a legacy-spelled binding), F-3 (the peer table's migration
abort fails the whole read, so the table is left unreadable instead of "unmigrated and
readable in its pre-migration form", RFC-0873 §Data Migration Mechanism item 5 and
§Recovery), and F-4 (`register_mint` writes the raw token holder DID back into the
persisted registry, putting a retired spelling into an identity field right after the
migration persisted the canonical file, contrary to Rule F1). Six LOW findings cover
false documentation in the holder migration, the peer table, and the attestation receipt,
the signer-DID half of the attestation's permissive rule, the new 42-character test
vector (which exercises the signature form, not the RFC's canonical form), and the
missing negative vectors.
