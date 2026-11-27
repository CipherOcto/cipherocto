# ORR Family R1 — Identity Forms / DID vocabulary layer (adversarial, read-only)

Repo: `/home/mmacedoeu/_w/ai/cipherocto`, branch `next`, HEAD `cd6a8610`.
Oracle: RFC-0872, RFC-0873 (`rfcs/accepted/networking/0873-did-string-forms-and-migration.md`),
RFC-0874 (`rfcs/accepted/networking/0874-did-forms-are-told-apart-by-shape.md`).
No repository file was modified, created or deleted. `scripts/validate_cites.sh` was **not** run.

## 1. Findings table

| id  | severity | file:line                                                                      | RFC section                                                                     | one-line statement                                                                                                                                                                                                                                                       |
| --- | -------- | ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F1  | HIGH     | `crates/octo-ident-storage/src/did_registry.rs:623` (`register_in_chain`)      | RFC-0873 Rule F7 + §A5                                                          | The chain-scoped registry write path performs **no** A5 check, so a key can be registered under two identities on any non-default chain.                                                                                                                                 |
| F2  | MEDIUM   | `crates/octo-ident-storage/tests/rich_document.rs:74` (and 6 sibling tests)    | RFC-0873 §A5                                                                    | The A5 check is live and correct, but the storage test fixtures register a hash unrelated to the stored key → **7 tests fail** (`register: HashMismatch`); the tree's test suite is red.                                                                                 |
| F3  | MEDIUM   | `crates/octo-governance/src/vote.rs:391`, `crates/octo-role/src/select.rs:133` | RFC-0874 amended Rule F4 + Phase 2                                              | Both callers use the **infallible** `identity_dids_equal`; RFC-0874 Phase 2 assigns these two files the fallible comparison, so an unreadable DID is reported as "a different identity" instead of an error.                                                             |
| F4  | MEDIUM   | `crates/octo-ident/src/did_forms.rs:641` (test body)                           | RFC-0874 TV-0874-8                                                              | TV-0874-8 is labelled "end to end" but is a vocabulary-only test; the two end-to-end halves it names (governance vote path, role-selection path) have no test anywhere in the tree.                                                                                      |
| F5  | LOW      | `crates/octo-ident/src/lib.rs:209-210`                                         | RFC-0874 §A2 (shape, not prefix)                                                | `DidError::UnrecognizedShape`'s doc and text describe _prefix_ discrimination ("expected did:octo: prefix") — the discrimination RFC-0874 forbids — and the text is wrong for the common case (a scoped `did:octo:…` string has the prefix and still gets that message). |
| F6  | LOW      | `crates/octo-ident/src/registry.rs:16,23,25,29,35`                             | RFC-0873 §Key Files to Modify (`crates/octo-ident-storage/src/did_registry.rs`) | The module doc still says `StoolapDidRegistry` lives in `quota-router-storage`; it lives in `crates/octo-ident-storage/src/did_registry.rs`, and the file `crates/quota-router-storage/src/stoolap_did_registry.rs` does not exist.                                      |
| F7  | LOW      | `crates/octo-ident/src/did_forms.rs:27`                                        | RFC-0874 §A2 (amended), second branch                                           | Module doc says the canonical/signature payload is "43–44 character"; the amended branch accepts 42–44 (the code's own `did_forms.rs:132` says so).                                                                                                                      |
| F8  | LOW      | `crates/octo-identity-resolver-node/tests/resolve_with_chain.rs:53-63`         | RFC-0873 Rule F7 + §A5                                                          | A third `DidRegistry` implementation (test mock) overrides `register_in_chain` and stores a `(hash, public_key)` pair with no A5 check at all.                                                                                                                           |

## 2. Findings in full

### F1 — HIGH — `StoolapDidRegistry::register_in_chain` omits the Rule F7 / A5 check

**Code** — `crates/octo-ident-storage/src/did_registry.rs:623-628` (and the whole body through
`:708`):

```rust
    fn register_in_chain(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
        doc: DidDocument,
    ) -> Result<(), octo_ident::DidRegistryError> {
        let chain_bytes = chain_id_to_canonical_bytes(chain_id)?;
        // Borsh-encode rich-document fields (same as single-chain path).
        ...
        // SELECT existing row on (canonical_hash, chain_id) composite.
```

No `hash_key_pair_is_consistent` call anywhere in the function. Contrast the single-chain
write path, `crates/octo-ident-storage/src/did_registry.rs:337-348`:

```rust
    fn register(
        &self,
        canonical_hash: &[u8; 32],
        doc: DidDocument,
    ) -> Result<(), octo_ident::DidRegistryError> {
        // A5 (RFC-0873 Rule F7): the canonical hash MUST be the mint of the
        // document's public key. ...
        if !octo_ident::registry::hash_key_pair_is_consistent(canonical_hash, &doc.public_key) {
            return Err(octo_ident::DidRegistryError::HashMismatch);
        }
```

The trait's default (`crates/octo-ident/src/registry.rs:234-241`) forwards `register_in_chain`
to `register`, so the check is inherited by every impl that does **not** override it. The
storage impl overrides it and drops the check.

**RFC** — RFC-0873, Rule F7:

> **Rule F7 — one key, one identity.** A registry that stores a DID and the
> public key behind it MUST verify the A5 check on write, so that one key
> cannot be registered under two spellings.

and RFC-0873 §A5:

> a registry that stores both a canonical hash and a public key MUST verify:
> mint(public_key).hash == stored_hash
> OR
> public_key == stored_hash # RFC-0010's cutover placeholder shape
>
> A DID whose hash is neither the mint of the stored key nor the key itself is
> rejected. Without this check a key can be registered twice — once under its
> canonical DID and once under a Signature DID whose payload is the key itself
> — and the registry would hold two identities for one key (Rule F7).

**Why they disagree.** `register_in_chain` is a write path of a registry that stores both a
canonical hash and the public key behind it. It performs no A5 verification, so on any
chain namespace it accepts `(arbitrary_hash, doc.public_key)` and persists the pair. The
exact attack RFC-0873 A5 names — registering one key under its canonical DID and under a
second hash — is available on the chain-scoped path. The property RFC-0873 A5 states
("Without this check a key can be registered twice … the registry would hold two identities
for one key") is broken for every chain other than the default one.

Mitigating fact, stated plainly: no production caller of `register_in_chain` exists today
(`grep -rn "register_in_chain" crates/ --include=*.rs` returns only the trait default, this
override, and tests). The exposure is latent, not currently reachable from a handler. That
does not make the rule satisfied: this is the crate the RFC names as the owner of the check
(`crates/octo-ident-storage/src/did_registry.rs` — RFC-0873 §Key Files to Modify, and §Phase 1
"the identity registry's Rule F7/A5 write check"), and the trait's own contract
(`crates/octo-ident/src/registry.rs:113-125`, `:144-149`) says an implementation MUST verify
the pair on write.

**Smallest correct fix.** Insert the same two lines at the top of `register_in_chain`:

```rust
        if !octo_ident::registry::hash_key_pair_is_consistent(canonical_hash, &doc.public_key) {
            return Err(octo_ident::DidRegistryError::HashMismatch);
        }
```

(Alternatively, delete the override and let the trait default forward to `register` — but the
override exists for the chain-scoped SQL, so the check must be added, not the override removed.)

### F2 — MEDIUM — storage test fixtures violate A5; 7 tests fail

**Code** — `crates/octo-ident-storage/tests/rich_document.rs:18-40, 69-81`:

```rust
fn sample_hash(seed: u8) -> [u8; 32] { ... }        // seed + i
fn sample_pk(seed: u8) -> [u8; 32] { ... }          // seed + 3*i
fn rich_doc(seed: u8) -> DidDocument {
    DidDocument { public_key: sample_pk(seed), ... }
}
...
    let hash = sample_hash(0x10);
    let doc = rich_doc(0x10);
    reg.register(&hash, doc.clone()).expect("register");
```

The hash and the key are two unrelated byte patterns, so the A5 check (correctly) rejects the
pair.

**Observed result** (`cargo test -p octo-ident -p octo-ident-storage`):

```
---- register_resolve_round_trip_preserves_rich_fields stdout ----
thread 'register_resolve_round_trip_preserves_rich_fields' panicked at crates/octo-ident-storage/tests/rich_document.rs:74:38:
register: HashMismatch
...
test result: FAILED. 7 passed; 7 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

Failing: `listed_documents_carry_their_verification_methods`,
`listed_documents_report_per_key_revocation`, `migrated_document_still_resolves_with_a_verification_method`,
`register_resolve_round_trip_preserves_rich_fields`, `register_upsert_overwrites_rich_fields`,
`register_with_max_service_endpoints`, `register_with_max_verification_methods`.

**RFC** — RFC-0873 §A5 (quoted in F1): "A DID whose hash is neither the mint of the stored key
nor the key itself is rejected."

**Why they disagree.** The _code_ is right; the _fixtures_ are wrong. The A5 check is a MUST
and it is enforced (that is why the tests fail). The defect is that the storage crate's test
suite was not updated when the check landed: the fixtures encode a pair RFC-0873 §A5 forbids,
so the crate ships with a red test suite. A red suite also masks the F1 gap: the one place
where the A5 rule is exercised is a test that fails for an unrelated reason.

**Smallest correct fix.** Derive the stored hash from the key in the fixtures, e.g.

```rust
let pk = sample_pk(0x10);
let hash = octo_ident::CanonicalCodec::mint(&pk).hash;
let doc = rich_doc(0x10);   // with public_key = pk
```

(or set `public_key = hash`, the placeholder shape A5 also accepts). Every one of the seven
tests needs the same treatment.

### F3 — MEDIUM — the two Phase-2 callers use the infallible comparison

**Code** — `crates/octo-governance/src/vote.rs:391`:

```rust
    if !octo_ident::did_forms::identity_dids_equal(voter_did, &signer_did) {
```

and `crates/octo-role/src/select.rs:133`:

```rust
    if !octo_ident::did_forms::identity_dids_equal(&signer_did, &operator_did) {
```

**RFC** — RFC-0874, amended Rule F4:

> The comparison is **fallible** (§A3): an unreadable DID is an error, not "a different identity".
> The infallible form (`identity_dids_equal`) maps that error to "not the same identity", and
> a boundary that must tell the two apart uses the fallible form.

and RFC-0874 §Implementation Phases, Phase 2 — the callers:

> - `crates/octo-governance/src/vote.rs` and `crates/octo-role/src/select.rs`: use the
>   fallible comparison where they read first, so a DID they cannot read is an explicit
>   error rather than a comparison's false — keeping Rules F4 and F11 together on the vote
>   path.

**Why they disagree.** These two files are named, by name, in the RFC's Phase 2, and they use
the wrapper instead of the fallible form. The behaviour is reachable: RFC-0873 §A1.1 says
`CapabilitySigner::did()` returns the canonical DID only "when `public_key_bytes()` is 32
bytes. For any other width it returns the retired hex form the signer already reports today",
and RFC-0873 A1.1 adds "the caller MUST treat that value as unverified (Rule F8)". The
retired hex spelling of a non-32-byte key is not 64 hex characters, so the vocabulary cannot
read it (`crates/octo-ident/src/did_forms.rs:86-88` requires exactly 64) — the DID is
unreadable, and `identity_dids_equal` collapses that into "not the same identity", i.e. the
caller reports "wrong signer" where the truth is "unreadable signer DID". That is precisely
the distinction the fallible form exists to keep.

**Smallest correct fix.** Use `identity_dids_equal_checked` at both sites and map its `Err`
to the caller's existing "unreadable DID" error instead of to the "mismatch" error:

```rust
    match octo_ident::did_forms::identity_dids_equal_checked(voter_did, &signer_did) {
        Ok(true) => {}
        Ok(false) => return Err(/* existing mismatch error */),
        Err(e) => return Err(/* unreadable DID error naming e */),
    }
```

### F4 — MEDIUM — TV-0874-8 is not implemented at the layer it names

**Code** — `crates/octo-ident/src/did_forms.rs:641-660`:

```rust
    /// TV-0874-8 — the regression that motivated this RFC, end to end: a key
    /// whose first byte is `0xb0` has an unmarked legacy spelling that begins
    /// `did:octo:b`, and it reads.
    #[test]
    fn tv_0874_8_the_b0_regression_reads_in_the_unmarked_legacy_spelling() {
        let key = key_with_first_byte(0xb0);
        let legacy = legacy_unmarked_hex_did_from_key(&key);
        ...
        assert_eq!(parse_identity_did(&legacy).unwrap(), canonical_did_from_key(&key));
```

**RFC** — RFC-0874 §Test Vectors:

> TV-0874-8 — the regression that motivated this RFC, end to end.
> key = 0xb0 ++ 0x00 * 31
> legacy = "did:octo:" ++ hex(key) # starts "did:octo:b"
> the governance vote path reads the voter DID without error
> the role-selection path reads the operator DID without error

and RFC-0874 §Implementation Phases, Phase 1: "Tests: TV-0874-1 … TV-0874-11, including the
256-first-byte property test."

**Why they disagree.** The vector has three parts; the implemented test has one (the
vocabulary read). The two named end-to-end halves are untested: `grep -rn "0xb0" crates/octo-governance crates/octo-role crates/octo-protocol --include=*.rs` returns nothing. The doc comment claims "end to end" for a test that never leaves the vocabulary module — the label is false, and the vector's actual subject (the vote path and the role-selection path reading a `did:octo:b…` DID without error) is unpinned. The _behaviour_ is present in the code (`crates/octo-governance/src/vote.rs:483` and `crates/octo-role/src/select.rs:320` both go through `parse_identity_did`), but an unpinned behaviour is not a pinned one, and the RFC's Phase 1 asks for the vector.

**Smallest correct fix.** Add one test per named half — e.g. in `crates/octo-governance`:
a voter DID spelled as the unmarked legacy hex of a key whose first byte is `0xb0` must be
read by the vote path without error, and symmetrically in `crates/octo-role` for the operator
DID — and rename/retitle the octo-ident test as the vocabulary-level half (or leave it and add
the two). Related: TV-0874-9 (F4/F11 coupling on the vote path) has no test in the tree;
its subject (write-time canonicalization of the receipt's `voter_did`, RFC-0873 §Phase 3) is
not yet due, so that one is recorded as an observation, not a finding.

### F5 — LOW — `UnrecognizedShape`'s doc and text describe prefix discrimination

**Code** — `crates/octo-ident/src/lib.rs:208-211`:

```rust
pub enum DidError {
    /// Prefix did not match `did:octo:z` / `did:octo:b` / accepted legacy form.
    #[error("unrecognized DID shape: expected did:octo: prefix")]
    UnrecognizedShape,
```

**RFC** — RFC-0874 §A2 (amended): "The discrimination is a **prefix** where it has to be a
**shape**, and a prefix catches strings it was never aimed at." RFC-0874 §A3 note (amended
error handling) only requires the retired form to be distinguishable, which it is — but the
variant's own documentation now teaches the discrimination method RFC-0874 forbids, and the
runtime text is wrong for the most common rejection: `parse_identity_did("did:octo:determinism-abc")`
and `parse_identity_did("did:octo:z" ++ <bad payload>)` both yield _"unrecognized DID shape:
expected did:octo: prefix"_ although the string does carry the `did:octo:` prefix.

**Smallest correct fix.** Change the doc to describe the shape test and the text to
`"unrecognized DID shape"` (or "…: expected a canonical, signature, or legacy hex DID").

### F6 — LOW — stale `quota-router-storage` provenance in the registry module doc

**Code** — `crates/octo-ident/src/registry.rs:14-18, 22-29, 34-37`:

```rust
//! back-compat per `docs/architecture/design-principles.md` §Stable
//! Abstractions Principle — existing impls (`InMemoryDidRegistry`)
//! continue to compile unchanged. Production storage
//! (`StoolapDidRegistry` in `quota-router-storage`) overrides
//! both methods with chain-aware SQL that filters on the
//! `chain_id` BLOB column.
...
//! This trait lives in `octo-ident` (Layer B). The `StoolapDidRegistry`
//! impl lives in `quota-router-storage` (Layer B-adjacent). ...
```

**RFC / code truth** — RFC-0873 §Key Files to Modify names
`crates/octo-ident-storage/src/did_registry.rs` as the file that carries "Rule F7/A5: the
registry verifies the mint of the stored key against the stored hash and rejects the write
otherwise". The impl is at `crates/octo-ident-storage/src/did_registry.rs:336`; there is no
`crates/quota-router-storage/src/stoolap_did_registry.rs` (the directory listing confirms it).

**Why they disagree.** The doc points a reader at a crate that cannot hold the impl (the same
paragraph argues `quota-router-storage` cannot depend on `octo-ident`) and at a file that does
not exist. It also states the layer placement wrong ("Layer B-adjacent" for
`octo-ident-storage`, and the doc's own dependency rationale — "breaking what would otherwise
be a cyclic crate dependency" — is stale now that the storage crate depends on `octo-ident`).

**Smallest correct fix.** Replace the four `quota-router-storage` references with
`octo-ident-storage` and the correct file path.

### F7 — LOW — module doc states "43–44 character payload"

**Code** — `crates/octo-ident/src/did_forms.rs:26-28`:

```rust
//! The canonical and the signature form are **syntactically identical** — same
//! prefix, same 43–44 character payload.
```

**RFC** — RFC-0874 §A2 (amended), branch 2: "`wire_to_raw` accepts the full 42-44 character
range, where the codec's own `parse` requires 43-44 and rejects the ~1-in-256 canonical DID
whose payload is 42 characters". The code's own function doc (`did_forms.rs:132`) says
"42–44 character base58btc payload", so the module doc contradicts its own module.

**Smallest correct fix.** "same 42–44 character payload".

### F8 — LOW — a third `DidRegistry` implementation stores pairs with no A5 check

**Code** — `crates/octo-identity-resolver-node/tests/resolve_with_chain.rs:53-63`:

```rust
    fn register_in_chain(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
        doc: DidDocument,
    ) -> Result<(), octo_ident::DidRegistryError> {
        self.inner
            .write()
            .insert((chain_id.to_string(), *canonical_hash), doc);
        Ok(())
    }
```

**RFC** — RFC-0873 Rule F7 ("A registry that stores a DID and the public key behind it MUST
verify the A5 check on write") and the trait's own MUST at
`crates/octo-ident/src/registry.rs:113-125`.

**Why they disagree.** The mock stores a `(canonical_hash, public_key)` pair with no
verification — and the fixture it registers (`sample_hash(0x42)` with `public_key:
sample_hash(0x10)`) is exactly the inconsistent pair RFC-0873 §A5 forbids, so the mock
encodes a shape the production registry rejects. It is test-only code, so the severity is
LOW; but it is the third implementation of the trait and it demonstrates F1's shape: an
override of `register_in_chain` that silently drops the check.

**Smallest correct fix.** Add the same `hash_key_pair_is_consistent` guard (and use a
consistent fixture pair).

## 3. VERIFIED CLEAN

**Shape-vs-prefix discrimination (`parse_identity_did`, RFC-0874 §A2).** `crates/octo-ident/src/did_forms.rs:154-189`
implements RFC-0874's four branches in the RFC's order: legacy hex first (`:160`, keyed on
`legacy_hex_did_to_key`, whose payload rule is _length + hex alphabet_, not prefix —
`did_forms.rs:80-96`, `rest.len() != 64` at `:86`, lowercase-only `hex_nibble` at `:252-258`),
then the `did:octo:z` branch via `wire_to_raw` (`:170-175`), then the retired base32 shape
(`:184-186`), then `UnrecognizedShape` (`:188`). The first branch therefore catches the
unmarked legacy spelling whose payload begins `b` (key first byte `0xb0..=0xbf`) — the
collision RFC-0874 §A2's note names. `crates/octo-ident/src/did_forms.rs:483-501` (TV-0874-1)
proves it for all 256 first bytes, both spellings; `:535-556` (TV-0874-3) does the same for
the comparison. No prefix test runs before the shape test anywhere in the vocabulary layer.

**The retired base32 form and its own diagnostic.** `crates/octo-ident/src/did_forms.rs:201-217`
implements RFC-0874 §A2 branch 3 exactly, including the terminal-character rule (`suffix[51]`
must be `a` or `q`, `:216`) and the RFC 4648 §6 lowercase no-padding alphabet
(`crates/octo-ident/src/lib.rs:246`, the alphabet constant; used at `did_forms.rs:212`). The
refusal uses `DidError::LegacyFormExpired` and only that variant (`:185`), so a caller can
tell a retired form from a malformed string; the near-miss is `UnrecognizedShape`
(`did_forms.rs:523-532`, TV-0874-2, both terminal characters covered). `LegacyFormExpired` is
returned by the vocabulary for **exactly one shape** — grep of `LegacyFormExpired` across
`crates/` shows the vocabulary's only site is `did_forms.rs:185` (plus the codec's own
post-window bare-form refusal at `crates/octo-ident/src/lib.rs:429`, which is RFC-0010's
Layer A codec surface, not the vocabulary).

**The fallible comparison (RFC-0874 §A3).** `crates/octo-ident/src/did_forms.rs:229-233` is
byte-for-byte the RFC's pseudocode (`ca = parse_identity_did(a)?; cb = parse_identity_did(b)?; return ca == cb`),
and `:247-249` is the RFC's wrapper (`unwrap_or(false)`). The three outcomes are distinguished:
`Ok(true)` / `Ok(false)` / `Err(DidError)`. The infallible form's mapping of an unreadable
DID to `false` is **documented behaviour**, not an accident — `did_forms.rs:242-245` says
"an unreadable DID compares as 'not the same identity', and the error is dropped. It is
`identity_dids_equal_checked` with that error mapped to `false`", which is exactly what
RFC-0874 §A3 prescribes ("The infallible form (`identity_dids_equal`) maps that error to 'not
the same identity'"). TV-0874-6 (`:592-604`) and TV-0874-7 (`:605-640`) pin both forms.

**Rule F3 ownership (the artifact owner refuses; the vocabulary only reads).** RFC-0874's
amended Rule F3: "The vocabulary layer's obligation is only to read the form correctly …
Whether a legacy hex form is still acceptable at a particular boundary is the artifact
owner's decision … and it is discharged there." The vocabulary implements precisely that:
`crates/octo-ident/src/did_forms.rs:140-142` states it ("this function answers 'can this be
read', not 'may this be accepted here'"), and the refusal lives at the boundary —
`crates/octo-protocol/src/dispatch.rs:611-631` refuses the retired base32 spelling with a
diagnostic that names it, and the retired legacy hex spellings, with its own diagnostic, and
compares raw bytes afterwards (`:591-599`, "The comparison is on the **raw bytes** of the
slot … **before any canonicalization**"), which is the RFC-0876 requirement the RFC-0874
amendment points at. Pinned by `crates/octo-protocol/tests/tv_0876_named_recipient.rs:151-156`
(TV-0876-7) and `:195-200` (TV-0876-10).

**Rule F4 (canonical comparison).** No raw-string DID comparison exists in the in-scope
crates: grepping `did ==` / `== …did` / `holder_did ==` across `crates/octo-ident/src` and
`crates/octo-ident-storage/src` returns nothing. Every identity comparison in the tree goes
through `identity_dids_equal*`, which canonicalizes both sides
(`crates/octo-ident/src/did_forms.rs:229-233`). The one place that deliberately compares raw
bytes is the envelope's named-recipient slot, which RFC-0874 does not cover (it is RFC-0876's
G5.18 raw-byte rule) and which the code documents as such
(`crates/octo-protocol/src/dispatch.rs:591-599`).

**Rule F7 / A5 in the two production registries.** `crates/octo-ident/src/registry.rs:113-125`
implements A5 exactly, including the placeholder second accepted pair
(`canonical_hash == public_key`, the RFC-0010 cutover shape A5 sanctions). It is enforced on
the in-memory write path (`crates/octo-ident/src/in_memory_did_registry.rs:54-56`, returning
`DidRegistryError::HashMismatch`) and on the storage single-chain write path
(`crates/octo-ident-storage/src/did_registry.rs:346-348`). The in-memory impl does not
override `register_in_chain`, so it inherits the trait default
(`crates/octo-ident/src/registry.rs:234-241`) and therefore the check. (F1, F8: the storage
override and the test mock do not.)

**The deprecated producers.** `legacy_marked_hex_did_from_key`
(`crates/octo-ident/src/did_forms.rs:98-105`) and `legacy_unmarked_hex_did_from_key`
(`:107-114`) carry exactly the deprecation note RFC-0873 §The vocabulary API prescribes
(`#[deprecated(note = "retired by RFC-0873; use canonical_did_from_key")]`, RFC-0873:346/351)
and the doc line "Producers MUST NOT call this (Rule F3)". **No caller outside the test
module exists**: `grep -rn "legacy_marked_hex_did_from_key\|legacy_unmarked_hex_did_from_key"
--include=*.rs` returns only `did_forms.rs` itself and its own tests (which are marked
`#![allow(deprecated)]` with the reason at `did_forms.rs:262-264`). RFC-0873 Rule F3's
"No producer emits a legacy hex DID" therefore holds in this tree. Also verified: RFC-0873's
"removed (not deprecated)" pair `octo_cap_macaroon::signer::did_from_pubkey` /
`pubkey_from_did` does not exist in the tree (grep finds no such symbol; the crate's
signer module exposes only the private `legacy_hex_did` fallback at
`crates/octo-cap-macaroon/src/signer.rs:131-138`, reachable only through
`CapabilitySigner::did()`'s non-32-byte fallback, exactly as RFC-0873 A1.1 requires).

**The delegations RFC-0873 prescribes.** `octo_protocol::node::canonical_did_from_key`
(`crates/octo-protocol/src/node.rs:485-487`) and `signature_did_from_key` (`:472-474`) are
one-line delegations to `octo_ident::did_forms`, as RFC-0873 §The vocabulary API requires
("their bodies become one-line delegations to `octo_ident::did_forms`").
`identity_dids_equal_checked` is exported at the crate root (`crates/octo-ident/src/lib.rs:36-37`),
as RFC-0874 Phase 1 requires ("`crates/octo-ident/src/lib.rs`: export the new function. **No
new error variant.**" — and indeed no new variant was added; `LegacyFormExpired` pre-exists at
`crates/octo-ident/src/lib.rs:230`).

**The holder registry's DID handling.** RFC-0873 §stored-DID inventory classifies the stoolap
`holder_registry`'s `holder_did` as a **value** (not a lookup key) whose migration "rewrite[s]
`holder_did` and `audience_did` where the value is a legacy hex form; the row's `holder_pub`
supplies the key", and it lists no boundary rejection for that table. The implementation
matches the classification: `crates/octo-ident-storage/src/holder_registry.rs:64-80` stores the
value as given and every lookup is by `cap_root_hash` / ask id (`:204`, `:225`, `:250`) — never
by a DID — so Rule F11 does not attach to it and no raw-DID comparison exists. The _rewrite_
itself is Phase 2 work (RFC-0873 §Implementation Phases: "the **stoolap holder registry**
(`crates/octo-ident-storage/src/holder_registry.rs`) holder and audience DID rewrite",
mission `0873b`) and is not present in the tree; that is recorded as an observation below, not
as a finding, because the RFC assigns it to a later phase.

**Deprecated-producer hygiene.** `crates/octo-ident/src/did_forms.rs:262-264` documents why the
tests call the retired producers on purpose.

## 4. SPEC OBSERVATIONS

1. **RFC-0874's code citations are stale relative to the tree.** The RFC cites
   `crates/octo-ident/src/did_forms.rs:147` for the `InvalidLength`/`InvalidEncoding` → `UnrecognizedShape`
   mapping (the mapping is now at `did_forms.rs:174`); `crates/octo-ident/src/did_forms.rs:243`
   for the signature-form inequality test (now `:325`); `crates/octo-ident/src/did_forms.rs:345-362`
   for the base32 helper (the helper is `base32_lc_nopad_decode` in
   `crates/octo-ident/src/lib.rs:441-459`, not in `did_forms.rs`); and
   `crates/octo-ident/src/lib.rs:228-230` for `LegacyFormExpired` (the variant is at `lib.rs:230`,
   the `#[error]` attribute at `:229`). The _behaviour_ the RFC cites is present at the cited
   places; only the line numbers have drifted. This is an RFC-side defect, not a code defect.
2. **RFC-0874 Phase 1 asks for "Tests: TV-0874-1 … TV-0874-11", but TV-0874-9 and TV-0874-10
   are implemented nowhere in the tree** (TV-0874-1…8 and 11 are in
   `crates/octo-ident/src/did_forms.rs:483, 503, 535, 557, 576, 592, 605, 662`).
   TV-0874-10's _subject_ is in fact discharged by the protocol artifact's own vectors
   (`crates/octo-protocol/tests/tv_0876_named_recipient.rs:151, 195`), and TV-0874-9's subject
   (the vote ledger's write-time canonicalization) is RFC-0873 Phase 3 work. The RFC's phase
   list and its vector list are therefore not in agreement; the tree follows the phases, which
   is defensible, but the vectors are named in Phase 1.
3. **RFC-0873 §The vocabulary API describes `parse_identity_did` as accepting "the canonical
   form, the two legacy hex forms, and the signature form … rejects everything else"**, with no
   mention of the retired base32 form — RFC-0874 amends it (and the code's doc at
   `did_forms.rs:116-153` follows the amendment). Any reader of RFC-0873 alone gets the
   pre-amendment algorithm; RFC-0874 §Phase 3 says the amendment lands "on acceptance of this
   document", which is consistent with the tree, but the two documents remain formally
   un-reconciled in §A2/§A3 of RFC-0873.
4. **`octo_ident::DidError::LegacyFormExpired`'s runtime text names a method that produces a
   `RawDid`, not a DID**: `crates/octo-ident/src/lib.rs:229` — _"legacy DID form
   post-deprecation-window; mint a canonical DID via CanonicalCodec::mint"_.
   `CanonicalCodec::mint` returns a `RawDid` (`crates/octo-ident/src/lib.rs:286-305`); the
   DID string comes from `raw_to_wire` (or from `octo_ident::did_forms::canonical_did_from_key`).
   The RFC-0873 note the RFC itself carries ("`CanonicalCodec::mint` and
   `CanonicalCodec::raw_to_wire` are `DidCodec` trait methods; the trait must be in scope to
   call them") is honoured in code, but the error message names only the first half of the
   recipe and does not point at the canonical _form_ the way Rule F3 requires of a
   post-migration refusal diagnostic ("a diagnostic that names the retired form and points at
   the canonical form"). The vocabulary's own refusal (`did_forms.rs:185`) is a variant, and the
   boundary that turns it into a diagnostic does the pointing
   (`crates/octo-protocol/src/dispatch.rs:615-620`) — so the rule is satisfied where it is
   discharged; the codec's variant text is merely imprecise. Reported as an observation, not a
   finding, because no RFC sentence makes the variant's _text_ normative.

## 5. Commands run and results

```
$ git rev-parse --abbrev-ref HEAD ; git log --oneline -1
next
cd6a8610 feat(cli): the reputation commands read the form the substrate emits

$ cargo test -p octo-ident -p octo-ident-storage
running 115 tests   → ok. 115 passed; 0 failed        (octo-ident lib)
running 10 tests    → ok. 10 passed                   (octo-ident, other bins)
running 5 tests     → ok. 5 passed
running 3 tests     → ok. 3 passed
running 27 tests    → ok. 27 passed
running 2 tests     → ok. 2 passed
running 2 tests     → ok. 2 passed
running 14 tests    → FAILED. 7 passed; 7 failed      (octo-ident-storage --test rich_document)
   failures: listed_documents_carry_their_verification_methods,
             listed_documents_report_per_key_revocation,
             migrated_document_still_resolves_with_a_verification_method,
             register_resolve_round_trip_preserves_rich_fields,
             register_upsert_overwrites_rich_fields,
             register_with_max_service_endpoints,
             register_with_max_verification_methods
   all fail with: panicked at crates/octo-ident-storage/tests/rich_document.rs:<line>:38: register: HashMismatch

$ cargo clippy -p octo-ident -p octo-ident-storage --all-targets
Finished `dev` profile — no warnings emitted.

$ grep -rn "register_in_chain" crates/ --include=*.rs
crates/octo-ident-storage/src/did_registry.rs:36, 623, 651, 677, 682, 703
crates/octo-ident-storage/tests/chain_namespace.rs:3, 54, 68, 70
crates/octo-identity-resolver-node/tests/resolve_with_chain.rs:16, 31, 46, 53, 110, 112
crates/octo-ident/src/registry.rs:234 (trait default) — no production caller.

$ grep -rn "legacy_marked_hex_did_from_key\|legacy_unmarked_hex_did_from_key" --include=*.rs
→ only crates/octo-ident/src/did_forms.rs (definition + own tests, `#![allow(deprecated)]`).

$ grep -rn "LegacyFormExpired" crates/ --include=*.rs
crates/octo-protocol/src/dispatch.rs:613, 617
crates/octo-ident/src/lib.rs:230 (definition), 429 (codec's own post-window bare form), 548 (test)
crates/octo-ident/src/did_forms.rs:15, 23, 122, 137, 185, 510, 520, 601
crates/octo-wallet/src/identity.rs:988 (doc)

$ grep -rn "0xb0\|0xB0" crates/octo-governance crates/octo-role crates/octo-protocol --include=*.rs
→ no output (no end-to-end TV-0874-8 test outside the vocabulary module).

$ grep -rn "did ==" / "holder_did ==" in crates/octo-ident/src crates/octo-ident-storage/src
→ no output (no raw-string DID comparison in the in-scope crates).

$ ls crates/quota-router-storage/src/
→ no stoolap_did_registry.rs (F6).
```

`scripts/validate_cites.sh` was **not** run (per CLAUDE.md it is user-initiated only).
No repository file was modified, created or deleted; the only file written is this report at
`/tmp/orr-family-r1-identity.md`.
