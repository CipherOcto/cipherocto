# Adversarial review: the RFC-0872 → RFC-0876 family (round 3)

**Review date:** 2026-11-27
**Branch:** `next`
**Status:** **CLOSED** — 29 findings: 2 HIGH, 13 MEDIUM, 14 LOW. Twenty-eight
are fixed; the twenty-ninth is fixed in the part that can be closed at this
boundary and **recorded as an open item** with the reason it cannot be closed
here.

**Scope.** This repository — the CipherOcto substrate on branch `next`. The
wallet (`octo-wallet-ui`) is a separate project; this review reads and
changes nothing outside it.

**What was reviewed.** The work that round 2 produced: the spend ledger's
rewrite-instead-of-evict migration (`caf6b6cb`), the migration catalog's
version pins (`861ef9fa`), and the two fixes that were already on top of the
reviewed change when round 3 started (`2d407cc3`, `fbdf6c8a`).

**Method.** Three independent read-only lenses, each with its own scope and
no shared context:

| lens                              | scope                                                                                                                                            | report                                                    |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------- |
| the spend ledger's DID migration  | `crates/quota-router-storage/src/stoolap_spend_ledger.rs`, its migrations, its vectors                                                           | `docs/review/2026-11-27-rfc-0872-family-r3-ledger.md`     |
| the wallet's index and registries | `crates/octo-wallet/src/{index_migration,identity_store,agent_id,agent_persist,agent,cli_fns}.rs`, the wallet's vectors, the CLI's agent command | `docs/review/2026-11-27-rfc-0872-family-r3-wallet.md`     |
| the boundaries and the vocabulary | the binding store, the peer table, the holder registry, the attestation, the receipt                                                             | `docs/review/2026-11-27-rfc-0872-family-r3-boundaries.md` |

The lenses returned **29 findings**: 2 HIGH, 13 MEDIUM, 14 LOW. Every
finding was checked against the RFC before a fix was written.

---

## 1. The two HIGH findings

Both were already closed when round 3's lenses ran, and both are HIGH
because each one destroys a holder's balance.

### 1.1 The rewrite was not atomic

**Finding.** The migration applied its rewrites one row at a time and
committed as it went. A failure part-way through left the ledger with some
rows rewritten and some not — a partition of one holder's balances across
two spellings, which is exactly what Rule F9 exists to prevent.

**Fixed** (`2d407cc3`): the whole migration runs in one transaction, and a
commit failure rolls the whole apply back.

### 1.2 The collision check was one-sided

**Finding.** The migration checked that no **target** key was taken, but
only against the targets it had already computed — so a legacy row whose
canonical key was already occupied by a canonical row moved onto that key
anyway, and the ledger ended up with two rows for one `(holder, macaroon)`
pair. One balance became two, and the holder's prepaid credit was split.

**Fixed** (`2d407cc3`): every row's target is computed first and the
targets are checked against each other, so the check is symmetric.

## 2. The MEDIUM findings

| finding                                                                     | what it was                                                                                                                                                                                   | disposition                                                                                                                                                       |
| --------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the ledger's "canonical" check cannot tell the two forms apart (R3-03)      | the check `parse_identity_did(did) == did` is a tautology for the `did:octo:z` band, so the ledger accepted the signature form and called it canonical                                        | **fixed in part**, and the rest **recorded as open** — see §4                                                                                                     |
| the mapping's key omitted the macaroon id (R3-04)                           | one holder with two macaroons produced two rows that the mapping could not tell apart                                                                                                         | **fixed** — the mapping's key is `(artifact, old_did, macaroon_id)`                                                                                               |
| the vectors did not pin the properties that broke (R3-05)                   | the abort vector's fixture had no good row in it, so it could not have caught a write-as-you-go migration; nothing pinned the map's emptiness                                                 | **fixed** — the fixture now holds a good row, the good row's pre-migration spelling is asserted, and the map is asserted empty                                    |
| the wallet rewrote entries the migration left untouched (W-1)               | the manifest rewrite ran over every entry, including the ones the migration had deliberately left alone                                                                                       | **fixed** — the manifest is rewritten only when the record's holder DID moved                                                                                     |
| the wallet's reader did not apply the canonical predicate (W-2)             | a version-2 index was accepted with a non-canonical holder DID in it                                                                                                                          | **fixed** — the reader holds the index to the canonical predicate                                                                                                 |
| the registry's write-back failure was swallowed (W-3)                       | the error was discarded, so a half-migrated registry persisted silently                                                                                                                       | **fixed** — the hydration error is carried on the state and reported by the CLI                                                                                   |
| the migrated id was not the id the register path derives (W-4)              | the manifest digest covers the manifest's `signature_hex`, so rewriting the holder DID moved the digest and the id — and re-registering then **succeeded**, leaving two records for one agent | **fixed** — the register path detects the duplicate by the manifest's stable `manifest_id` and the holder, and the record is marked as carrying a stale signature |
| the rewrite leaves a manifest whose signature does not sign the bytes (W-5) | the holder's signature covered the manifest's canonical JSON, which the rewrite changed                                                                                                       | **fixed** — the record is marked `signature_stale`, the CLI surfaces it, and the RFC records the residual                                                         |
| two abort conditions A6 does not have (W-6)                                 | the wallet refused to open on a failure that A6 says is a _marked_ condition, leaving the wallet unopenable                                                                                   | **fixed** — the abort is readable: the store opens and reports                                                                                                    |
| the binding store recorded a signature-form DID as an identity (F-1)        | the store filed the raw holder DID it was handed                                                                                                                                              | **fixed** — the store takes the operator's public key and records the canonical DID derived from it                                                               |
| the re-key was nondeterministic and left the loser behind (F-2)             | two spellings of one operator, and which one won depended on the map's iteration order; the loser stayed filed                                                                                | **fixed** — the walk is over a `BTreeMap`, and the retired spellings are removed so one operator holds one binding                                                |
| the peer table's abort left the artifact unreadable (F-3)                   | one unreadable row made the whole table unreadable                                                                                                                                            | **fixed** — the read never aborts, and the unmigrated rows are reported                                                                                           |
| the mint path wrote a non-canonical holder back into the registry (F-4)     | the registry recorded the holder DID it was handed, so a retired spelling came back                                                                                                           | **fixed** — `register_mint` canonicalizes, and refuses a value the vocabulary does not read                                                                       |

## 3. The LOW findings

Fourteen LOW findings, all applied:

- **The documentation that is false of the code.** The spend ledger's
  module header claimed a version the RFC had moved past and described the
  migration as if it only read the legacy rows; the peer table's
  `validate_peer_did` claimed the stored value is always the canonical form
  (it is not — the signature form is stored as given, and the RFC sanctions
  that for this artifact); the receipt's `subject_did` claimed an
  RFC-0010 canonical form it does not keep for a scoped subject; the
  attestation's "leave a non-identity value exactly as it is" rule was
  applied to the **signer** as well as the subject, although the signer's
  DID is an identity field and is hashed into the envelope's content
  address; the holder registry's docs claimed the migration reports every
  entry whose holder is not a legacy hex form, which it does not; the
  wallet's index docs claimed the rewrite's key source is the `old_to_new`
  mapping, which it is not (it is the map from key to canonical DID); a
  public function's doc block was spliced by a private helper's; and a
  comment claimed a write failure was not fatal when the code returns an
  error.
- **The 42-character vector tested the implementation, not the RFC**
  (F-9): the fixture was built with `signature_did_from_key`, so it
  exercised the **signature** form while claiming to exercise a canonical
  DID whose payload happens to be 42 characters. It is now built from
  `canonical_did_from_key` over a key whose canonical payload is 42
  characters, and the vector asserts which form the fixture is.
- **The missing negative vectors** (W-11, F-10): added for the scoped
  holder DID, the already-canonical holder DID, the signature-form holder
  DID, the stale-signature marker, the re-registration duplicate, the
  binding store's re-key, two bindings for one operator under two
  spellings, a scoped operator DID, the attestation's base32 refusal and
  signer refusal (each asserting that the ledger is untouched by the
  refusal), and the peer add path's refusal of the retired hex spelling.
- **The migration's cost and its shape** (R3-07): the collision check was
  a linear scan inside the row loop, so the pass was O(n²); it is now a
  `HashSet`. The migration also recorded its completion, in the same
  transaction as the rewrite, so a later open does not pay for a full scan.

## 4. The finding that could not be closed here

**R3-03 — the spend ledger's boundary cannot prove canonicality, and no
amount of code at this boundary can.**

The canonical form and the signature form are byte-indistinguishable
(RFC-0873 A2): both are `did:octo:z` followed by a 32-byte payload. The
ledger's check therefore proves the **vocabulary** — it refuses the retired
hex and base32 spellings, a scoped DID, and a string that is not a DID —
and it cannot distinguish a canonical DID from a signature-form one. RFC-0873
Rule F8 answers that case with one instruction: a boundary that cannot
distinguish **MUST obtain the identity form from the key holder** (Rule F5).

The wallet's mint path does not have the holder's key: the mint request
carries the holder's DID and the wallet mints the capability for it, so the
wallet cannot derive the canonical form from anything it holds. The
protocol, not the code, is what is missing.

**What was closed anyway.** The residual is not entirely unobservable: the
**signature form is invertible** — its payload _is_ the key — so a row's
canonical sibling is computable from the row's bytes. A row whose payload is
a key therefore has a canonical sibling, and if the ledger also holds a row
under that sibling, the two rows are two spellings of one identity: one
holder with two balances, the split Rule F9 exists to prevent. The
migration now **detects** that case and **aborts as a whole**, naming both
spellings, because merging two balances is not the migration's decision to
make. TV-0862-14g pins it.

**What stays open.** A **lone** signature-form row — the signature form with
no canonical sibling — is indistinguishable from a canonical row and cannot
be detected at all. Closing that needs the mint protocol to carry the
holder's public key, so the identity form can be derived from the key
holder. That is a protocol change to RFC-0875/0876's mint request, and it
is recorded here as an **open item** rather than papered over with a
plausible-sounding claim in a doc comment.

## 5. The correction to round 2's record

Round 2's record (§1.3) claimed that the migrated `agent_id` "is the id the
**register path** derives for the same agent once its manifest carries the
canonical DID — so one agent does not end up with two ids".

**That claim was false, and it is withdrawn.** The manifest's digest covers
the manifest's canonical JSON, which contains the holder DID the rewrite
changed; so the rewrite moves the digest, and with it the id. The id the
register path derives for the same agent — after the holder re-signs the
manifest — is a **different** id. The round-2 test asserted the claim
against a fixture with an **empty** `signature_hex`, where the digest does
not depend on the rewrite, so the assertion passed without testing the
property. Round 3 replaces it with a vector that uses a manifest with a
real signature and pins both halves of the property: the migrated id is not
the register path's id, and the duplicate is nevertheless detected.

The round-2 record's other claims stand.

## 6. Two RFCs amended

- **RFC-0873 → v1.10.** The spend ledger's artifact row now says what the
  boundary check actually proves (the vocabulary, not the canonicality) and
  records the two-spellings detection; the agent registry's row records the
  stale-signature residual and the register path's duplicate detection; the
  adversary table's ADV-3 row records that a lone signature-form row cannot
  be detected at this boundary.
- **RFC-0862 → v2.0.15.** The §No-DID-validation convention is corrected
  (the refusal is on the write path while the migration **rewrites** the
  legacy rows — a delete and an insert, carrying the balance with it — and
  not merely reads them), and it now states the vocabulary/canonicality
  distinction, the two-spellings detection, and the one-shot migration with
  its row-count guard. TV-0862-14, TV-0862-14b and TV-0862-14c are amended;
  TV-0862-14d, TV-0862-14e, TV-0862-14f and TV-0862-14g are new.

## 7. Verification

- `cargo test --workspace` — green, exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- The seven doc linters are green: the RFC anchor linter, the RFC
  type-reference linter, the doc-path linter, the markdown-table linter, the
  markdown-link linter, the version-history-order linter, and the
  mission-path linter.

## 8. What is still open

- **The mint protocol's missing holder key** (§4). The spend ledger's
  boundary cannot prove that a holder DID is the canonical form, and the
  protocol gives it no way to find out. The migration detects the
  two-spellings case; a lone signature-form row it cannot. Closing this
  needs the mint request to carry the holder's public key — an amendment to
  RFC-0875/0876's mint request, and a new RFC rather than a patch.
- The round-1 and round-2 open items stand, unchanged: the vault's data
  migration and the abort-as-a-whole demonstration that depends on it;
  production peer-addressed forwarding; the resolver's hop; the two drafted
  amendments (RFC-0862 v1.3.1 and RFC-0957-A2), each of which needs its own
  review before acceptance; and the mission's mis-cited vector, which is
  left wrong on purpose and documented.
