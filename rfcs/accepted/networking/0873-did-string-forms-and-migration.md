# RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration

> **Status:** **Accepted (v1.14)** (promoted 2026-11-15, amended in place 2026-12-15) — converged after 4-round adversarial review (R1–R4). All required BLUEPRINT §RFC Process sections present (§Roles and Authorities with a Role/Authority Coverage Table, §Specification, §Lifecycle Requirements, §Determinism Requirements, §RFC-0008 Execution Class Mapping, §Error Handling, §Implicit Assumptions Audit, §Security Considerations, §Adversary Analysis ADV-1–ADV-7 with a Multi-Round Review, §Compatibility, §Test Vectors TV-0873-1–TV-0873-9, §Alternatives Considered, §Implementation Phases 1–4, §Future Work, §Version History, §Related RFCs).
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §RFC Process. RFC-0873 converged in R1–R4 (2026-11-15); review artifacts under `docs/reviews/`.

## Status

**Accepted (v1.14) — promoted 2026-11-15, amended in place 2026-12-15.**
Promoted from Draft after 4-round adversarial review per BLUEPRINT §RFC
Process. 76 findings across rounds 1–4, all closed; the round-4 re-read
produced no CRITICAL finding. Cross-RFC Consistency Checklist
verified: shared types (the DID string-form vocabulary in `octo-ident` is the
only new type surface, and it collides with no existing RFC's type), token
economics (not applicable — this RFC grants no authority, consumes no stake,
and touches no token), execution class mapping (§RFC-0008 Execution Class
Mapping, all entries deterministic), dependency graph (RFC-0010, RFC-0872 —
acyclic; two new Layer B edges, `octo-governance` → `octo-ident` and
`octo-audit` → `octo-ident`), prerequisite alignment (missions `0873a`–
`0873d` require exactly RFC-0873, RFC-0010 and RFC-0872), section references
(all § citations resolve — `scripts/lint_section_cites.sh` clean), roles and
authorities (§Roles and Authorities, every role with a stable identifier,
scope and lifecycle), implicit assumptions (§Implicit Assumptions Audit, with
the three new assumptions tracked), adversary analysis (§Adversary Analysis,
ADV-1–ADV-7 decision table and the Multi-Round Review summary, no unresolved
CRITICAL finding), lifecycle requirements (§Lifecycle Requirements, the
migration state machine plus the per-artifact table). Implementation mission
`0873a` claimed and its Phase 1 landed; missions `0873b`–`0873d` opened in
`missions/open/`.

**Baseline.** This RFC describes the tree at commit `865bac1f` (the
`next` branch, six commits ahead of `origin/next`). The vocabulary module
(`octo_ident::did_forms`) and the Phase 1 producer changes are implemented on
top of that baseline by mission `0873a`; §Key Files to Modify describes the
diff against the baseline, not against `HEAD`.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

One Ed25519 key can currently be named by **four different DID strings** in
this tree. This RFC names every DID string form the tree uses, elects
**exactly one** of them as the identity form — the RFC-0010 canonical DID —
reserves the RFC-0872 signature form for envelope signature fields only,
retires the two legacy hex forms, and specifies the migration for every
artifact that stores, keys or compares a DID.

The migration is made affordable by three rules and honest by two more.
**Rule F4** (identity comparisons are made in canonical form, and a legacy hex
DID canonicalizes by decoding the public key it embeds) means the paths that
_compare_ two DIDs need no data migration. **Rule F5** (a public key is
recovered from the key, never from a DID) removes the last structural
dependency on an invertible DID. **Rule F6.1** (one key, one accessor string)
closes the split between a type's identity accessor and its signer accessor.
**Rule F9** (a DID that keys a uniqueness index is rewritten, never
dual-written) and **Rule F11** (a DID that keys a lookup is stored in
canonical form) keep the places where a split would matter — the spend
ledger, the vault table, the vote ledger, the role-binding store — from
partitioning one identity's records across two spellings.

## Dependencies

**Requires:**

- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical DID form and its derivation
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — the three envelope identity representations

**Optional:**

- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope whose signature fields carry the signature form
- RFC-0870 (Networking): Distributed Quota Router Network — the mesh whose peer cache is keyed on the node id
- RFC-0968 (Economics): Reputation Registry — the `RecorderDid` structure, whose wire form this RFC does not change

**Substrate dependency (not an RFC):** the canonical DID codec
(`octo_ident::CanonicalCodec`) and its key→DID derivation
(`CanonicalCodec::mint` + `CanonicalCodec::raw_to_wire`). This RFC does not
change the derivation; it names who uses it.

**Dependency direction.** The vocabulary module lives in `octo-ident`, the
Layer B identity substrate, and `octo-protocol` already depends on
`octo-ident` — so the vocabulary itself adds no new dependency edge. Two
crates gain one: `octo-governance` (for the canonical voter DID in the
receipt and the F4 comparison) and `octo-audit` (for the A3 comparison in the
receipt read filter). `quota-router-storage` and `quota-router-core` already
depend on `octo-ident`, so the spend-ledger's boundary check and the ingress
linkage check add no edge. All three take a Layer B substrate dependency in
the permitted direction — `octo-ident` depends on none of them, and
`octo-ident` MUST NOT gain a dependency on `octo-protocol`: that would close
a Cargo cycle, and the crate manifests say so in terms.

`octo-governance-core` is a **Layer A** crate and does **not** gain an
`octo-ident` dependency; the canonicalization of a receipt's DIDs happens in
the Layer B facade (`crates/octo-governance`) that constructs it.

Two substrates (`octo-network`'s node record, `octo-vault`) document that DID
validation is deliberately the owner's job, not the substrate's. RFC-0873
keeps that decision and places the Rule F8 rejections in the owners.

> **Dependency Validation Rules:**
>
> - RFC-0010's canonical form and derivation are unchanged by this RFC. This
>   RFC selects a user for that form; it does not redefine it.
> - RFC-0872's three envelope representations are unchanged by this RFC. This
>   RFC constrains where the signature form may appear outside the envelope.
> - No RFC in this tree defines a DID string form that this RFC contradicts.
>   The two RFCs that do discuss the wire form of the reputation identifier
>   (RFC-0010 and RFC-0968) disagree with each other already; this RFC does
>   not adjudicate that disagreement and does not touch the reputation
>   identifier's structure.

## Design Goals

| ID     | Goal                                     | Metric                                                                                                                                  |
| ------ | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| **G1** | One key, one identity string.            | A key produces exactly one DID string in every producer; a grep for the key's hex finds no other DID spelling of it.                    |
| **G2** | The word "canonical" means one thing.    | No form other than the RFC-0010 canonical DID is described as canonical, in code, in a doc comment, in a CLI help string, or in an RFC. |
| **G3** | No live break.                           | The operator does not re-issue an identity, re-mint a capability, or re-run a binding ceremony across the change.                       |
| **G4** | No silent split.                         | A change of DID form leaves no identity's records, balances or caps partitioned across two spellings.                                   |
| **G5** | The migration is specified, not implied. | Every artifact that stores, keys or compares a DID is listed, with its migration and its consequences.                                  |

## Motivation

### One key, four strings

Take a single Ed25519 public key `pk`. The tree has four DID spellings; the table names the producer that emitted each before the migration changed it: the wallet's `IdentityKey::did()` became canonical under Rule F6.1 in Phase 2, while the capability signer default and the wallet node's mint handler were corrected under Rule F6 in Phase 1:

| Producer                                               | String                                          | Underneath        |
| ------------------------------------------------------ | ----------------------------------------------- | ----------------- |
| `octo_wallet::IdentityKey::did()`                      | `did:octo:<64-hex>`                             | the raw key       |
| `octo_cap_macaroon::CapabilitySigner::did()` (default) | `did:octo:0x<64-hex>`                           | the raw key       |
| `octo_wallet_node`'s mint handler                      | `did:octo:z<base58(pk)>`                        | the raw key       |
| `octo_ident::CanonicalCodec::mint(pk)`                 | the canonical DID (RFC-0010 §Algorithms `mint`) | a hash of the key |

The first two are the two hex forms RFC-0872 §Future Work item F4 named, retired
by the forms table in §Data Structures. The third is the RFC-0872 signature form, and
the fourth is the RFC-0010 canonical form, which §Data Structures names the
identity form. The fourth is what the wallet and the capability signers return (Rule F6.1),
what the mesh peer table validates, what the capability issuer node validates a
holder against, and what `AudienceId` parses. The third is confined to the
envelope's signature fields, and the first two are retired inputs.

This is not four spellings of one identifier. Three of them name the key, one
names a hash of the key, and only one of the four is what the canonical codec
accepts.

### The word "canonical" meant three different things

The forms that still describe a non-canonical form as canonical are the
wallet's `identity_record` module (whose module doc asserts that "the
canonical DID form is `did:octo:<encoded-pubkey>`" — the opposite of the
truth), the `Did` newtype and `IdentityRecord.did`, the role-binding error
text ("is not a canonical `did:octo:0x<hex>` form"), and a test comment in
the wallet node's mint handler that calls the signature form "the canonical
`did:octo:z<bs58>` form of the minting identity's public key". The two hex
producers' own doc comments were already corrected by mission `0872a`;
RFC-0872 §Future Work item F4 records that, and this RFC does not repeat
the correction as if it were still owed.

### The comparison that binds a key to a recorded identity is a string comparison

The sharpest defect is not that the strings differ. It is that the tree binds
a _key_ to a _recorded identity_ by comparing strings, so the binding's
correctness depends on both sides happening to use the same spelling.

`octo-role`'s `select` compares `signer.did()` with the operator DID.
`octo-governance`'s `vote_v2` compares `voter_cap.issuer_did` with
`signer.did()`. Both are string equality between a DID that the substrate
derived and a DID that a caller supplied. Both fail closed today — a
mismatch is an error, not a wrong answer — but they fail closed with a
diagnostic that says "does not match", and they fail closed _by accident of
spelling agreement_.

In the CLI's role path the operator DID is assembled beside the signer rather
than read from it — the CLI formats `did:octo:0x<hex>` from the key bytes
while the dev signer's own `did()` produces the same string. The two
coincide today, so the comparison in `octo-role`'s `select` is trivially
satisfied, but the CLI's value is a string assembly and not the substrate's
(Rule F6, Phase 1). The production case — an operator DID that is _not_ the
signer's DID — is the one Rule F4 exists for, and this RFC does not assume
which DID a production binding records.

The same key yields a _different_ string from each of its two accessors:
`IdentityKey::did()` gives `did:octo:<64-hex>`, while
`<IdentityKey as CapabilitySigner>::did()` gives `did:octo:0x<64-hex>`,
because the blanket impl does not override the default. The capability
issuer node mints a bundle whose `issuer_did` comes from the trait method,
so a bundle can carry one spelling of the issuer while the issuer's own
wallet record carries another.

### The stored-state cost

A DID that names a key is also a _stored_ value in more than a dozen places,
and in several of them it is a **lookup key** — the thing a record is filed
under, not merely a field it carries:

- the wallet's identity index (`store.json`), the agent registry
  (`agent_registry.json`) and the capability holder registry
  (`holder_capabilities.json`);
- the governance vote ledger, whose proposal→voter index is keyed by the raw
  voter DID string, and whose duplicate-vote check consults that key;
- the role-binding store, keyed by `(operator_did, role_id, chain_id)`;
- the role-binding **nonce counter namespace**, keyed by the DID string — a
  spelling change resets a counter and a nonce can be reissued;
- the mesh peer table (`peers.toml`) — the mesh RPC receipt log carries no
  DID at all;
- the stoolap `spend_ledger.holder_did` column — **a primary key component**;
- the stoolap `vaults.owner_did` column — **a primary key component**, and
  `vault_id` is a three-input BLAKE3 hash that includes the owner DID
  string, so the content address moves too.

A vote ledger keyed on two spellings of one voter lets that voter vote twice
on one proposal. A role-binding store keyed on two spellings files two
bindings for one operator. A spend ledger addressed under two spellings
leaves a prepaid balance unreachable. A vault whose owner DID moves without
a rehash makes the vault unreachable under its own content address.

One of the two primary-key tables does have a production writer today: the
wallet's mint handler seeds the stoolap spend ledger — but it seeds it with
the **caller-supplied** `holder_did` string, after validating it with the
canonical codec. The codec cannot tell the canonical form from the signature
form (it verifies only the payload's length), so it accepts both; the ledger
applies no format check of its own and keys the row on the raw bytes.
**A spelling split is therefore reachable today**: seeding the same macaroon
under the canonical spelling and the signature spelling of one holder DID
files two rows, and each carries its own prepaid balance. This RFC treats
the spend ledger's split as a **present** cap bypass, not a prospective one,
and Rule F8's boundary rejection is the mitigation that closes it. The vault
table has no production writer in this tree, so its boundary rule and its
rehash are specified for the case where a writer appears.

## Roles and Authorities

| Role            | Identifier                                                               | Scope                                                                                | Lifecycle                                                                     |
| --------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| Identity issuer | the holder's key pair                                                    | produces the key that every DID in the tree is derived from                          | created at wallet registration, superseded by rotation, revoked at revocation |
| DID producer    | the substrate component that derives a DID from a key                    | emits the canonical DID for a key; MUST NOT emit a legacy hex form                   | bounded by the migration of each artifact                                     |
| DID consumer    | any boundary that reads or compares a DID                                | canonicalizes a legacy input per Rule F4; rejects a form it does not own per Rule F8 | bounded by the deprecation window of each artifact                            |
| Migrator        | the operator running the upgrade                                         | applies the per-artifact migrations in §Data Migration Mechanism                     | one-shot per artifact; idempotent                                             |
| Registry holder | the DID registry, the mesh peer table, the spend ledger, the vault table | stores a DID or a hash of one                                                        | long-lived; migrations are in place                                           |

### Role/Authority Coverage Table

| Role            | Grants                                                      | Denies                                                                                                                                         | Backing artifact                    |
| --------------- | ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------- |
| Identity issuer | the right to be named by a canonical DID for a key it holds | the right to be named by a legacy hex form after the deprecation window                                                                        | the wallet's identity index         |
| DID producer    | emitting the canonical DID of a key it holds                | emitting any other DID spelling of that key                                                                                                    | `octo-ident`'s derivation helpers   |
| DID consumer    | reading a legacy hex DID during the window                  | accepting a legacy hex DID after the window                                                                                                    | the migration state of the artifact |
| Migrator        | rewriting a stored DID to its canonical form                | changing a DID's _meaning_ — a legacy hex DID names the same key as the canonical DID of that key, so the rewrite preserves identity (Rule F4) | the per-artifact migration          |

## Specification

### System Architecture

```mermaid
graph TD
    K[Public key pk] -->|mint + raw_to_wire| C[Canonical DID<br/>RFC-0010 mint]
    K -->|bs58 of pk| S[Signature DID<br/>did:octo:z base58 pk]
    K -->|hex| L1[Legacy hex DID marked<br/>did:octo:0x hex]
    K -->|hex| L2[Legacy hex DID unmarked<br/>did:octo hex]

    C -->|identity fields| CI[Capability holder / issuer DID]
    C -->|identity fields| GV[Governance receipts]
    C -->|identity fields| WR[Wallet identity index]
    C -->|identity fields| OP[Operator DID<br/>role binding]
    C -->|identity fields| VL[Vault owner DID]
    S -->|envelope signature fields only| EN[from_did / signer_did]

    L1 -->|input during the window| CN[Canonicalize]
    L2 -->|input during the window| CN
    CN --> C
```

### Data Structures

#### The DID string forms

| Form                                 | Shape                                                                                                                                                                                                                                                   | Carries                                                                                        | Status                                                                                                                                      |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| **Canonical DID**                    | the canonical DID — RFC-0010 §Algorithms `mint`                                                                                                                                                                                                         | a hash of the key                                                                              | **the identity form**                                                                                                                       |
| **Signature DID**                    | `did:octo:z<base58btc(pk)>`                                                                                                                                                                                                                             | the key itself                                                                                 | **envelope signature fields only**                                                                                                          |
| **Legacy hex DID (marked)**          | `did:octo:0x<64 lowercase hex>`                                                                                                                                                                                                                         | the key itself                                                                                 | retired; input only during the window                                                                                                       |
| **Legacy hex DID (unmarked)**        | `did:octo:<64 lowercase hex>`                                                                                                                                                                                                                           | the key itself                                                                                 | retired; input only during the window                                                                                                       |
| **Legacy base32 DID**                | `did:octo:b<52 lowercase base32 chars>`                                                                                                                                                                                                                 | the 32-byte hash (the codec's legacy path expects 52 bytes, so it never accepts this spelling) | **unchanged by this RFC** — RFC-0010's own dual-parse window owns it, and its codec path is currently unreachable; out of scope here (FW-2) |
| **Recorder DID**                     | the 52-byte structure `blake3(BINDING_DOMAIN_HASH ‖ pk) ‖ blake3(BINDING_DOMAIN_DISCRIMINATOR ‖ hash)[..20]`, rendered in the tree as a **104-character hex** payload — `did:octo:0x<104-hex>` in one CLI command and `did:octo:<104-hex>` in the other | a hash of the key plus a discriminator                                                         | unchanged by this RFC — the two CLI spellings are mission `0873d`'s subject (FW-2)                                                          |
| **Recorder DID (104-hex, marked)**   | `did:octo:0x<104 lowercase hex>`                                                                                                                                                                                                                        | the 52-byte recorder structure                                                                 | unchanged by this RFC — mission `0873d` (FW-2)                                                                                              |
| **Recorder DID (104-hex, unmarked)** | `did:octo:<104 lowercase hex>`                                                                                                                                                                                                                          | the 52-byte recorder structure                                                                 | unchanged by this RFC — mission `0873d` (FW-2)                                                                                              |
| **Ask shape**                        | `did:octo:determinism-<uuid>`                                                                                                                                                                                                                           | nothing — a placeholder the agent path writes                                                  | not an identity form; left untouched by every rule here (FW-3)                                                                              |
| **Scoped DID**                       |

The Canonical DID and the Signature DID are **syntactically identical** — same
prefix, same base58btc payload — exactly as RFC-0872 §Data Structures
records for the envelope's two DID-bearing representations. Their payload
_lengths_ need not match: a 32-byte base58btc payload is 42–44 characters
depending on the value's leading bytes, so two DID strings of the same shape
can differ in length. (RFC-0872 and this RFC previously said "43–44"; that
is the length of a 32-byte payload with no leading zero byte.)

**A canonical DID is not always accepted by the codec's `parse`.** The codec
requires a 43–44 character payload, but a 32-byte base58btc payload is
42–44 characters: it is 42 when the encoded number is small enough, which is
roughly one key in 256. `CanonicalCodec::parse` therefore rejects such a
canonical DID with `InvalidLength`, even though the payload decodes to a
well-formed 32 bytes. The vocabulary module does **not** use the codec's
`parse` for this reason — it uses `wire_to_raw`, which accepts the full
range — and this RFC records the codec's narrowness as a residual: a
canonical DID is parseable through the vocabulary module for every key, but
a boundary that validates with `CanonicalCodec::parse` rejects about one key
in 256. Closing that gap in the codec is out of scope here (FW-5). A parser cannot
tell them apart from the bytes; only the field's meaning can. This RFC does
not change that (RFC-0872 §Future Work item F1 remains the wire-format fix)
and does not need to: the two forms are used in disjoint fields, and Rule F8
makes the misuse fail closed at the comparison.

The word "bare" is deliberately avoided for the unmarked hex form: the
codec uses "bare" for the legacy base32 form, and two different bare forms
in one specification produce mis-cited migrations.

#### The vocabulary API

The forms are named in one place — `octo-ident`, the Layer B identity
substrate — so that no crate carries its own spelling of the vocabulary. The
API is:

```rust
// octo_ident::did_forms
//
// `CanonicalCodec::mint` and `CanonicalCodec::raw_to_wire` are `DidCodec`
// trait methods; the trait must be in scope to call them.

/// The canonical DID of a public key (RFC-0010 §Algorithms).
pub fn canonical_did_from_key(public_key: &[u8; 32]) -> WireDid;

/// The signature-form DID of a public key (RFC-0872 §Data Structures).
pub fn signature_did_from_key(public_key: &[u8; 32]) -> WireDid;

/// The public key embedded in a legacy hex DID, in either of its two
/// spellings. `None` for anything else.
pub fn legacy_hex_did_to_key(did: &str) -> Option<[u8; 32]>;

/// The legacy marked hex DID of a public key. Deprecated: producers MUST
/// NOT call this (Rule F3).
#[deprecated(note = "retired by RFC-0873; use canonical_did_from_key")]
pub fn legacy_marked_hex_did_from_key(public_key: &[u8; 32]) -> String;

/// The legacy unmarked hex DID of a public key. Deprecated: producers MUST
/// NOT call this (Rule F3).
#[deprecated(note = "retired by RFC-0873; use canonical_did_from_key")]
pub fn legacy_unmarked_hex_did_from_key(public_key: &[u8; 32]) -> String;

/// Canonicalize a DID that is known by the caller's field semantics to be an
/// identity DID. Accepts the canonical form, the two legacy hex forms, and
/// the signature form (which it cannot distinguish from the canonical form
/// and therefore returns unchanged); rejects everything else.
pub fn parse_identity_did(did: &str) -> Result<WireDid, DidError>;

/// Whether two identity DIDs name the same key, after canonicalizing both.
pub fn identity_dids_equal(a: &str, b: &str) -> bool;
```

`parse_identity_did` accepts a canonical DID unchanged, and canonicalizes a
legacy hex DID by decoding the key it embeds and re-minting it. It cannot
reject a Signature DID: that form is byte-identical to the canonical form,
and the codec cannot tell them apart. The rejection happens at comparison
time instead — a Signature DID never equals a canonical DID of the same key,
because one names the key and the other names a hash of it — so the misuse
fails closed (Rule F8).

`octo_protocol::node::canonical_did_from_key` and `signature_did_from_key`
keep their names, signatures and crate-root re-exports, and their bodies
become one-line delegations to `octo_ident::did_forms`; five crates call
them today. `octo_cap_macaroon::signer::did_from_pubkey` and
`pubkey_from_did` are **removed** (not deprecated) in Phase 1: their two
consumers (`octo-role`'s handover path and `octo-network`'s admin
attestation) take the public key from the signer under Rule F5, and leaving
them public would leave two callable producers of a retired form.

#### The stored DID inventory

Every artifact that stores, keys or compares a DID, with the form it uses
today and what the migration does to it. The "id moves" column is the
load-bearing one: it says whether a content address computed over the DID
changes.

| Artifact                                                                                            | DID position                                                                               | Form today                                                                                                                          | Migration                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Id moves                                                                                                            |
| --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------- |
| wallet identity index (`store.json`)                                                                | value + lookup key                                                                         | unmarked hex                                                                                                                        | version bump, rewrite each record's DID from its own `pubkey_bytes` (A6)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | no                                                                                                                  |
| wallet rotation history (`successor_did`)                                                           | value                                                                                      | unmarked hex                                                                                                                        | rewritten by A6 through the record map; a successor that is not in the record set is retained as a historical label and marked non-lookup-bearing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | no                                                                                                                  |
| agent registry (`agent_registry.json`)                                                              | **lookup key** — the record's `agent_id` is a UUIDv5 over `<manifest_digest>:<holder_did>` | unmarked hex, or a scoped DID that is not an identity form                                                                          | rewrite `holder_did` on load when it is a legacy hex form of a key known to the wallet's identity index (the rewrite's key source); the manifest digest and the record's `agent_id` are recomputed, and the old-to-new `agent_id` mapping is recorded (Rule F10); a value that is not a DID form is left untouched; the rewrite leaves the manifest's `signature_hex` **stale** — the holder's signature covered the manifest's canonical JSON, which the rewrite changed — so the record is marked and the holder must re-sign the manifest when it re-registers; the register path therefore detects a re-registration by the manifest's stable `manifest_id` and the holder, not by the `agent_id` alone                                                                                                                                                                                                                                                                                                                                                              | **yes** — `agent_id`                                                                                                |
| capability holder registry (`holder_capabilities.json`)                                             | **lookup key** — `list_for_holder` filters on `holder_did`                                 | operator-supplied; the mint path accepts any `did:octo:` suffix, so a legacy hex, a signature-form or a scoped DID can be recorded  | rewrite an entry whose `holder_did` is a legacy hex form (the hex form carries the key, so it re-mints by A2); an entry whose `holder_did` is not a legacy hex form is left untouched and the CLI reports it as uncanonical; the lookup path canonicalizes before comparing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | no                                                                                                                  |
| capability token (persisted bundle)                                                                 | value                                                                                      | operator-supplied                                                                                                                   | rewrite `holder_did`; `issuer_did` is re-derived by its producer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | no                                                                                                                  |
| already-issued capability bundles (`issuer_did` in the signature form)                              | value                                                                                      | signature form                                                                                                                      | none — a bundle's `issuer_did` is part of its issued bytes and is not rewritten; a bundle whose `issuer_did` is not canonical is rejected by a boundary that verifies the bundle (Rule F3, once that boundary's artifact is migrated)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | n/a                                                                                                                 |
| capability holder registry (stoolap `holder_registry`)                                              | value                                                                                      | operator-supplied                                                                                                                   | rewrite `holder_did` and `audience_did` where the value is a legacy hex form; the row's `holder_pub` supplies the key                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | no                                                                                                                  |
| stoolap `did_registry` (`canonical_hash`, `public_key`)                                             | **primary key** + value                                                                    | canonical                                                                                                                           | the A5 check on write (Rule F7): `mint(public_key).hash == canonical_hash`; a row whose pair does not satisfy it is rejected                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | no                                                                                                                  |
| governance receipts (`VoteReceipt.voter_did`) and the proposal→voter index                          | **lookup key**                                                                             | unmarked hex or marked hex                                                                                                          | **canonicalize at write** — the receipt's `voter_did` is canonicalized before it is recorded and the index is keyed by the canonical form (Rule F11); the ledger is in-memory, so there is no stored row to rewrite                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | **yes** — `vote_id` is a BLAKE3 address over `voter_did` and is recomputed when the DID is canonicalized (Rule F10) |
| role binding, and the binding store's `(operator_did, role_id, chain_id)` key                       | value + **lookup key** + **content address**                                               | marked hex                                                                                                                          | **rewrite on read/upgrade** — the stored `operator_did` and the store key are replaced by the canonical DID (Rule F11), and `role_binding_hash` is recomputed over the canonical body (Rule F10); legacy bindings are re-keyed, not duplicated                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | **yes** — `role_binding_hash`                                                                                       |
| role-binding nonce counter namespace                                                                | **lookup key**                                                                             | marked hex                                                                                                                          | the counter map is re-keyed in memory on read (Rule F11); the counter is process-local and resets on restart, so no high-water mark is carried across processes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | no                                                                                                                  |
| domain-coordinator binding (`domain_coordinator_id`, `binding_hash`)                                | value + **content address**                                                                | marked hex                                                                                                                          | under Rule F5 the operator key is taken from the signer, so `domain_coordinator_id` and `binding_hash` are recomputed; where the operator DID names a different key from the signer, the stored coordinator id changes from the operator's key to the signer's key and the old-to-new mapping is recorded (Rule F10)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | **yes** — `binding_hash`                                                                                            |
| mesh peer table (`peers.toml`)                                                                      | value + **lookup key**                                                                     | whatever the canonical codec accepts — the canonical form or the signature form                                                     | rewrite on load — `peer_did` is canonicalized and the record re-keyed (Rule F11); the boundary stores the canonical form                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | no                                                                                                                  |
| mesh RPC receipt log (`rpc-receipts.log`)                                                           | **not a DID store** — the correlation record carries no DID                                | n/a                                                                                                                                 | none                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | no                                                                                                                  |
| stoolap `spend_ledger.holder_did` (`quota-router-storage`)                                          | **primary key**                                                                            | canonical where the wallet's mint path derives it                                                                                   | **boundary rejection** of a holder DID the identity vocabulary does not read as an identity form (Rule F8) — the check proves the **vocabulary**, not the canonicality, because the canonical form and the signature form are byte-indistinguishable (A2); the write path holds the holder's **key**, so it derives the holder's canonical DID from that key rather than checking a spelling, and verifies the holder's proof of possession before the row is written (RFC-0975 Rule P1); the migration **rewrites** a non-canonical row onto the canonical key and records the old-to-new mapping (Rule F9, §Data Migration Mechanism); a row it cannot canonicalize is **marked** and the migration continues (RFC-0976 Rule G7), and the migration aborts as a whole only on a row it cannot read; and the migration **detects the two-spellings case** — the signature form is invertible, so a row's canonical sibling is computable, and a ledger that also holds a row under that sibling is one identity with two balances, which the migration refuses to merge | no                                                                                                                  |
| `vaults.owner_did`                                                                                  | **primary key**                                                                            | whatever a writer supplies                                                                                                          | **boundary rejection** (Rule F8); a rehash (Rule F10) when a writer exists                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | **yes** — `vault_id`                                                                                                |
| vault index (`vaults/vaults.jsonl`)                                                                 | value                                                                                      | unmarked hex                                                                                                                        | rewrite on read (Rule F4)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | no                                                                                                                  |
| ZK capability message root (the BLAKE3 message root over the public inputs, including `holder_did`) | **content address**                                                                        | producer-dependent                                                                                                                  | recomputed when the holder DID is canonicalized (Rule F10); the old-to-new mapping is recorded                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | **yes** — the message root                                                                                          |
| capability dispatch's `subject_did` / `holder_did` linkage                                          | value                                                                                      | producer-dependent                                                                                                                  | the comparison uses A3                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | no                                                                                                                  |
| the hop envelope's `next_hop_did`                                                                   | value                                                                                      | producer-dependent                                                                                                                  | the comparison uses A3                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | no                                                                                                                  |
| governance attestation receipts (`subject_did`, `signer_did`) and `attestation_id`                  | value + **content address**                                                                | producer-dependent                                                                                                                  | the attestation id is recomputed when the envelope's DIDs are canonicalized (Rule F10); the old-to-new mapping is recorded                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | **yes** — `attestation_id`                                                                                          |
| audit receipts' `subject_did` and settlement receipts' `subject_did`                                | value                                                                                      | producer-dependent; the audit receipt's value is held in an in-memory registry that no writer in this tree fills                    | canonicalized at write; the read path filters with A3                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | no                                                                                                                  |
| network node record's `holder_did` (`SpecializedNodeRecord.holder_did`)                             | value                                                                                      | the CLI accepts any `did:octo:` string and documents the retired marked-hex form as canonical; the substrate performs no validation | boundary rejection of a non-canonical holder DID (Rule F8); the CLI's `--holder-did` help is corrected by the doc sweep                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | no                                                                                                                  |
| `asks.asker_did`, `settlement_events.asker_did`, `outbox.buyer_did`                                 | value                                                                                      | operator-supplied, out of scope                                                                                                     | none                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | no                                                                                                                  |
| audit `node_did`                                                                                    | value                                                                                      | not a DID at all — the only writer stores a UUID                                                                                    | out of scope                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | no                                                                                                                  |
| settlement receipts' `router_id`                                                                    | value                                                                                      | a free-form router identifier, not a `did:octo:` identity form                                                                      | out of scope                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | no                                                                                                                  |

Two notes on the table.

**Rule F7 does not apply to two of these artifacts.** The agent registry and
the capability holder registry store no public key, so the A5 check is not
available to them and they are **out of scope for Rule F7**; their protection
is the canonicalization rewrite above.

**`spend_ledger` names two unrelated tables in this tree.** This RFC means
the stoolap one (`quota-router-storage`), whose primary key is
`(holder_did, macaroon_id)`. The `quota-router-core` table of the same name
carries no DID column and is out of scope.

### Algorithms

#### A1 — canonical DID from a key

```
canonical_did_from_key(pk):
    raw = CanonicalCodec::mint(pk)
    return CanonicalCodec::raw_to_wire(raw)
```

#### A1.1 — a signer's DID for a non-32-byte key

**Amended by RFC-0976 (2026-11-28).** A key that is not 32 bytes wide has no
canonical DID, and none is fabricated. A signer whose key is another width
reports **no identity**, and the caller treats the value as unverified (Rule
F8).

The `CapabilitySigner::did()` contract is amended with it — the amended trait
is stated once, in RFC-0976 §Data Structures, and its `did()` returns an
`Option` rather than a fabricated DID. The retired hex form this section used
to name as the fallback is **retired** with it (RFC-0976 Rule G3): a signer
that has no identity form reports none, and a caller MUST treat "no
identity" as a mismatch rather than as a value to compare. This RFC still
does not define an identity form for a non-32-byte key.

#### A2 — canonicalize an identity DID

```
parse_identity_did(did):
    if did starts with "did:octo:b":
        return Err(UnrecognizedShape)   # the legacy base32 form is not an identity form
    if CanonicalCodec::parse(did, allow_legacy_bare = false) succeeds:
        return that wire form          # already canonical (or a signature form — see A2 note)
    if key = legacy_hex_did_to_key(did):
        return canonical_did_from_key(key)
    return Err(UnrecognizedShape)
```

**A2 note.** The first branch accepts a Signature DID, because the two forms
are indistinguishable from the bytes. This is not a hole in the rule: a
Signature DID names the key and a canonical DID names a hash of the key, so
the two never compare equal for the same key (Rule F8).

**A2 note, second paragraph.** The legacy base32 form (`did:octo:b<52>`) is
not an identity form and `parse_identity_did` rejects it **before** the codec
sees it. The codec's own legacy path is, at the time of writing,
**unreachable for that spelling**: `base32_lc_nopad_decode` turns 52 base32
characters into 32 bytes, and `legacy_to_wire` then demands 52 — so every
base32 input fails with `InvalidLength`, and the spelling is not a live
second spelling of one identity. The spelling that _is_ live is the
**signature** form, which the codec accepts because `wire_to_raw` verifies
only the payload's length. The base32 spelling is rejected everywhere in the
tree: the two reputation CLI parsers own two different 104-hex spellings of
the same 52 bytes, not the base32 one.

#### A3 — identity comparison

```
identity_dids_equal(a, b):
    ca = parse_identity_did(a)?;  cb = parse_identity_did(b)?
    return ca == cb
```

A comparison of two DIDs is made only through this function, never by string
equality on the raw values.

#### A4 — key recovery

```
the public key of an operator is the public key of the signer:
    signer.public_key_bytes() -> [u8; 32]      # Rule F5
```

No consumer recovers a public key from a DID. The canonical DID cannot yield
one (it is a hash), and the legacy hex forms are retired (Rule F3), so the
key-bearing DID forms disappear from the tree's inputs entirely.

#### A5 — the registry check

```
a registry that stores both a canonical hash and a public key MUST verify:
    mint(public_key).hash == stored_hash
```

A DID whose hash is not the mint of the stored key is rejected. Without this
check a key can be registered twice — once under its canonical DID and once
under a Signature DID whose payload is the key itself — and the registry would
hold two identities for one key (Rule F7).

#### A6 — the wallet index migration

```
migrate_wallet_index(index):
    if index.version == 1:
        for each record in index.records:
            key = record.pubkey_bytes -> Option<[u8; 32]>
            if key is None:
                mark the record unverified, keeping its spelling
                # a non-32-byte key has no canonical form (A1.1 as
                # amended by RFC-0976); the record is kept and the
                # migration continues
                continue
            new_did = canonical_did_from_key(key)
            map[record.did] = new_did
            record.did = new_did
        for each record's rotation_history event:
            if event.successor_did in map:
                event.successor_did = map[event.successor_did]
            else:
                mark the event non-lookup-bearing    # the successor is not in the record set
        if index.active_did in map:
            index.active_did = map[index.active_did]
        re-sort index.records by the new DID string
        index.did_migration = map          # the old-to-new mapping, in the index file
        index.version = 2
```

The successor DID is rewritten through the same map, so a rotation event
points at the successor's canonical DID. A successor that is not in the record
set (rotated out and pruned) keeps its stored DID and is marked
non-lookup-bearing: it is a historical label, and the live comparison
against it — a direct string comparison between a live key's DID and the
stored successor DID — is made canonical (Rule F4) rather than exact.

**Amended by RFC-0976 (2026-11-28).** A record the migration cannot
canonicalize is **marked** and the migration continues: the record is kept,
keeps its spelling, is marked unverified (RFC-0976 Rule G7), is excluded from
the verified set, and is reported. The migration aborts as a whole only on a
row it cannot **read**. The cases are a record whose key is not 32 bytes wide,
a record whose stored DID contradicts its own key, and two records that would
land on one canonical DID; in the last two the records are kept and neither is
rewritten, because merging two records into one is not the migration's
decision to make. A marked record keeps the spelling it was found under, so
the index holds it and the **mark** is what says the index does not vouch for
it.

**Why the abort was wrong.** An abort over one doubtful record left **every**
record in the index under its legacy spelling, so one record's doubt cost
every other record its canonical form. The doubt was not even about an
identity: a key of another width is not a holder identity at all (RFC-0976
Rule G3), so there was nothing to verify and nothing to lose. The rule this
amendment applies is the one §Data Migration Mechanism item 5 already states:
**a doubt about one row must not strand every other row.**

### Rules

- **Rule F1 — one identity form.** A field whose meaning is "which identity"
  carries the **canonical DID**. No other form may appear in such a field.
- **Rule F2 — the signature form is envelope-only.** The signature form may
  appear only in the envelope's `from_did` and `signer_did` fields. It MUST
  NOT be used as an identity identifier, in an operator-facing string, in a
  stored record, or in a CLI argument.
- **Rule F3 — the legacy hex forms are retired.** No producer emits a legacy
  hex DID. A boundary MAY accept one as input only while the artifact it
  belongs to has not yet been migrated; after that artifact's migration
  ships, the boundary MUST reject it with a diagnostic that names the
  retired form and points at the canonical form.
- **Rule F4 — identity comparisons are canonical.** Two DIDs compared for
  identity are compared through A3, never by string equality on raw values.
  A legacy hex input canonicalizes by decoding the key it embeds, so the
  comparison is correct across the form change without any data migration.
- **Rule F5 — a key comes from the key.** A consumer that needs a public key
  obtains it from the signer or key holder that owns it. It MUST NOT decode a
  key out of a DID, and it MUST NOT treat a canonical DID as key-bearing. The
  same rule binds a DID that is used as a **storage key**: a spend-ledger
  row's holder DID MUST be the canonical DID **derived from the holder's key**,
  and the holder's key is carried by the paid-query payload and proven by a
  key-holder proof (RFC-0975 Rule P1). A hint that is not that canonical DID
  MUST be refused rather than used.
- **Rule F6 — the substrate derives the DID.** A DID that a signer reports is
  derived by the substrate from the signer's key. A CLI MUST NOT assemble one
  from key bytes by string formatting.
- **Rule F6.1 — one key, one accessor string.** A type that exposes both an
  identity-DID accessor and a `CapabilitySigner::did()` implementation MUST
  return the same string from both. The wallet's identity type is the case in
  point: `IdentityKey::did()` and `<IdentityKey as CapabilitySigner>::did()`
  return two different spellings of one key today, which is how a minted
  capability bundle and the issuer's own wallet record end up naming one
  issuer two ways.
- **Rule F7 — one key, one identity.** A registry that stores a DID and the
  public key behind it MUST verify the A5 check on write, so that one key
  cannot be registered under two spellings. The check is
  `mint(public_key).hash == stored_hash`.
- **Rule F8 — parsers own one form.** A parser MUST NOT accept a shape it
  does not own **except where the shape is indistinguishable from a shape it
  does own at the byte level**; in that case the parser MUST accept it and
  MUST report a shape-agnostic mismatch. A boundary that cannot distinguish
  the accepted value from another form MUST NOT store it in an identity
  field: it MUST obtain the identity form from the key holder (Rule F5)
  instead: it receives the key, derives the DID, and verifies the holder's
  proof of possession (RFC-0975 Rule P1). A boundary that holds only the
  string MUST treat the value as unverified and MUST NOT record it as an
  identity. A shape it does own but that it cannot canonicalize MUST be
  rejected with a diagnostic naming the shape, not with a generic mismatch.
- **Rule F9 — a DID in a primary key is migrated, never dual-written.** A
  table whose DID column is part of the primary key MUST have its rows
  rewritten by a data migration. Dual-writing the two spellings is forbidden:
  the two spellings partition one identity's records, and every allowance
  or balance filed under the identity is then counted per spelling.
- **Rule F10 — a content address over a DID moves with it.** A content
  address computed over a DID string changes when the form changes. The
  migration MUST recompute it, and MUST record the old-to-new mapping.
- **Rule F11 — a DID that keys an index is stored in canonical form.** Any
  ledger, map or table whose key includes a DID MUST store and look up the
  canonical form (A2), and a pre-existing entry whose key is a legacy form
  MUST be rewritten by the artifact's migration, exactly as a primary-key
  column is (Rule F9). A lookup under the canonical spelling MUST NOT miss a
  record that is filed under a legacy spelling.

### Data Migration Mechanism

The substrate's `Migration` trait is SQL-only — it exposes a `sql()` method
and nothing else — and the canonicalization (hex decode → BLAKE3 →
base58btc) is not expressible in the storage dialect: there is no hash
function and no base58 encoder there. A DID migration MUST therefore be
implemented as a **Rust-side data migration** owned by the artifact's crate,
run inside the substrate's transaction where the artifact supports one. This
RFC does not extend the `Migration` trait.

A DID migration MUST:

1. read every row of the affected table or map;
2. compute the new key and any new content address;
3. write the rewritten row — for a primary key, as a delete and an insert
   under the new key, never an in-place update of the key columns;
4. record the old-to-new mapping required by Rule F10. The mapping is
   written to a migration record owned by the artifact's crate — for the
   wallet index, a `did_migration` map in the index file itself (version 2
   carries `old_to_new`); for a SQL table, a `did_migration_map` row in the
   same schema. The mapping is written in the same transaction as the
   rewrite;
5. a row it cannot canonicalize is **marked** and the migration continues: the
   record is kept, marked unverified, excluded from verified aggregates, and
   reported (RFC-0976 Rule G7). The migration aborts as a whole only on a row
   it cannot **read**.

A migration MUST be idempotent: running it twice produces the same state,
and running it on already-migrated state is a no-op.

### Lifecycle Requirements

```mermaid
stateDiagram-v2
    [*] --> Legacy
    Legacy --> Canonical : the artifact's migration runs
    Canonical --> Canonical : re-run (no-op)
    Legacy --> Legacy : the migration aborts (a row cannot be read)
    Legacy --> Marked : a row cannot be canonicalized (the row is kept and marked)
    Marked --> Marked : re-run (no-op)
```

| From                                     | To                                          | Trigger                                  | Deterministic? | Side Effects                                                                                                                                                                      | Signing Requirement                                                  |
| ---------------------------------------- | ------------------------------------------- | ---------------------------------------- | -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| wallet index v1                          | wallet index v2                             | the wallet store opens a version-1 index | yes            | the index is rewritten in memory and written back as version 2; the records are re-sorted by the canonical DID; a record the migration cannot canonicalize is **marked** and kept | none — the rewrite is local and derived from the stored key material |
| wallet index v2                          | wallet index v2                             | the wallet store opens a version-2 index | yes            | none                                                                                                                                                                              | none                                                                 |
| spend-ledger row, legacy spelling        | spend-ledger row, canonical spelling        | the ledger's data migration runs         | yes            | the row's key is rewritten; the mapping is recorded                                                                                                                               | none                                                                 |
| spend-ledger row                         | spend-ledger row, canonical spelling        | a non-canonical holder DID is presented  | yes            | the write is refused; no row is created                                                                                                                                           | none                                                                 |
| vault row, legacy spelling               | vault row, canonical spelling               | the vault's data migration runs          | yes            | the row is deleted and re-inserted under the new primary key with a recomputed `vault_id`; the old-to-new mapping is recorded                                                     | none                                                                 |
| role binding, legacy spelling            | role binding, canonical spelling            | the binding store is read                | yes            | the in-process store is re-keyed in memory on read; nothing is persisted, so there is no migration and no stored row to rewrite                                                   | none                                                                 |
| nonce counter namespace, legacy spelling | nonce counter namespace, canonical spelling | the counter is read                      | yes            | the in-process counter map is re-keyed in memory on read; the counter is process-local and resets on restart, so no high-water mark is carried across processes                   | none                                                                 |
| any artifact, migrated                   | any artifact, migrated                      | the migration is re-run                  | yes            | none                                                                                                                                                                              | none                                                                 |

**Liveness.** No liveness check applies: a migration is operator-initiated and
does not progress on its own. An artifact that has not been migrated stays in
its pre-migration state, which remains readable and consistent.

**Recovery.** A migration that aborts leaves the artifact unmigrated and
readable in its pre-migration form; the artifact is not left half-written,
because the rewrite is transactional where the substrate supports a
transaction and aborts as a whole where it does not.

**Time bounds.** The deprecation window for an artifact closes when that
artifact's migration ships. There is no global deadline: the window is
per-artifact, and the artifact's own migration is what closes it.

### Determinism Requirements

Every derivation in this RFC is deterministic: the canonical DID of a key is
a pure function of the key (A1); canonicalization is a pure function of the
input string (A2); the comparison is a pure function of its inputs (A3); the
registry check is a pure function of the stored pair (A5). The migrations
are deterministic functions of the stored state: the same input state yields
the same output state, including the record ordering (which is re-sorted by
the canonical DID string) and the recomputed content addresses.

### RFC-0008 Execution Class Mapping

| Operation                | Execution class | Notes                                                                 |
| ------------------------ | --------------- | --------------------------------------------------------------------- |
| Canonical DID derivation | deterministic   | pure function of the key                                              |
| Canonicalization         | deterministic   | pure function of the string                                           |
| Identity comparison      | deterministic   | pure function of the two strings                                      |
| Registry write check     | deterministic   | pure function of the stored pair                                      |
| Wallet index migration   | deterministic   | pure function of the index; idempotent                                |
| Spend ledger migration   | deterministic   | pure function of the row set                                          |
| Vault migration          | deterministic   | pure function of the row set; the old-to-new mapping is deterministic |

### Error Handling

| Condition                                                         | Surface                                                                             | Behaviour                                                                                                                                                                               |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A legacy hex DID at a boundary whose artifact is migrated         | `DidError::LegacyFormExpired`                                                       | rejected; the diagnostic names the retired form (the codec's message already does) and points at the canonical form                                                                     |
| A legacy hex DID at a boundary whose artifact is not yet migrated | —                                                                                   | canonicalized (A2) and used                                                                                                                                                             |
| A DID that is neither canonical nor a legacy hex form             | `DidError::UnrecognizedShape`                                                       | rejected                                                                                                                                                                                |
| A signature-form DID presented in an identity field               | `DidError::UnrecognizedShape` is **not** available — the bytes are canonical-shaped | the comparison fails as a plain inequality; the diagnostic says "does not match" and MUST NOT claim the form was rejected                                                               |
| A signer whose key width is not the width the consumer needs      | `RoleError::SigningFailed` / `BindingError::SignatureInvalid`                       | rejected; the message names the expected width                                                                                                                                          |
| A registry write whose DID hash is not the mint of the key        | registry-specific error                                                             | rejected (Rule F7)                                                                                                                                                                      |
| A migration that cannot recompute a content address               | migration-specific error                                                            | the migration aborts; the artifact is left unmigrated                                                                                                                                   |
| A wallet record whose key width is not 32 bytes                   | migration diagnostic                                                                | the record is **marked** and the migration continues; the index is written back at version 2, the marked record keeps its legacy spelling, and the mark is reported (RFC-0976 Rule G7). |

The diagnostics MUST name the form that was rejected, except in the
signature-form case where the bytes do not permit naming it. The existing
`DidError` has no variant that names a specific legacy spelling; the
vocabulary module's `parse_identity_did` MAY return `LegacyFormExpired` for
both hex spellings, and the message MAY name the spelling by including the
retired form's shape in the boundary's own error, not by adding a variant to
`DidError`. A generic "does
not match" is the failure mode this RFC exists to remove: it is what made the
wallet's identity and the capability signer's DID look like a signing
mismatch when it was a spelling difference.

## Performance Targets

| Operation                          | Target                 | Rationale                                                                                                     |
| ---------------------------------- | ---------------------- | ------------------------------------------------------------------------------------------------------------- |
| Canonical DID derivation           | ≤ 1 µs per call        | one BLAKE3 hash plus one base58btc encode; runs at identity creation and at boundary writes, not per envelope |
| Canonicalization of a legacy input | ≤ 2 µs per call        | one base58btc decode plus one BLAKE3 hash; runs on boundary reads of a legacy artifact                        |
| Identity comparison                | ≤ 2 µs per call        | two canonicalizations plus a 44-byte comparison                                                               |
| Wallet index migration             | ≤ 1 ms per 100 records | one hash and one base58 encode per record, plus one sort                                                      |
| Registry write check               | ≤ 1 µs per write       | one BLAKE3 hash, replacing a write that already does one                                                      |

No hot path gains more than one hash and one base58 operation. The wire
_shape_ is unchanged; the _value_ of the capability bundle's and the
capability token's `issuer_did` changes when its producer is updated
(Phase 1), so a peer that stores or compares that field sees a change of
value, not of format.

## Implicit Assumptions Audit

| Assumption                                                                                                                                                                                                                                                  | Where Relied Upon                                    | Blast Radius if False                                                                                                                                                                        | Mitigation / Status                                                                                                                                                                                                                               |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The RFC-0010 canonical DID is the form the mesh, the issuer node and `AudienceId` already validate                                                                                                                                                          | Design Goal G1; the choice of target form            | the target form changes and the migration table is rewritten                                                                                                                                 | verified in the tree                                                                                                                                                                                                                              |
| Every legacy hex DID embeds the raw public key, so it can be canonicalized — **for a 32-byte key**. The wallet's key is width-agnostic (`IdentityRecord.pubkey_bytes` is a `Vec<u8>`), and the RFC-0010 canonical derivation is defined over a 32-byte key. | Rule F4; A2; A6                                      | an identity whose key is not 32 bytes can be neither canonicalized nor migrated; its comparisons fail closed and its index row is left unmigrated                                            | The residual is **stated, not closed**: an identity in this substrate is an Ed25519 key, and a record whose key is another width keeps its existing spelling and is marked.                                                                       |
| The wallet's identity record stores the public key alongside the DID                                                                                                                                                                                        | A6                                                   | A6 cannot recompute the DID and the wallet index needs the operator to re-issue identities                                                                                                   | verified: the record carries the key material                                                                                                                                                                                                     |
| The spend ledger's budget is a prepaid per-`(holder_did, macaroon_id)` row, not an aggregate over a holder's rows                                                                                                                                           | Rule F9's justification; the severity classification | if the ledger aggregated over a holder's rows, a spelling split would merge the two budgets and the bypass would disappear; the per-row prepaid balance is what makes two spellings two rows | verified: the row is keyed by the pair and the budget is a per-macaroon balance                                                                                                                                                                   |
| `role_binding_hash` and `vault_id` are the content addresses computed over a DID, and the ZK capability message root hashes the holder DID into the signed message                                                                                          | Rule F10; the migrations                             | each additional address needs its own rehash and mapping                                                                                                                                     | **verified**: the binding hash is `BLAKE3(canonical_body_bytes(...))` over a body that embeds `operator_did`; the vault derivation is `BLAKE3("cipherocto/vault/v1/" ‖ chain_id ‖ owner_did ‖ asset_id)`; the ZK message root hashes `holder_did` |
| The mesh peer table stores whatever the canonical codec accepts, which includes the signature form — **not** the canonical form only                                                                                                                        | the inventory row and Rule F11                       | the peer table keeps two records for one peer key                                                                                                                                            | **not verified — corrected**: the peer table is a DID-keyed store that Rule F11 covers; it needs a rewrite on load and a boundary that stores the canonical form                                                                                  |
| The canonicalization is not expressible in the storage dialect, so the migrations are Rust-side                                                                                                                                                             | §Data Migration Mechanism                            | the migration mechanism named here does not exist                                                                                                                                            | verified: the substrate's migration trait is SQL-only                                                                                                                                                                                             |
| **Identity stability** — the RFC changes the DID string that names a key without changing the key                                                                                                                                                           | every rule                                           | a stored identity that is not rewritten keeps a retired spelling and becomes unreachable by canonical lookup                                                                                 | mitigated by A6 and by the inventory rewrite; residual: pruned rotation successors, which are marked non-lookup-bearing                                                                                                                           |
| **Upgrade safety** — the code change (Phases 1–2) and the data migration (Phase 3) ship separately                                                                                                                                                          | §Implementation Phases                               | a mixed-version window in which a producer writes the canonical form while a store still holds the legacy form                                                                               | ACCEPTED RISK: the window is one-sided and fails closed — a lookup under the new spelling finds no legacy row rather than the wrong one; the deadline is the Phase 3 ship                                                                         |
| **Operator trust** — the operator runs the migrations                                                                                                                                                                                                       | §Data Migration Mechanism                            | a skipped migration leaves an artifact in the legacy form, readable and consistent                                                                                                           | mitigated by the boundary rules, which reject legacy input once the migration ships                                                                                                                                                               |
| **Platform trust** — the storage substrate applies a migration atomically where it can                                                                                                                                                                      | §Data Migration Mechanism                            | a partially applied migration                                                                                                                                                                | mitigated by the marking rule: a row that cannot be canonicalized is marked and the migration continues, and the migration aborts only on a row it cannot read                                                                                    |
| **Time source** — none of the derivations depend on a clock                                                                                                                                                                                                 | all algorithms                                       | none                                                                                                                                                                                         | verified                                                                                                                                                                                                                                          |
| **Network partition** — none of the migrations require the network                                                                                                                                                                                          | §Data Migration Mechanism                            | none                                                                                                                                                                                         | verified                                                                                                                                                                                                                                          |
| **Configuration** — the migrations are not behind a feature flag                                                                                                                                                                                            | §Implementation Phases                               | an operator cannot defer a migration that a boundary depends on                                                                                                                              | the boundary rules close the window per artifact, so a deferral is safe until the artifact's own migration ships                                                                                                                                  |
| **Resource availability** — the wallet index migration holds the index in memory                                                                                                                                                                            | A6                                                   | a very large index costs memory during the rewrite                                                                                                                                           | bounded by the index's own size; the rewrite is in place                                                                                                                                                                                          |

## Security Considerations

**The vote ledger's uniqueness key is the security-relevant failure.** The
vote ledger is keyed by the raw voter DID string and the duplicate-vote check
consults that key. Two spellings of one voter's DID are two keys, so the
same identity can vote twice on one proposal — a governance-level bypass
that no comparison rule catches, because the comparison and the uniqueness
check are different code paths. Rule F11 is what closes it: the index is
keyed by the canonical form, and the receipt's `voter_did` is written in it.

**Rule F4 and Rule F11 must ship together on this path.** Rule F4 alone
relaxes the voter binding to accept any spelling of the signer's identity
while the uniqueness index is still keyed by the raw string, which makes the
duplicate-vote bypass reachable rather than hypothetical. Today the raw
string comparison pins the voter to exactly one spelling, so the check
cannot be evaded; that protection is a side effect of the strictness, and
Rule F4 removes the side effect. The two rules are therefore one unit.

**A spelling split in the spend ledger strands a prepaid balance; it is
not, on the evidence, a cap bypass.** The ledger's budget is a prepaid
per-macaroon balance filed under the pair `(holder_did, macaroon_id)`; there
is no aggregate over a holder's rows, so two spellings of one holder are two
_rows_, not two halves of one budget. The reachable failure is that a drain
under the spelling the row was not filed under finds no row and fails closed
— the ledger's error surfaces to the caller as `BudgetExhausted`, a
misleading diagnostic for a missing row — while the balance under the other
spelling sits undrawn.

The primitive that _would_ have to be closed for a double spend to exist is
`seed`'s upsert semantics: it **resets** the balance of an existing
`(holder_did, macaroon_id)` pair, so seeding the same macaroon twice under
two spellings would grant two budgets. The mint path cannot do that today —
every mint draws a fresh nonce and mints a fresh `root_id`, so the macaroon
id it seeds is new and the pair is new. The exposure is therefore an
availability failure plus a misleading diagnostic, and the defence is still
the same: the boundary's rejection of a non-canonical holder DID (Rule F8),
which must ship before any producer can write a second spelling. The
migration is ordered before the producer change for this artifact.

**The ledger's holder DID must be derived, not supplied.** The wallet node's
paid-query handler takes the holder DID as a hint rather than deriving it
from a holder it has authenticated. A hint that names a different spelling of
a holder's DID addresses a different row — the same row-splitting failure,
reachable without any migration. Rule F5's "a key comes from the key" applies
to the ledger key as much as to the role binding: the ledger's holder DID
MUST be the canonical DID **derived from the holder's key**, and a hint that
is not that MUST be refused rather than used. The deferral is over: the
paid-query payload carries the holder's key and a key-holder proof (RFC-0975
Rule P1), the wallet node derives the holder's canonical DID from that key,
and the ledger's holder column is written from the derived identity.

**The vault rehash is an availability failure, not a safety one.** A vault
whose `vault_id` moved is unreachable under its old address. The migration
records the old-to-new mapping so the old address resolves, and the rule
that the mapping be recorded (Rule F10) exists because an unrecorded
mapping is a lost vault.

**Rule F4 does not weaken a comparison.** Canonicalizing a legacy input
means decoding the key it embeds and re-minting it — the same key, the same
canonical DID. It does not make two different identities equal, and it does
not accept a DID whose key does not match the other side: the comparison is
still between two canonical DIDs derived from two keys.

**The retired forms were never secrets.** A legacy hex DID embeds the public
key in the clear, exactly as the canonical form's payload is a public hash of
the key. Retiring them leaks nothing and hides nothing; the reason to
retire them is that they are a second, incompatible spelling of an
identifier, not that they are dangerous.

**A migration that silently skips a row is worse than one that fails.** Every
migration in §Data Migration Mechanism is required to be complete or to
abort. A partial migration leaves an identity partitioned across two
spellings, which is the failure Rule F9 exists to prevent.

**Replay, determinism and forgery.** Canonicalization is a pure function of
the input string and re-mints the same key, so it introduces no replay
surface: a replayed legacy DID canonicalizes to the same canonical DID and is
refused by the same uniqueness checks. No derivation in this RFC depends on a
clock, a nonce or a network round-trip, so no determinism violation is
introduced. No signature or proof is forged or re-verified by this RFC: the
canonical DID is a hash of the key, and a registry that verifies the A5 check
cannot hold one key under two identities. There is no consensus path or token
value that this RFC changes, so there is no economic exploit beyond the
governance-vote duplication that Rule F11 closes.

## Adversarial Review

| Threat                                                        | Impact | Addressed by                                                                                                                                                                                                                                            |
| ------------------------------------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| One key registered under two identities                       | MEDIUM | Rule F7 and A5; the registry write check                                                                                                                                                                                                                |
| One holder's allowance spent twice                            | HIGH   | Rule F5 (the ledger key is the canonical DID of the presented holder) and Rule F9 (no dual-write)                                                                                                                                                       |
| One voter voting twice                                        | HIGH   | Rule F11 (the uniqueness index is keyed canonically) and Rule F10 (the vote id is recomputed)                                                                                                                                                           |
| One operator holding two bindings                             | HIGH   | Rule F11 (the binding store is re-keyed, not duplicated)                                                                                                                                                                                                |
| A role-binding nonce reissued after a spelling change         | LOW    | Rule F11 (the counter map is re-keyed on read; the counter is process-local and resets on every restart, so the reissue is routine, not spelling-specific)                                                                                              |
| A legacy identity accepted after its artifact's window closed | LOW    | Rule F3 (the boundary rejects the retired form by name)                                                                                                                                                                                                 |
| A caller-supplied holder spelling addressing another row      | MEDIUM | Rule F5 (a hint that disagrees with the presented holder is refused); the derivation is **delivered** — the paid-query payload carries the holder's key and a key-holder proof, and the ledger's holder DID is derived from that key (RFC-0975 Rule P1) |
| A migration that leaves an artifact half-written              | HIGH   | §Data Migration Mechanism (a row it cannot canonicalize is **marked** and the migration continues; the migration aborts only on a row it cannot read; complete-or-abort)                                                                                |
| A signature-form DID recorded as an identity                  | MEDIUM | Rule F8 (a boundary that cannot distinguish it MUST obtain the identity form from the key holder instead)                                                                                                                                               |

## Adversary Analysis

### Decision Table

| Adversary                    | Capability                                                       | Target                                                 | Defence                                                                                                                                                | Residual                                                                                                                                                                                                                                                                                                                                                                      |
| ---------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ADV-1 — the speller          | supplies a legacy hex DID at a migrated boundary                 | get a legacy identity accepted after the window        | Rule F3: the boundary rejects the retired form by name                                                                                                 | none                                                                                                                                                                                                                                                                                                                                                                          |
| ADV-2 — the key-substituter  | supplies an operator DID for a key they do not hold              | pass the role-binding or attestation check             | Rule F5 + Rule F4: the comparison is between the signer's canonical DID and the canonicalized operator DID, and the signer's key is the one that signs | none                                                                                                                                                                                                                                                                                                                                                                          |
| ADV-3 — the splitter         | addresses the spend ledger under a second spelling of one holder | strand a prepaid balance, or spend one allowance twice | Rule F5: the ledger's holder DID is derived from the authenticated holder and a disagreeing hint is refused; Rule F9: the ledger is never dual-written | a row inserted directly into the table outside the API is out of scope; a **lone** signature-form row is indistinguishable from a canonical one and cannot be detected, which is why the mint protocol must carry the holder's public key — **delivered**: the mint request and the capability issue request carry the holder's key and a key-holder proof (RFC-0975 Rule P1) |
| ADV-4 — the double-registrar | registers one key under its canonical DID and its signature DID  | hold two identities for one key                        | Rule F7 + A5: the registry verifies the hash is the mint of the key                                                                                    | a registry that stores no public key — the agent registry, `holder_capabilities.json` — cannot make the check; such registries are out of scope for Rule F7, as the note under the inventory in §Data Structures records                                                                                                                                                      |
| ADV-5 — the confusing one    | puts a signature DID in an identity field                        | be treated as the canonical identity of a key          | Rule F8 + A2's note: the misuse fails closed at the comparison                                                                                         | the two forms stay indistinguishable in the bytes (RFC-0872 §Future Work item F1)                                                                                                                                                                                                                                                                                             |
| ADV-6 — the upgrader         | runs the migration twice                                         | corrupt the state                                      | the migrations are idempotent (§Data Migration Mechanism)                                                                                              | none                                                                                                                                                                                                                                                                                                                                                                          |
| ADV-7 — the partial upgrader | stops the migration midway                                       | partition an identity                                  | every migration is complete-or-abort (§Security Considerations)                                                                                        | a crash between two artifacts leaves the tree between versions; each artifact is independently consistent                                                                                                                                                                                                                                                                     |

### Multi-Round Review

Four rounds of adversarial review ran against this RFC (2026-11-15). The
per-round detail is in `docs/reviews/`; this is the summary.

| Round | Findings | Severity distribution               | Theme                                                                                                                                                                                                                           |
| ----- | -------- | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R1    | 19       | 1 CRITICAL, 7 HIGH, 8 MEDIUM, 3 LOW | the spend-ledger severity, the deprecation-window mechanics, the BLUEPRINT section gaps                                                                                                                                         |
| R2    | 21       | 1 CRITICAL, 8 HIGH, 8 MEDIUM, 4 LOW | three false premises (the spend ledger's writer, the wallet key's width, the error variant), the vote ledger's content address, the agent registry's moving `agent_id`, eight uncovered comparison sites                        |
| R3    | 20       | 3 CRITICAL, 8 HIGH, 7 MEDIUM, 2 LOW | the spend ledger's split is reachable today, A6's abort-or-skip contradiction, F4 and F11 as one unit, the phase assignments                                                                                                    |
| R4    | 16       | 0 CRITICAL, 3 HIGH, 8 MEDIUM, 5 LOW | the spend ledger's split strands rather than doubles, the canonical DID is not always parseable by the codec, the mitigation does not reach the only writer, the Decision Table's shape, the missing Multi-Round Review section |

60 findings across rounds 1–3 were closed; round 4's 16 were closed in the
same pass as the implementation of Phase 1. **No finding remains open.**
Two findings were corrected in the other direction — the review's own
conclusions were checked against the code and found to need correction, not
just the RFC: the base32 spelling that R3 named as the reachable second
spelling is rejected by the codec (the live one is the signature form), and
the "present cap bypass" that R3 and R4 both doubted is a stranded balance
rather than a double spend, because `seed`'s upsert-reset is the only
primitive that could create one and the mint path cannot reach it.

### Severity Classification

| Finding                                                                                            | Severity | Status                                                                                                                                                      |
| -------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| One identity can vote twice because the vote ledger is keyed on the raw voter DID                  | HIGH     | closed by Rule F11 (the uniqueness index is keyed canonically) and Rule F10 (the vote id is recomputed over the canonical DID)                              |
| One operator can hold two role bindings because the binding store is keyed on the raw operator DID | HIGH     | closed by Rule F11 and the binding-store rewrite                                                                                                            |
| A role-binding nonce can be reissued because the counter namespace is keyed on the raw DID         | LOW      | closed by Rule F11's in-memory re-keying; the counter is process-local and resets on every restart, so the reissue is routine rather than spelling-specific |
| A prepaid balance is stranded because the ledger is addressed under a second spelling              | HIGH     | closed by Rule F5's derivation requirement and Rule F9's boundary rejection                                                                                 |
| `vault_id` moves without a rehash                                                                  | HIGH     | closed by Rule F10 and the vault migration                                                                                                                  |
| The wallet's identity and the capability signer's DID disagree for one key                         | HIGH     | closed by Rule F6.1 and the canonical default                                                                                                               |
| A registry can hold one key under two DIDs                                                         | MEDIUM   | closed by Rule F7 and A5                                                                                                                                    |
| A doc comment calls a non-canonical form canonical                                                 | LOW      | closed by Rule F2 and the doc sweep in §Key Files to Modify                                                                                                 |

## Economic Analysis

Not applicable. This RFC grants no authority, consumes no stake, and moves no
token. It changes the spelling of an identifier.

## Compatibility

**Breaking, and deliberately so.** Every boundary that validates a DID
against the RFC-0010 canonical codec — the mesh peer table, the capability
issuer node, `AudienceId` — already rejects the two hex forms. This RFC
makes the tree's _producers_ agree with those validators instead of
producing DIDs that the tree's own consumers reject.

**Not breaking.** The wallet's stored identities, the role bindings, the
governance receipts and the domain-coordinator attestations keep working
across the change, because Rule F4 compares in canonical form and the
canonicalization of a legacy input is derivable from the input alone. The
governance _uniqueness_ index is the exception the RFC calls out and fixes
under Rule F11: it is keyed, not compared, and a keyed index is rewritten
rather than canonicalized on read.

**Breaking, and scoped.** The spend ledger and the vault table have boundary
rules installed, and any row filed under a legacy spelling is rewritten by
their migration.

The CLI's `capability mint --holder-did` accepts only a canonical identity
DID. A capability minted against a legacy-hex holder DID is not re-mintable
by the CLI until the holder's DID is canonical — the operator re-mints once,
deliberately, which is the one re-mint G3 permits.

**Wire compatibility.** The RFC-0872 envelope is untouched. The signature
form stays where RFC-0872 put it, and the canonical form was already the
form the mesh peer table uses. The capability bundle v2's `issuer_did`
changes value when its producer is updated; already-issued bundles are not
rewritten, and a boundary that requires a canonical `issuer_did` rejects
them once that boundary's artifact is migrated.

## Test Vectors

### TV-0873-1 — the canonical DID of a fixed key

```
pk = 000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
canonical_did_from_key(pk) = CanonicalCodec::raw_to_wire(CanonicalCodec::mint(pk))
```

The expected value is fixed by the derivation; the test pins that the
derivation is the RFC-0010 one and that the function is a pure function of
the key.

### TV-0873-2 — both legacy hex forms canonicalize to the same DID

```
legacy_marked_hex_did_from_key(pk) = "did:octo:0x" ‖ hex(pk)
legacy_unmarked_hex_did_from_key(pk) = "did:octo:"    ‖ hex(pk)
parse_identity_did(marked) = parse_identity_did(unmarked) = canonical_did_from_key(pk)
```

This is the vector that makes Rule F4 work: the two retired spellings of one
key are the same identity.

### TV-0873-3 — the signature form is not the canonical form

```
signature_did_from_key(pk) ≠ canonical_did_from_key(pk)
```

Both begin `did:octo:z` and both carry a 32-byte base58btc payload; their
lengths need not match (a 32-byte payload is 42–44 characters depending on
its leading bytes). The test pins that they differ, which is the property
that makes A2's note (a signature DID never equals a canonical DID of the
same key) true.

### TV-0873-4 — a 42-character canonical DID is parseable

A canonical DID whose payload is 42 characters (a 32-byte base58btc value
whose encoded magnitude is small enough — roughly one key in 256) is
**rejected** by `CanonicalCodec::parse` and **accepted** by
`parse_identity_did`, which uses `wire_to_raw` and accepts the full 42–44
range.

### TV-0873-5 — the registry rejects a mismatched pair

```
mint(pk_a).hash ≠ hash_of(pk_b)  =>  the write is rejected
```

### TV-0873-6 — a legacy operator DID still binds

A signer whose canonical DID is `C` selects a role with an operator DID that
is the legacy marked hex form of the same key. The selection succeeds, and
the recorded binding's operator DID is the canonical DID `C`.

### TV-0873-7 — the wallet index migration is idempotent

Migrating a version-1 index twice produces byte-identical output to
migrating it once, and the migrated index contains no legacy form.

### TV-0873-8 — a signature-form DID is never recorded as an identity DID

```
signature_did_from_key(pk) = "did:octo:z" ‖ base58btc(pk)
parse_identity_did(signature_did_from_key(pk)) = Ok(signature_did_from_key(pk))   # A2 cannot distinguish
a binding produced from that input MUST record the canonical DID canonical_did_from_key(pk), or be rejected
```

The test pins that no identity field stores a value that `parse_identity_did`
returned unchanged from a signature-form input. A boundary that cannot make
that distinction MUST obtain the identity form from the key holder (Rule F5)
instead of recording the parsed value; a boundary that holds only the string
MUST treat it as unverified and MUST NOT record it as an identity.

### TV-0873-9 — the vote ledger rejects a second vote under another spelling

A voter casts one vote with the canonical spelling of its DID and a second
with the legacy marked hex spelling of the same key. The second vote MUST be
refused as a duplicate, because the ledger's index is keyed canonically
(Rule F11).

## Alternatives Considered

### Alternative A — keep the hex forms and only rename them

Rejected. It leaves four spellings of one key and leaves the wallet's
identity unparseable by the tree's own canonical validators. It fixes the
wording and not the problem.

### Alternative B — make the signature form the identity form

Rejected. The signature form's payload is the raw key; the canonical form's
payload is a hash of the key. If the signature form were the identity form,
the DID registry would key one key under its key bytes and under
`blake3(key)` — two identities for one key (Rule F7), and a hash collision
between a key and a canonical hash would be a key-substitution bug.

### Alternative C — migrate everything to the signature form

Rejected for the same reason as Alternative B, and because it contradicts
RFC-0010 without amending it.

### Alternative D — change the wire format so the forms are distinguishable

Rejected **for this RFC**. It is RFC-0872 §Future Work item F1, and it is a
Layer 1 envelope break. This RFC does not need it: the two forms live in
disjoint fields, and Rule F8 makes the misuse fail closed.

### Alternative E — dual-write the primary-key tables

Rejected by Rule F9. Dual-writing is the cheapest-looking option and the
most dangerous: it partitions the spend ledger by spelling, and the balance
is filed per spelling.

### Alternative F — canonicalize on read instead of rewriting keyed indexes

Rejected by Rule F11. It works for a comparison and fails for a uniqueness
key: two spellings of one voter are two keys, and the duplicate-vote check
consults the key, not the comparison.

### Alternative G — do the migration in one release

Rejected. The code-side change (this RFC's rules as code) and the data
migrations are separable, and the data migrations are the risky part. The
phases in §Implementation Phases exist so that the safe part can land and be
observed before the part that rewrites a spend ledger.

## Implementation Phases

### Phase 1 — the vocabulary and the safe producers

The `octo-ident` vocabulary module (A1, A2, A3, A4), RFC-0872's helpers
reduced to delegations, `CapabilitySigner::did`'s default switched to the
canonical DID, the role-binding and domain-coordinator paths switched to
Rule F5 (the key from the signer) and Rule F4 (the comparison in canonical
form), the CLI's operator DID derived rather than assembled (Rule F6), the
identity registry's Rule F7/A5 write check (`crates/octo-ident-storage/src/did_registry.rs`),
and the wallet node's mint handler's `issuer_did` corrected to the canonical
form. `bind_domain_coordinator` gains an operator-public-key parameter, so
that Rule F5 can be satisfied — its current signature takes only a DID
string.

The governance vote path's Rule F4 comparison
(`crates/octo-governance/src/vote.rs`) lands **in the same phase as** Rule
F11's write-time canonicalization of the receipt's `voter_did` and the
canonical index key. F4 and F11 are a single unit: landing F4 alone makes
the raw-key duplicate check evadable by spelling, which is the bypass
§Security Considerations describes.

The wallet node's mint handler derives the bundle's `issuer_did` from the
vocabulary module (A1), not by formatting the key bytes into a DID string
(Rule F6). Phase 1 therefore leaves the issuer named two ways for the
duration of the window — the bundle's `issuer_did` is canonical while
`IdentityKey::did()` is still the hex form until Phase 2 — and Rule F6.1's
one-accessor rule is satisfied in Phase 2, not Phase 1.

The domain-coordinator binding's operator key comes from the signer (Rule
F5). Where the operator DID names a different key from the signer, the
binding's `domain_coordinator_id` and `binding_hash` change; the change is
recorded as a Rule F10 mapping by the binding's owner.

Nothing in this phase rewrites stored state; the stored state stays readable
because Rule F4 canonicalizes on read.

**Mission `0873a`.**

### Phase 2 — the wallet's own identity and the artifacts that store it

The wallet's identity index version bump and the A6 migration, the agent
registry rewrite, the **macaroon holder registry** (`holder_capabilities.json`,
`crates/octo-cap-macaroon/src/holder_persist.rs`) rewrite, the **stoolap
holder registry** (`crates/octo-ident-storage/src/holder_registry.rs`) holder
and audience DID rewrite, and the wallet's `IdentityKey::did()` switched to
the canonical form. This phase changes what
the wallet _writes_; the migrations change what it _reads_. The version gate
in the identity store MUST accept version 1 and version 2 on read; a
version-1 index is migrated in memory and written back as version 2, and any
other version is still rejected.

The governance attestation path (`crates/octo-governance/src/attest.rs`)
canonicalizes the envelope's `subject_did` and `signer_did` and recomputes
`attestation_id` in the same phase as the wallet's `IdentityKey::did()`
switch, because that switch moves the signer's DID and therefore moves every
attestation's content address (Rule F10). The old-to-new `attestation_id`
mapping is recorded by the artifact's crate in the same phase.

**Mission `0873b`.**

### Phase 3 — the keyed indexes and the primary-key tables

The governance vote ledger's write-time canonicalization (the ledger is
in-memory, so there is nothing stored to re-key — the receipt's `voter_did`
is canonicalized before it is recorded, the index is keyed by the canonical
form, and `vote_id` is recomputed over it), the role-binding store's
re-keying, the nonce counter's in-memory re-keying, and the boundary rules for
the two tables whose DID column is part of a primary key: the stoolap
`spend_ledger` (`quota-router-storage`) rejects a non-canonical holder DID
and refuses a holder hint that is not the canonical DID of the presented
holder, and the vault table rejects a non-canonical owner DID. The eviction
of any pre-existing non-canonical row, and the vault's `vault_id` rehash with
its old-to-new mapping (Rule F10), are specified here for the case where a
writer exists.

The CLI's capability mint path rejects a holder DID that is not a canonical
identity DID (Rule F8). This is a deliberate break: a holder whose capability
was minted against a legacy-hex holder DID must re-mint. It lands in the
same phase as the spend-ledger's boundary rule, so that a holder is never
refused a mint while its ledger row is still filed under the legacy
spelling.

**The wallet node's mint handler derives rather than inspects.** The issuer
of a capability does not hold the holder's key — that is what a capability
is — so the handler cannot sign as the holder. The mint request does carry
the holder's public key and a key-holder proof (RFC-0975 Rule P1), so the
handler derives the holder's canonical DID from that key, verifies the proof
of possession, and refuses an asserted `holder_did` that does not name that
key; the token's holder field is derived rather than copied, and the asserted
field survives only as a non-authoritative echo (RFC-0976 Rule G5). The
ledger's path is the same: the paid-query payload carries the holder's key
and a key-holder proof, and the wallet node derives the holder's canonical
DID from it (Rule F5) before the row is written. The consequence is a break
that is disclosed here rather than hidden: a capability minted before the
request carried the key keeps the spelling it was minted with, so a holder
whose capability was minted under a spelling the boundary cannot verify must
re-mint — the same break the CLI mint path is given above.

The mesh peer table's `peer_did` is canonicalized on load and the record
re-keyed (Rule F11); the table's validator accepts the signature form, so
two spellings of one peer are two records today.

The governance attestation's canonicalization and `attestation_id` recompute
and the ZK capability message root's holder-DID binding
(`crates/octo-cap-zk/src/lib.rs`,
`crates/quota-router-core/src/zk_verify/capability.rs`) are installed here.

**Mission `0873c`.**

### Phase 4 — the remaining parsers and the doc sweep

The two reputation CLI parsers, which each own a different spelling of the
same 52 bytes, replaced by one that accepts the form the reputation
substrate emits; and the sweep of the doc comments, error strings and CLI
help that call a non-canonical form canonical — including the error strings
in `octo-ident`, where `DidError::LegacyFormExpired` names `DidCodec::mint`
while the callable type is `CanonicalCodec`.

**Mission `0873d`.**

## Key Files to Modify

| File                                                 | Change                                                                                                                                                                                                                                                                                  |
| ---------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-ident/src/did_forms.rs`                 | new — the vocabulary module                                                                                                                                                                                                                                                             |
| `crates/octo-ident/src/lib.rs`                       | the module's export                                                                                                                                                                                                                                                                     |
| `crates/octo-ident/src/registry.rs`                  | the `DidRegistry` trait doc states the A5 requirement as a MUST on every implementation                                                                                                                                                                                                 |
| `crates/octo-protocol/src/node.rs`                   | the two helpers delegate to the vocabulary module                                                                                                                                                                                                                                       |
| `crates/octo-cap-macaroon/src/signer.rs`             | the `did` default returns the canonical DID for a 32-byte key and **no identity** for a key of another width (A1.1 as amended by RFC-0976 Rule G3); the hex helpers are removed                                                                                                         |
| `crates/octo-wallet/src/identity.rs`                 | `IdentityKey::did()` becomes canonical; the `CapabilitySigner` impl returns the same value (Rule F6.1), and both report **no identity** for a key that is not 32 bytes wide (A1.1 as amended by RFC-0976)                                                                               |
| `crates/octo-wallet/src/identity_record.rs`          | the `Did` newtype, `IdentityRecord.did` and the module doc's claim that the canonical form is `did:octo:<encoded-pubkey>`                                                                                                                                                               |
| `crates/octo-wallet/src/identity_store.rs`           | the index version bump, the version gate and the A6 migration; the index carries the records A6 **marked** (RFC-0976 Rule G7), and the marks are reported                                                                                                                               |
| `crates/octo-wallet/src/agent_persist.rs`            | the agent registry rewrite                                                                                                                                                                                                                                                              |
| `crates/octo-wallet/src/agent.rs`                    | the holder-DID comparisons at the registry boundary use A3, and the `agent_id` derivation is recomputed after the holder-DID rewrite                                                                                                                                                    |
| `crates/octo-wallet/src/capability/dispatch.rs`      | the `subject_did` / `holder_did` linkage compares with A3                                                                                                                                                                                                                               |
| `crates/octo-wallet/src/capability/hop_envelope.rs`  | the next-hop DID comparison uses A3                                                                                                                                                                                                                                                     |
| `crates/octo-wallet/src/role_nonce.rs`               | the counter map is re-keyed on read (Rule F11); the counter is process-local and resets on restart                                                                                                                                                                                      |
| `crates/octo-cap-macaroon/src/holder_persist.rs`     | the holder registry rewrite                                                                                                                                                                                                                                                             |
| `crates/octo-ident-storage/src/did_registry.rs`      | Rule F7/A5: the registry verifies the mint of the stored key against the stored hash and rejects the write otherwise                                                                                                                                                                    |
| `crates/octo-ident-storage/src/holder_registry.rs`   | the holder and audience DID rewrite                                                                                                                                                                                                                                                     |
| `crates/octo-role/src/select.rs`                     | Rule F4 and Rule F5 in the selection and the handover request; the binding store's re-keying                                                                                                                                                                                            |
| `crates/octo-network/src/dc/admin_attest.rs`         | Rule F4 and Rule F5 in the domain-coordinator binding, including its new operator-key parameter                                                                                                                                                                                         |
| `crates/octo-governance/src/vote.rs`                 | Rule F4 in the voter binding and Rule F11 in the vote index                                                                                                                                                                                                                             |
| `crates/octo-governance/src/attest.rs`               | the attestation's DIDs are canonicalized and `attestation_id` is recomputed (Rule F10)                                                                                                                                                                                                  |
| `crates/octo-audit/src/receipt_read.rs`              | the `subject_did` filter compares with A3                                                                                                                                                                                                                                               |
| `crates/octo-network/src/specialized/node_record.rs` | the substrate accepts any `holder_did` string as today; the **owner** that writes it (`crates/octo-cli/src/commands/network.rs`) rejects a non-canonical holder DID (Rule F8), preserving the substrate's "no DID validation" decision                                                  |
| `crates/octo-mesh/src/peer_table.rs`                 | the peer DID is canonicalized on load and the record re-keyed (Rule F11); the boundary stores the canonical form                                                                                                                                                                        |
| `crates/octo-governance-core/src/receipt.rs`         | documentation only: the receipt's `voter_did` / `subject_did` / `signer_did` are the canonical form. The Layer A crate does not gain an `octo-ident` dependency; the canonicalization happens where the receipt is constructed, in `crates/octo-governance`                             |
| `crates/octo-cli/src/commands/identity.rs`           | Rule F6 in the operator signer                                                                                                                                                                                                                                                          |
| `crates/octo-cli/src/commands/capability.rs`         | the mint path rejects a holder DID that is not a canonical identity DID (Rule F8)                                                                                                                                                                                                       |
| `crates/octo-cli/src/commands/vault.rs`              | the vault index's owner DID is canonicalized on read (Rule F4)                                                                                                                                                                                                                          |
| `crates/octo-cli/src/commands/governance.rs`         | the signer's DID follows the wallet                                                                                                                                                                                                                                                     |
| `crates/octo-wallet-node/src/handlers/mint.rs`       | the bundle's `issuer_did` becomes the canonical form, derived through the vocabulary module (A1) rather than by string formatting (Rule F6); the mint request carries the holder's key and a key-holder proof, and the token's holder field is derived from that key (RFC-0975 Rule P1) |
| `crates/octo-wallet-node/src/handlers/paid_query.rs` | Rule F5: the ledger's holder DID is derived from the authenticated holder — the payload's key and its proof of possession — and a disagreeing hint is refused (RFC-0975 Rule P1)                                                                                                        |
| `crates/octo-cli/src/commands/network.rs`            | the reputation peer DID parser                                                                                                                                                                                                                                                          |
| `crates/octo-cli/src/commands/reputation.rs`         | the reputation DID parser                                                                                                                                                                                                                                                               |
| `crates/quota-router-storage/src/`                   | the spend ledger's Rust-side data migration and its boundary rejection                                                                                                                                                                                                                  |
| `crates/octo-vault/src/`                             | the vault's Rust-side data migration and its rehash. The vault substrate keeps its "owner DID is Layer B context, not validated here" decision; the boundary rejection lives in the owner that writes a vault row                                                                       |

## Future Work

- **FW-1 (closed as not needed by RFC-0976):** A wire-format tag that makes the
  canonical and signature forms distinguishable from the bytes. **Closed as
  not needed** by RFC-0976 — see RFC-0976 §Alternatives Considered.
- **FW-2:** The reputation identifier's wire form. RFC-0010 and RFC-0968
  disagree about it, and the tree currently emits the RFC-0010 shape under a
  `RecorderDid` whose structure is RFC-0968's. This RFC does not adjudicate
  that; it only removes the two CLI parsers that each invented their own
  spelling.
- **FW-3:** The asker's DID. The wallet's ask-publish path derives a DID in a
  fourth shape that no parser in the tree accepts, and changing it moves
  every ask's identifier. Out of scope here; it is a separate migration with
  its own content-address consequences.
- **FW-5:** The canonical codec's narrow `parse`. `CanonicalCodec::parse`
  requires a 43–44 character payload and therefore rejects the canonical DID
  of roughly one key in 256, whose base58btc payload is 42 characters. The
  vocabulary module works around it with `wire_to_raw`; the codec itself
  should widen its acceptance.
- **FW-4 (closed by RFC-0975):** The paid-query path's holder. **Closed** by
  RFC-0975: the paid-query payload carries the holder's key and a key-holder
  proof (RFC-0975 Rule P1), the wallet node derives the holder's canonical DID
  from that key and verifies the proof before the row is written, and the
  caller-supplied hint is gone rather than deprecated.

## Rationale

The defect is not that the tree is inconsistent in a way that produces wrong
answers today. It is that the tree names one key in several ways at once —
the canonical form, the signature form, the two legacy hex forms and the
legacy base32 form, of which the signature form is the one that reaches the
spend ledger today — and three documents claiming authority over the
spelling, and a set of boundaries that
bind a key to a recorded identity by comparing strings or by keying on them.
The first two make the system hard to reason about; the third makes it
fragile — every future change of spelling is a potential break, and two of
them have already happened.

The fix is to elect one identity form, retire the others, and make the
remaining comparisons and indexes independent of the spelling. The
comparison rule (F4) is what makes the change affordable: because a legacy
DID can be canonicalized from its own bytes, the paths that compare DIDs need
no data migration. The keyed-index rule (F11) is what makes it correct: the
places where a spelling change would partition one identity's records — the
vote ledger, the binding store, the nonce counter — are re-keyed rather than
tolerated.

Choosing the RFC-0010 canonical form is not a preference among equals. It
is the form the tree's own validators already accept — the mesh peer table,
the capability issuer node, `AudienceId`, the reputation identifier's wire
form — and the form the wallet's own doc comments already claim to use.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-11-15 | Initial draft. Names the seven DID string forms in the tree, elects the RFC-0010 canonical DID as the identity form, reserves the signature form for envelope signature fields, retires the two legacy hex forms, and specifies the per-artifact migration with the rules that make it affordable (F4, F5, F6.1) and the rules that make it correct (F9, F11).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1     | 2026-11-15 | Adversarial review rounds 1 and 2 applied (19 + 21 findings). Round 1 corrected the spend-ledger severity, the deprecation-window mechanics and the BYTEPRINT section gaps. Round 2 corrected three false premises (the spend ledger has a production writer; the wallet key is width-agnostic; `UnrecognizedShape` is the wrong error variant), the vote ledger's content address, the agent registry's `agent_id` as a moving content address, eight uncovered comparison sites, and the Adversarial Review table's columns. Added Rules F6.1 and F11, the §Data Migration Mechanism section, and FW-4.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.2     | 2026-11-15 | Adversarial review round 3 applied (20 findings). Round 3 corrected the spend ledger's severity — the split is reachable _today_, so it is a present cap bypass, not a prospective one — made A6 abort rather than skip, bound Rule F4 and Rule F11 into one unit on the governance vote path, and closed the phase assignments for the attestation, the ZK message root, the peer table and the CLI mint path.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 1.3     | 2026-11-15 | Adversarial review round 4 applied (16 findings; 0 CRITICAL, 3 HIGH, 8 MEDIUM, 5 LOW). The round corrected the spend ledger's severity: the split **strands** a prepaid balance rather than doubling it, because `seed`'s upsert-reset is the only primitive that could create a second budget and the mint path mints a fresh `root_id` per mint. It recorded that a canonical DID is **not always accepted by the codec's `parse`** (the codec requires a 43–44 character payload, and a 32-byte base58btc payload is 42–44 characters — about one key in 256 is rejected), which the vocabulary module works around with `wire_to_raw` (FW-5). It required the mitigation to reach the only writer: the issuer of a capability does not hold the holder's key, so the holder-side path owns the spelling and the re-mint consequence is disclosed rather than hidden. It added the two 104-hex recorder spellings and the ask shape to the forms table, the `### Multi-Round Review` section, the six-column Decision Table, the peer table's phase assignment, and the baseline pin.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.4     | 2026-11-15 | **Mechanism correction, verified empirically.** The round-3 finding that the spend ledger's spelling split is reachable _today_ stands; the spelling that reaches it was wrong. The legacy base32 spelling is **not** accepted by the canonical codec — `base32_lc_nopad_decode` turns 52 base32 characters into 32 bytes and `legacy_to_wire` then demands 52, so every base32 input fails with `InvalidLength`. The live second spelling is the **signature form**, which the codec accepts because `wire_to_raw` verifies only the payload's length. §Motivation, §Security Considerations, A2's note, the forms table and the mesh peer-table rows are corrected accordingly, and the two facts are pinned as tests (`octo-ident`'s `did_forms` module). The base32 spelling is recorded as an unreachable legacy path (FW-2).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.5     | 2026-11-15 | **Accepted.** Promoted from Draft after 4-round adversarial review (76 findings across R1–R4, all closed; R4 with 0 CRITICAL). Cross-RFC Consistency Checklist verified (shared types, token economics not applicable, execution class mapping, dependency graph, prerequisite alignment, section references, roles and authorities, implicit assumptions, adversary analysis, lifecycle requirements). Implementation mission `0873a` moved from `missions/deferred/` to `missions/open/` and claimed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 1.6     | 2026-11-15 | **Phase 1 landed.** Mission `0873a` implemented the rules as code: the `octo_ident::did_forms` vocabulary module (`canonical_did_from_key`, `signature_did_from_key`, `legacy_hex_did_to_key`, the two deprecated legacy producers, `parse_identity_did`, `identity_dids_equal`) with the RFC's test vectors, RFC-0872's two helpers reduced to delegations, `CapabilitySigner::did`'s default switched to the canonical form (with the A1.1 non-32-byte fallback), the role-binding and domain-coordinator paths moved onto "a key comes from the key", the governance vote path landing Rules F4 and F11 together, the identity registry's Rule F7/A5 write check, and the CLI's operator DID derived rather than assembled. The RFC's own §Key Files now describes a diff against the `865bac1f` baseline.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.7     | 2026-11-27 | **Phases 2 and 3 landed.** Mission `0873b` moved the wallet's own identity and the artifacts that store it: `IdentityKey::did()` and `<IdentityKey as CapabilitySigner>::did()` now return the same string — the canonical DID (Rule F6.1) — and the wallet index moved to version 2, with a version-1 index migrated on read by A6, written back as version 2, and refused for any other version. A6 rewrites each record's DID from that record's own `pubkey_bytes`, rewrites the active pointer and each rotation event's successor through the same map, marks a rotation event whose successor is not among the records as not-lookup-bearing, and re-sorts the records by the new DID. A record whose key is not 32 bytes **aborts** the migration: RFC-0873 A1.1 defines no identity form for such a key, and aborting is what keeps a migrated index free of legacy spellings. The migration records its old-to-new DID mapping **in the index file**, so a legacy DID that arrives afterwards is still recognized, and the lookup and select paths resolve through it. The governance attestation path canonicalizes the envelope's `subject_did` and `signer_did` and recomputes `attestation_id` over the canonical envelope (Rule F10), recording the old-to-new address. The agent registry rewrites a `holder_did` that is a legacy hex form of a key the wallet's index knows and recomputes the `agent_id` — which is a UUIDv5 over `<manifest_digest>:<holder_did>`, so rewriting the DID moves the id — recording the old-to-new id mapping in the registry file; the capability holder registry rewrites a `holder_did` that is a legacy hex form by A2, reports the entries it leaves untouched, and the list path compares canonically so the capability list still matches the wallet's own entries. In-place amendment. |
| 1.8     | 2026-11-27 | **Phase 3, the indexed artifacts, landed.** Mission `0873c` re-keyed the DID-keyed indexes and the primary-key tables: the vote ledger's index and the receipt's `voter_did` are canonical at write and the vote id is recomputed over the canonical DID, the role binding store canonicalizes the operator DID on read and re-keys a legacy binding, the role-nonce counter's map is re-keyed in memory on read, the mesh peer table re-keys `peer_did` to the canonical form on load (the data migration) while the operator-facing add path keeps the RFC's accepted-forms column for that artifact — the canonical form or the signature form, never the retired hex spelling — so an operator who typed a retired spelling is told so rather than having it silently rewritten, the CLI's capability mint path refuses a holder DID that is not canonical, and the spend ledger refuses a non-canonical holder DID on seed and on deduct and **rewrites** any pre-existing non-canonical row onto the canonical key when it opens, recording the old-to-new mapping (amended in v1.9, which replaced the eviction v1.8 described). The ZK mint boundary canonicalizes the holder DID before the message root is computed (Rule F10) and refuses a holder DID that is not a recognized identity form, and the verifier's holder-DID comparison becomes canonical (Rule F4) rather than a string equality. RFC-0958 is amended to v1.8 for the vectors whose fixture holder DIDs moved. The vault's boundary rule and canonical vault-id derivation are in; its **data migration is not**, and the mission names that as the remaining work with the reason — the `vaults` table has no writer that fills the row, so there is no row to re-key. In-place amendment.                                                                         |
| 1.9     | 2026-11-27 | **The spend ledger's migration rewrites its rows instead of evicting them.** The artifact table's spend-ledger row said that a non-canonical row "is evicted by the migration (Rule F9)", which contradicted §Data Migration Mechanism — a migration rewrites the affected rows and records the old-to-new mapping — and the literal consequence was the destruction of a prepaid balance, which is the holder's money. The ledger's open path now migrates a row onto the canonical key (a delete and an insert under the new key, carrying the macaroon id, the balance and the timestamp with it), records the old-to-new mapping in the `did_migration_map` table, and **aborts as a whole** on a row it cannot canonicalize: nothing is written, the ledger stays readable in its pre-migration form, and the reason is reported on the ledger. RFC-0862 is amended to v2.0.14 for the same reason. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.10    | 2026-11-27 | **The round-3 residuals are recorded, and two of them are closed.** The spend ledger's boundary rejection is a **vocabulary** refusal, not a canonicality proof: the canonical form and the signature form are byte-indistinguishable (A2), so the artifact row now says what the check actually proves. The migration gains the **two-spellings detection**: the signature form is invertible, so a row's canonical sibling is computable, and a ledger that also holds a row under that sibling is one identity with two balances — the migration refuses to merge them and aborts as a whole, naming both spellings. The agent registry's row records the **stale signature** residual (the rewrite changes the manifest's canonical JSON, which the holder's signature covered, so the holder must re-sign the manifest on re-registration) and the register path's **duplicate detection** by the manifest's stable `manifest_id` and the holder — the migrated `agent_id` is not the id the register path derives, so the id alone cannot recognise the agent. Closed by the RFC-0872 family adversarial review round 3.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.11    | 2026-11-28 | **RFC-0975's amendment set is applied.** Rule F5 is amended: a spend-ledger row's holder DID MUST be the canonical DID **derived from the holder's key**, and the holder's key is carried by the paid-query payload and proven by a key-holder proof (RFC-0975 Rule P1) — the deferral sentence is removed. Rule F8 is amended: a boundary that cannot distinguish the accepted value from another form obtains the identity form from the key holder, and the mechanism now exists — it receives the key, derives the DID, and verifies the holder's proof of possession. §Data Migration Mechanism item 5 is amended: a row the migration cannot canonicalize is **marked** and the migration continues (RFC-0976 Rule G7), and the migration aborts as a whole only on a row it cannot **read** — the abort-on-any-row rule is gone. FW-4 is **closed** by RFC-0975, because the paid-query payload now carries the holder's key and proof, and FW-1 is **closed as not needed** by RFC-0976. The lifecycle diagram, the artifact table's spend-ledger row, the platform-trust row of the §Implicit Assumptions Audit, the §Security Considerations paragraph on the ledger's holder, the §Implementation Phases paragraph on the wallet node's mint handler, the three §Adversary Analysis rows that described the old rule and the two §Key Files rows that described it are corrected, so that no text cites an amended rule's old text as current. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                   |
| 1.12    | 2026-11-28 | **RFC-0976's amendment set is applied.** §A1.1 is amended: a key that is not 32 bytes wide has no canonical DID, and none is fabricated — a signer whose key is another width reports **no identity**, and the caller treats the value as unverified (Rule F8). The retired hex form this section named as the fallback is retired with it (RFC-0976 Rule G3), and the `CapabilitySigner::did()` contract is amended with it — the amended trait is stated once, in RFC-0976 §Data Structures. The non-32-byte-key row of the §Implicit Assumptions Audit is amended: the residual is **stated, not closed** — an identity in this substrate is an Ed25519 key, and a record whose key is another width keeps its existing spelling and is marked. The two §Key Files rows that named the retired fallback are corrected, so that no text describes it as current. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.13    | 2026-11-28 | **RFC-0976's amendment set is applied to §A6 and to the error-handling table.** A record the wallet index's migration cannot canonicalize is **marked** and the migration continues: the record is kept, keeps its spelling, is marked unverified (RFC-0976 Rule G7), is excluded from the verified set, and is reported. The migration aborts as a whole only on a row it cannot **read**. The cases are a record whose key is not 32 bytes wide, a record whose stored DID contradicts its own key, and two records that would land on one canonical DID; in the last two the records are kept and neither is rewritten. The §Error Handling row for a wallet record, the §Lifecycle Requirements row for the wallet index and the §Key Files row for the wallet's identity store are corrected with it. **Why the abort was wrong:** an abort over one doubtful record left every record in the index under its legacy spelling, so one record's doubt cost every other record its canonical form. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.14    | 2026-12-15 | **RFC-0137's amendment set is applied.** The producer table, the forms table, the A1 algorithm, the forms diagram in §System Architecture and TV-0873-1 no longer state the canonical payload: each names RFC-0010 §Algorithms `mint` instead, and "all four are live" is corrected to match the forms table in §Data Structures. §A5 and Rule F7 drop the cutover-placeholder pair: the write path derives the row's key from the key, and no registration path produces that shape. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Related RFCs

- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical DID form and its derivation
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope whose signature fields carry the signature form
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — the three envelope identity representations and Future Work item F4
- RFC-0870 (Networking): Distributed Quota Router Network — the mesh whose peer cache is keyed on the node id

## Related Use Cases

- Wallet as a specialized node — `docs/use-cases/wallet-as-specialized-node.md`
