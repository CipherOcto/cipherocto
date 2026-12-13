---
title: "RFC-0137: The Canonical OctoID DID Wire Form (Amendment)"
status: Draft
version: 0.1.0
created: 2026-12-11
updated: 2026-12-11
authors:
  - CipherOcto Core Team
related:
  - RFC-0009 (Process): Identity Management
  - RFC-0010 (Process): Canonical OctoID Identifier Codec
  - RFC-0872 (Networking): Specialized Node Identity and Response Envelope
  - RFC-0873 (Networking): DID String Forms
  - RFC-0874 (Networking): The DID Forms Are Told Apart by Shape
  - RFC-0985 (Networking): The Configuration Carrier
---

# RFC-0137: The Canonical OctoID DID Wire Form (Amendment)

## Status

Draft (2026-12-11), v0.1.0.

> **Note:** This is an **in-place amendment** to RFC-0009 and, by
> §Amendment 9, to RFC-0011's `octo` CLI Substrate
> (`rfcs/accepted/process/0011-octo-cli-substrate.md`, whose file name shares the
> 0011-o prefix with a second document). Both are Accepted, so this amendment does not
> edit them and does not renumber. It states what RFC-0009's DID form is,
> because RFC-0009 states the identity form in a way the rest of the corpus
> does not agree with: its DID-format bullet names the raw key as the
> payload, and its §Alternatives Considered row rejects the hash-of-the-key
> form the corpus mints, and the note under §Verification reads the DID's
> bytes and the record's key as the same thing. It changes **no byte sequence** of any key, any
> signature or any stored identity: it changes which of two existing 32-byte
> payloads an identity's DID carries.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

RFC-0009 §Identity Key Format states the DID format as:

> **DID format:** `did:octo:` + multibase(z) of raw 32 bytes (e.g.,
> `did:octo:z6MkhaXgBZDvotDkfaiztiGiC2QtKLGpbnnEGta2doK`)

and its §Verification decodes the suffix to 32 bytes without saying what they
are — its next step verifies the signature against the key the record holds,
not against the decoded bytes — and the Note under those steps says the
earlier draft's comparison of the parsed-DID bytes against the key was
redundant, which holds only when the DID's bytes are the key's — and its TV-1
states the round trip as `parse(did) → Some(public_key_raw)`.

> **Note:** The example in that bullet is **not a well-formed DID**. Its
> payload is 42 characters and decodes to **31 bytes**, not 32, so it is
> malformed under every form this RFC distinguishes. The measurement is
> TV-0137-7, and §Amendment 1 replaces the example with a canonical one.

Three Accepted RFCs and the tree say that those 32 bytes are not the public
key:

- **RFC-0010 §`mint`** derives the canonical DID as
  `base58btc(blake3("cipherocto/octoid/v1" ‖ public_key))` — a
  domain-separated hash of the key, not the key.
- **RFC-0872 §The two forms are syntactically identical** says the raw-key
  rendering `did:octo:z<base58btc(pk)>` and the canonical form have the same
  shape, and that a receiver "**cannot** tell which form it holds from the
  bytes", and that "the form is determined by the field it appears in". Its
  §Discovery and addressing do not join says "the canonical DID is a hash, so a
  peer holding only a canonical DID cannot recover a node id, and therefore
  cannot verify that node's signatures, whose verifying key _is_ the node id".
- **RFC-0873 §Summary** elects "exactly one" identity form — "the RFC-0010
  canonical DID" — reserves the RFC-0872 signature form "for envelope
  signature fields only", and retires the two legacy hex forms. Its Rule F5
  says "a public key is recovered from the key, never from a DID".
- **The tree** implements the hash form:
  `crates/octo-ident/src/lib.rs` (`CanonicalCodec::mint`) and
  `crates/octo-wallet/src/identity.rs` (`IdentityKey::did`).

So the corpus holds two readings of RFC-0009's DID format. An implementer who
reads RFC-0009 alone mints `did:octo:z<base58btc(pk)>`; an implementer who
reads RFC-0010, RFC-0872, RFC-0873 and the tree mints
`did:octo:z<base58btc(blake3(DOMAIN ‖ pk))>`.

The two renderings are the same shape, but they are not the same string, and
for some keys they are not even the same length. The length of a base58btc
payload is a function of its value and not of its size: a 32-byte payload
renders in **43 or 44** characters for most keys, and can be shorter — 42
when the encoded number is small enough (RFC-0873 §The DID string forms, which
states the range as 42 to 44 and corrects RFC-0872's earlier "43–44" on exactly
this point), and as few as 32 for an all-zero payload (the tree's own
`crates/octo-ident/src/lib.rs` renderer, which says so). The tree's
`CanonicalCodec::parse` accepts 43 to 44 characters. For the key in TV-0137-1
the raw-key rendering is 42 characters and the canonical rendering is 44, so
for that key the raw-key reading of RFC-0009 mints a DID that
`CanonicalCodec::parse` refuses with `InvalidLength`.

That difference does not settle the disagreement either, because it is a
difference in the payload's value and not in the form: both renderings draw
from the same range of lengths, most raw-key renderings are 43 or 44
characters and are accepted, and a canonical DID whose hash happens to encode
to 42 characters is refused by the same check. The tree's `wire_to_raw`
accepts the whole range while `parse` accepts only part of it. A receiver
holding a DID string cannot tell from the bytes — or from the length — which
convention the DID follows. Which is why the disagreement cannot be settled
by a reader and has to be settled by a rule.

**The decision: the canonical OctoID DID wire form carries the domain-separated
hash.** RFC-0009's DID-format bullet is superseded: the 32 bytes a DID
carries are `BLAKE3-256("cipherocto/octoid/v1" ‖ public_key)`, and the
raw-key rendering is the RFC-0872 signature form, which is a different field's
value and not an identity.

**What does not change.** This amendment decides what the DID carries, not how
the key itself is encoded. RFC-0009's **Encoding** line — "multibase(z) of raw
32-byte public key" — is a separate question about the key's own encoding, and
this amendment does not decide it; the tree keeps the key as raw bytes in the
wallet's `Identity` record and hex-encodes it for display, which is a third
answer and is not this amendment's business. What changes here is the payload
the DID carries, and the consequence that follows from it — a DID no longer
carries the key, so a verifier resolves the key from the identity's record or
its DID document and never from the DID.

## Why this cannot be settled by reading RFC-0009 alone

RFC-0009 is not wrong about the key, and it is not the only document that
says so. It is wrong about one thing: which of two 32-byte payloads an
identity's DID carries. The alternative it rejected in
§Alternatives Considered is the same disagreement seen from the other side,
and §Amendment 8 supersedes that row too. Its own Phase-1 checklist carries
the item that was never finished:

> - [ ] Define `DID` canonical wire form `did:octo:z<base58btc>` with
>       `to_wire()` + `from_wire()` round-trip

The item names the shape and leaves the payload open, and RFC-0010 filled it
in with the hash. RFC-0009 §Open Questions resolved the _key_ encoding
("What encoding for `public_key`? → **multibase(z) of raw 32 bytes**"), which
is a different question and stays answered that way.

## Amendments

### Amendment 1 — §Identity Key Format, the DID format bullet

The **DID format** bullet in RFC-0009 §Identity Key Format is superseded by:

> **DID format:** `did:octo:` + multibase(z) of 32 bytes, where those 32
> bytes are `BLAKE3-256("cipherocto/octoid/v1" ‖ public_key)` — the
> domain-separated hash of the public key, as RFC-0010 §`mint` derives it
> (e.g. `did:octo:z9MNqetCLRwe6C7G3EcMGPaTVwwS62nHRV1Vkgd9YrGxs` for the
> key in TV-0137-1). The identity's public key is NOT recoverable from its
> DID. The rendering `did:octo:z<base58btc(public_key)>` is the RFC-0872
> **signature form**, and it is a value for an envelope's signature field, not
> an identity.

The bullet's **example** is replaced rather than carried over: RFC-0009's
example `did:octo:z6MkhaXgBZDvotDkfaiztiGiC2QtKLGpbnnEGta2doK` has a payload
of 42 characters that decodes to 31 bytes, so it is not a well-formed DID
under any of the forms this RFC distinguishes (TV-0137-7). RFC-0009 is
Accepted and keeps the example until a human promotes this amendment.

The bullet's **Encoding** line is unchanged and this amendment does not decide
it: it is about the key's own encoding and not about the DID's payload. The
tree keeps the key as raw bytes and hex-encodes it for display, which is a
separate question from the one this amendment answers.

### Amendment 2 — §Key Generation, the DID step

RFC-0009 §Key Generation step 3 is superseded by:

> 3. Mint the DID: `hash = BLAKE3-256("cipherocto/octoid/v1" ‖ public_key)`,
>    and the DID is `did:octo:` + multibase(z) of `hash`, as RFC-0010 §`mint`
>    and `raw_to_wire` derive it. An implementation MUST NOT render the public
>    key itself as the DID, and MUST NOT use any other domain string.

Step 2 (encoding the public key) is unchanged.

### Amendment 3 — §Verification, the DID step and the Note under it

RFC-0009 §Verification step 1 is superseded by:

> 1. Verify the DID's _shape_: the prefix is `did:octo:` and the suffix
>    decodes as multibase(z) to 32 bytes. Those 32 bytes are the identity's
>    DID hash. A verifier MUST obtain the public key from the identity's
>    record or its DID document, and MUST NOT attempt to derive the public key
>    from the DID, because the DID carries a hash and the derivation is not
>    invertible (RFC-0872 §Data Structures, RFC-0873 Rule F5).

Step 2 (verifying the Ed25519 signature against `Identity.public_key`) is
unchanged: the key comes from the record, not from the DID.

The **Note** below the steps is superseded as well, and it is superseded
because it reads the identity form:

> Note: Step 1 in earlier draft redundantly compared parsed-DID bytes against
> Identity.public_key. Since Identity is the source of truth, the comparison is
> implicit. Verification checks (a) DID format, (b) signature validity.

The Note says the earlier draft's comparison of the parsed-DID bytes against
`Identity.public_key` was **redundant**, and a comparison is redundant when
the two are the same thing. Under the canonical form they are not: the DID's
bytes are the hash, the key is not recoverable from them, and the comparison is
therefore not implicit. A verifier MUST NOT read the Note as license to treat a
DID's payload and the record's key as the same bytes, and MUST NOT derive the
key from the DID to make them so.

### Amendment 4 — TV-1, the round trip

RFC-0009's TV-1 is superseded. Its expected value stands for the _shape_; its
round trip does not:

> ### TV-1: DID encoding (multibase)
>
> ```text
> Vector: did-encoding-known-001
> Input:
>   public_key_raw: 0x<32 bytes>
> Expected:
>   did: "did:octo:z<base58btc of BLAKE3-256(\"cipherocto/octoid/v1\" ‖ public_key_raw)>"
>   decoding_round_trip: mint(public_key_raw) → wire; wire_to_raw(wire) → the same RawDid
>   NOT: parse(did) → Some(public_key_raw), because the DID carries a hash
> Notes: z-prefix = base58btc encoding per multibase spec.
> ```

The vector's fixture path in RFC-0009 is
`crates/octo-wallet/tests/fixtures/tv1.json`, and that path does not exist in
the tree. The tree's own vector for the identity proof body, which pins the
bytes of a body that carries the canonical DID, is
`crates/octo-ident/tests/identity_proof_body_tv.rs`.

### Amendment 5 — the Phase-1 checklist item

RFC-0009's Phase-1 item "Define `DID` canonical wire form
`did:octo:z<base58btc>` with `to_wire()` + `from_wire()` round-trip" is
satisfied by RFC-0010's codec, which the tree implements in
`crates/octo-ident/src/lib.rs` as `CanonicalCodec::raw_to_wire`,
`CanonicalCodec::wire_to_raw` and `CanonicalCodec::mint`. The item's
companion line names `crates/octo-wallet/tests/fixtures/identity/` as the
directory holding TV-1 through TV-4; that directory does not exist in the
tree, and the vectors that do exist are in `crates/octo-ident/tests/`.

### Amendment 6 — the consequence a DID no longer carries the key

A DID that carries a hash is not invertible, and every rule that read the key
out of a DID MUST be restated to read it from the key's own record:

- A verifier MUST obtain the public key from the identity's record or DID
  document, and MUST NOT attempt to invert the DID.
- A comparison between two DIDs is a comparison of two identity names, and
  MUST NOT be read as a comparison of two public keys.
- An implementation that stores a DID and separately stores the key it
  names MUST keep the two consistent, and MUST NOT treat the DID as a
  derivation of the key.

### Amendment 7 — the three remaining places that name the DID's payload

Three places in RFC-0009 name what a DID carries without naming it as the
identity form, and one of them is a test vector that names the raw-key
rendering:

1. **The `id` field comment in RFC-0009 §Identity Struct** — "W3C DID:
   `did:octo:<multibase(z)-encoded-32-bytes>`" — becomes "W3C DID:
   `did:octo:<multibase(z)-encoded-32-byte-hash>`", the hash and not the key.
2. **TV-3's `audience_did`** — "`did:octo:z<base58btc of pubkey B>` (ikm)" —
   becomes "`did:octo:z<base58btc of blake3(\"cipherocto/octoid/v1\" ‖ pubkey B)>`
   (ikm)". **The vector's derivation does change**, and this amendment says so
   rather than claiming otherwise: the tree's `derive_capability_key` takes the
   audience DID's **string** as the HKDF input keying material
   (`crates/octo-wallet/src/identity.rs`, `let ikm = audience.to_string()`),
   and the context string carries that string a second time, so two renderings
   of the same key derive two different capability roots. Measured with the
   tree's own construction (TV-0137-8), on the key `0102…20`, whose raw-key
   rendering is 43 characters and is therefore an audience the tree accepts,
   the raw-key rendering derives
   `19dd980d405362ed28012a79a9dfe282244425fd7116bf01b4b9e2df8d5b2118` and the
   canonical rendering derives
   `7619d244fb930ee7fbf8e8f441986cb97beaf3b45f6bb784b0fe3043a7a596a6`. A
   capability root derived under one rendering is not comparable with one
   derived under the other, so an implementation that holds a stored root
   derived under the raw-key rendering cannot compare it with one derived
   under the canonical rendering.

   The two roots are measurable only where the tree accepts the rendering as
   an audience. `AudienceId::from_str` validates through
   `CanonicalCodec::parse`, which requires a payload of 43 to 44 characters,
   so the raw-key rendering of the key in TV-0137-1 — 42 characters, because
   that key's bytes begin with a zero byte — is refused with
   `InvalidAudienceId` and has no capability root the tree can produce
   (TV-0137-9). The two renderings of one key therefore derive two roots
   only for the keys whose raw-key rendering the parser accepts, and the
   raw-key form is not a reliable audience DID. The raw-key rendering was never a canonical
   audience DID, which is why the amendment supersedes the vector's input
   rather than endorsing it.
   RFC-0009's TV-3 Expected line names a fixture the tree does not carry —
   `crates/octo-wallet/tests/fixtures/tv3.json` is not in the tree — so the
   value that line names cannot be read back, and this amendment records the
   consequence instead of editing an Accepted RFC's expected value.

3. **The Node Identity row in RFC-0009 §Role/Authority Coverage Table** — "`DID =
did:octo:<multibase(z)-32-bytes>`" — becomes "`DID =
did:octo:<multibase(z)-32-byte-hash>`", for the same reason as the first.

### Amendment 8 — the rejected Hash(public_key) row

RFC-0009 §Alternatives Considered carries this row:

> | **Hash(public_key)** as ID | Deterministic; ID is the public key | No
> channel separation; loses unlinkability across audiences | Rejected —
> violates pairwise unlinkability invariant |

The row's **Decision** and **Pros** cells are superseded by:

> **SELECTED** — this is the form RFC-0010 §`mint` derives, and §Amendment 1
> of this RFC elects it as the identity form. Deterministic; the ID is a
> domain-separated hash of the key, and not the key itself.

The row's **Cons** cell is unchanged, and the reason the row gives is not the
reason the row was rejected. The row rejects an ID that **is** the hash of the
public key, because such an ID carries no per-audience separation.
In this corpus the per-audience separation is not carried by the identity form
at all: RFC-0009 §Capability Keys derives "an independent capability key
(SimpleX-style pairwise unlinkability)" for each `(audience_did, channel_id)`
pair, and the identity's own §Adversarial Review makes the capability key's
derivation, and not the identity form, the subject of the unlinkability
threat. What the identity form must not be is a value a verifier can invert
to the signer's key, and the elected form is a domain-separated hash rather
than the key.

RFC-0009 is Accepted, so this row stands until a human promotes this
amendment, and the corpus holds two answers to "which form is the identity
form" until then. That disagreement is recorded in the fix record that
carries this amendment, not resolved by it.

### Amendment 9 — RFC-0011's CLI-side DID construction

RFC-0011 §Subcommand Taxonomy
(`rfcs/accepted/process/0011-octo-cli-substrate.md`) carries this line, as
item 2 of its
`[ADD]` surface:

> 2. `octo_wallet::Did` — new newtype in `octo-wallet` Layer B. Substrate
>    today has no `Did` type. CLI-side construction: `did:octo:` prefix +
>    base32 encoding of `key.public_key_bytes()`. `[ADD] pub struct Did(pub
String)` + `IdentityKey::did(&self) -> Did`.

The **CLI-side construction** clause is superseded by:

> **CLI-side construction: the canonical DID, `did:octo:z<base58btc>` of
> `blake3("cipherocto/octoid/v1" ‖ public_key)`, as
> `IdentityKey::did` produces it.** The `Did` newtype and
> `IdentityKey::did(&self) -> Did` are unchanged.

The clause states a **third spelling** of the raw-key reading, and it is a
spelling no other document in the corpus uses. RFC-0009 spells the raw-key
rendering `did:octo:z<base58btc(pk)>`, and so does RFC-0873; RFC-0011-x
spells it `did:octo:` + hex(`public_key_bytes`), which is the retired hex
spelling; RFC-0011 spells it `did:octo:` followed by base32 of the key —
52 characters for a 32-byte key, with **no multibase marker**, so it is not
the retired base32 spelling either, which carries the `b` marker and the
hash. The three are the same length band and not the same string, and a
reader who holds only RFC-0011 mints a DID whose payload no document in
the corpus states.

That spelling also **collides with a shape RFC-0010's `parse` already
accepts**. RFC-0010's `parse` step 3 takes a bare `did:octo:` prefix whose
suffix decodes as base32-no-pad in exactly 52 characters as a legacy input
during the deprecation window, and the tree implements that branch
(`allow_legacy_bare`). A DID built the way RFC-0011's clause says is
exactly that shape, so the tree reads it as the legacy form whose payload is
the hash — and refuses it, because the base32 decoder turns the 52
characters into 32 bytes and the legacy renderer demands 52
(`InvalidLength`). The clause therefore names a string the tree cannot
read, and the amendment says so rather than leaving the reader to discover
it.

The superseded clause is the corpus's clearest statement of what it is to
mint an identity's DID from the key itself, and it is superseded for the same
reason as RFC-0009's DID-format bullet: the identity's DID carries the
domain-separated hash of the key, and the key is carried by the signature
form, in the field RFC-0872 fixes.

RFC-0011 is Accepted, so its line stands until a human promotes this
amendment, and the corpus holds two answers to "which form is the identity
form" until then. That disagreement is recorded in the fix record that
carries this amendment, not resolved by it.

## The forms this amendment distinguishes, and the ones it does not elect

| Form                             | Payload                               | Invertible | Role                                               |
| -------------------------------- | ------------------------------------- | ---------- | -------------------------------------------------- |
| Canonical identity form          | `blake3("cipherocto/octoid/v1" ‖ pk)` | no         | the identity's DID                                 |
| RFC-0872 signature form          | `pk`                                  | yes        | an envelope's signature field                      |
| Legacy hex form (retired)        | `hex(pk)`                             | yes        | retired by RFC-0873                                |
| Legacy marked hex form (retired) | `did:octo:0x` + `hex(pk)`             | yes        | retired by RFC-0873                                |
| Retired base32 form              | `base32(32 bytes)` in 52 characters   | no         | retired; told apart by shape (RFC-0874)            |
| CLI base32 form                  | `base32(pk)` in 52 characters         | yes        | RFC-0011's construction, superseded by Amendment 9 |

The canonical form and the signature form are **syntactically identical**:
both are `did:octo:z` followed by a base58btc payload of 32 bytes. The length
of such a payload is a function of its value and not of its size: 43 or 44
characters for most values, 42 when the encoded number is small enough
(RFC-0873 §The DID string forms), and as few as 32 for an all-zero payload (the
tree's own `crates/octo-ident/src/lib.rs` renderer, which says so). RFC-0874's
shape test tells the legacy hex and base32 spellings apart; it does not tell
these two apart, and it cannot, because they have the same shape and the same
length range. RFC-0872's
Rule G1.2 already records that consequence — the wrong form is undetectable
without a wire-format break — so the two forms are separated by **the field
they appear in**, which RFC-0872's field→form table fixes, and not by their
bytes or their length.

## Conformance

- **No key material moves.** The public key's encoding, the wallet's stored
  identity, the capability bundle and every signature are unchanged.
- **A DID's bytes change for a key that has never been named.** A key's DID
  under this amendment is the hash form, and under RFC-0009 as it stands it
  is the raw-key form. The tree emits the raw-key rendering in RFC-0872's
  signature fields, where it is the signature form and not an identity, and
  no identity DID in the tree is byte-pinned to it. The canonical identity
  DID is byte-pinned in `crates/octo-ident/tests/identity_proof_body_tv.rs`,
  and pinning the canonical form does not change with this amendment.
- **RFC-0985's `identity` field is conformant under this amendment** once
  the three places that name RFC-0009's DID form are corrected, which
  RFC-0985's corrected text does: its §C7 record field, its §C7.1 genesis
  constant and its §C7.1.1 anchor.
- **An implementation that reads RFC-0009 alone is NOT conformant under this
  amendment**, and its DIDs are not the DIDs the tree parses as canonical.
- **The tree mints the canonical form everywhere it mints an identity DID.**
  The derivation is one: `CanonicalCodec::mint` takes the domain-separated
  hash and `raw_to_wire` renders it. A search of every crate's source for the
  substrate's constructor and for the codec's mint, reading the enclosing
  definition of every hit and following the definitions that delegate to it,
  yields **twenty-nine definitions in the tree that derive an identity DID's
  wire string from a public key**, and every one of them reaches the codec's
  mint; three more render the wire string from a hash the tree already holds —
  `CanonicalCodec::raw_to_wire`, which renders it, and the two call sites
  that render a DID the tree already holds — so the tree has **thirty-two
  places** that produce the identity's wire string. The count is the size of
  the list the search yields and not of a summary of it: the fix record that
  carries this amendment holds all thirty-two, and the lens re-runs the
  search against that list.

  Two definitions in the codec look like producers and are not.
  `CanonicalCodec::parse` validates a DID's shape and returns the string it
  was given; its legacy branch calls `CanonicalCodec::legacy_to_wire`, and
  that renderer renders **nothing**: the base32 decoder turns the retired
  spelling's 52 characters into 32 bytes, and the renderer demands 52, so
  every retired base32 input fails with `InvalidLength`. Accepted RFC-0873
  §A2 records the same contradiction, and the tree's own comment above the
  decoder says the decode yields 32 bytes. The definition that re-mints the
  retired **hex** spellings by the key they carry is
  `did_forms::parse_identity_did`, which is among the twenty-nine and whose
  own comment says so.

- **One site in the tree still accepts the raw-key reading, and it is named
  here.** `crates/octo-ident/src/registry.rs`'s `hash_key_pair_is_consistent`
  accepts a `(canonical_hash, public_key)` pair when the hash equals the key,
  because the registration path still produces RFC-0010's cutover placeholder
  shape. That is the reading §Amendment 1 supersedes, and the requirement in
  §Amendment 6 that an implementation MUST NOT treat the DID as a derivation
  of the key is not met at that site until the cutover closes. The tree is
  therefore conformant in what it mints and not yet conformant in what it
  accepts.
- **A DID minted under RFC-0009's reading can be refused by the tree's own
  parser.** The raw-key rendering of the key in TV-0137-1 is 42 characters,
  because that key's bytes begin with a zero byte and the encoded number is
  small, and `CanonicalCodec::parse` requires 43 to 44, so for that key the
  RFC-0009 reading produces a DID the canonical codec refuses with
  `InvalidLength` (TV-0137-6). Most raw-key renderings are 43 or 44
  characters and are accepted, so the parser refuses some and not others, and
  a length check separates neither the form nor the payload. The corpus
  records the same residual for canonical DIDs whose hash encodes to 42
  characters (RFC-0873 §The DID string forms), and the tree's `wire_to_raw`
  accepts the whole range.

## Test Vectors

Each vector states the input and the required outcome. The payload is
`BLAKE3-256("cipherocto/octoid/v1" ‖ public_key)`.

| TV        | Input                                                                                                                                                                     | Required outcome                                                                                                                                                                                                                                                                                                      |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0137-1 | `public_key = 000102…1f` (32 bytes)                                                                                                                                       | `hash = 7c15ce0b07ba183c6ca8c2399242043b1d306a33a904bd6d7dda954e6801b2dc`                                                                                                                                                                                                                                             |
| TV-0137-2 | the same key                                                                                                                                                              | `did = did:octo:z9MNqetCLRwe6C7G3EcMGPaTVwwS62nHRV1Vkgd9YrGxs`                                                                                                                                                                                                                                                        |
| TV-0137-3 | the same key                                                                                                                                                              | the raw-key rendering is `did:octo:z1thX6LZfHDZZKUs92febYZhYRcXddmzfzF2NvTkPNE`, whose payload is 42 characters, which is the RFC-0872 signature form and MUST NOT be minted as an identity                                                                                                                           |
| TV-0137-4 | the canonical DID of TV-0137-2                                                                                                                                            | `wire_to_raw` returns the same 32-byte hash and the same 20-byte version discriminator `4bf5a67233a3ea5e32d1ffba9e7090e38327d584`                                                                                                                                                                                     |
| TV-0137-5 | `public_key = 000102…1f`                                                                                                                                                  | the DID's payload MUST NOT equal the public key, and no implementation can recover the key from the DID                                                                                                                                                                                                               |
| TV-0137-6 | the raw-key rendering of TV-0137-3                                                                                                                                        | `CanonicalCodec::parse` refuses it with `InvalidLength`, because the payload is 42 characters and the codec requires 43–44                                                                                                                                                                                            |
| TV-0137-7 | RFC-0009's example DID `did:octo:z6MkhaXgBZDvotDkfaiztiGiC2QtKLGpbnnEGta2doK`                                                                                             | its payload is 42 characters and decodes to 31 bytes, so it is not a well-formed DID                                                                                                                                                                                                                                  |
| TV-0137-8 | the raw-key rendering and the canonical rendering of the key `0102…20` (32 bytes), as the audience DID, with the seed of RFC-0009 TV-3 and the channel `test-channel-001` | the two renderings derive **different** capability roots — `19dd980d405362ed28012a79a9dfe282244425fd7116bf01b4b9e2df8d5b2118` under the raw-key rendering and `7619d244fb930ee7fbf8e8f441986cb97beaf3b45f6bb784b0fe3043a7a596a6` under the canonical one — because the DID's string is the HKDF input keying material |
| TV-0137-9 | the raw-key rendering of TV-0137-3 as the audience DID                                                                                                                    | `AudienceId::from_str` refuses it with `InvalidAudienceId`, because the payload is 42 characters and `CanonicalCodec::parse` requires 43–44, so the tree derives no capability root under that rendering for that key                                                                                                 |

TV-0137-1 through TV-0137-4 and TV-0137-6 were produced by the tree's own
codec (`crates/octo-ident/src/lib.rs`) and are reproducible from it. TV-0137-7
was measured by base58btc-decoding the payload. TV-0137-8 and TV-0137-9 were
measured with the tree's own derivation (`crates/octo-wallet/src/identity.rs`,
`derive_capability_key`): the seed is the 32 bytes `0x00` followed by 31 bytes
of `0x01`, the channel is `test-channel-001`, so the info string is
`cipherocto/cap/v1/test-channel-001`, and the keying material is the seed
followed by the audience DID's string. TV-0137-8's key is `0102…20`, whose
raw-key rendering is 43 characters and is accepted by the parser, so both
roots are measurements the tree can produce; TV-0137-9's key is the one in
TV-0137-1, whose raw-key rendering is 42 characters and is refused before any
root is derived, so no capability root is derived under that rendering for that key.

## Alternatives Considered

| Alternative                                                              | Why it was not chosen                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep RFC-0009's raw-key form as the identity form                        | RFC-0010, RFC-0872, RFC-0873 and the tree all name the hash form, and the raw-key rendering is the RFC-0872 signature form, which RFC-0873 reserves for envelope signature fields. Choosing it would make the tree's DIDs non-conformant to the corpus that governs them.             |
| Make the raw-key form the canonical form and amend RFC-0010              | It would invert the corpus's decision, retire RFC-0872's signature form as the signature form, and change every DID the tree mints. The direction of travel in the corpus is the other one, and RFC-0873 names the hash form the identity form.                                       |
| Give the two forms different prefixes, so a receiver can tell them apart | A wire-format break for a disagreement about a payload. RFC-0872 Rule G1.2 already accepts that the wrong form is undetectable and fixes the separation by field instead. A prefix change would invalidate every stored DID and every signature that names one.                       |
| Leave RFC-0009 alone and rely on the reader to find RFC-0010             | The two documents give different answers to the same question, and the strings they produce have the same shape and the same length range, so a reader cannot tell from the bytes or the length which convention a DID follows. RFC-0009's own checklist item for this is unfinished. |
| Leave RFC-0009's rejected "Hash(public_key) as ID" row standing          | The row rejects the form this amendment elects, and the corpus already mints it. Leaving the row would keep the corpus stating, in one place, that the elected identity form was rejected, which is the disagreement this amendment exists to close.                                  |

## Compatibility

| Surface                          | Before                                       | After                                                    |
| -------------------------------- | -------------------------------------------- | -------------------------------------------------------- |
| The public key's own encoding    | RFC-0009: `multibase(z)` of the raw 32 bytes | not decided by this amendment                            |
| The identity DID's payload       | the raw 32 bytes (RFC-0009)                  | `blake3("cipherocto/octoid/v1" ‖ public_key)` (RFC-0010) |
| The wallet's returned DID        | the RFC-0010 canonical DID                   | unchanged                                                |
| The capability bundle's issuer   | the RFC-0010 canonical DID                   | unchanged                                                |
| RFC-0872's signature form        | `did:octo:z<base58btc(pk)>`                  | unchanged, and still not an identity                     |
| RFC-0985's `identity` field      | named RFC-0009's DID form                    | named the RFC-0010 canonical DID form                    |
| The corpus's own RFC-0009 text   | states the raw-key form                      | superseded by this amendment when it is promoted         |
| RFC-0011's CLI-side construction | the base32 encoding of the public key bytes  | superseded by §Amendment 9 when it is promoted           |

## Dependencies

**Requires:**

- RFC-0009 (Accepted; the document this amendment amends)
- RFC-0011, the `octo` CLI Substrate (Accepted; `rfcs/accepted/process/0011-octo-cli-substrate.md`; the document §Amendment 9 amends)
- RFC-0010 (Accepted; supplies the canonical DID codec and the mint algorithm)
- RFC-0872 (Accepted; supplies the signature form and the two-forms rule)
- RFC-0873 (Accepted; elects the one identity form)

**Required By:**

- RFC-0985 (Draft; the configuration carrier, whose `identity` field names
  the form and whose Dependencies table lists this amendment).

No Accepted RFC depends on this amendment. RFC-0985 is a Draft and does, so
the dependency is stated here rather than left for a reader to discover.

**Optional:**

- RFC-0874 (Accepted; the shape test that tells the retired spellings apart)

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-11 | (Current) Initial draft. States that the canonical OctoID DID wire form carries the domain-separated hash of the public key as RFC-0010 §`mint` derives it, and supersedes RFC-0009's DID-format bullet, its key-generation step, its verification step, its TV-1, its Phase-1 checklist item, its Identity Struct field comment, its TV-3 audience DID and its Role/Authority table's Node Identity row with nine amendments, the ninth of which supersedes RFC-0011's CLI-side DID construction. Records the consequence that a DID no longer carries the key, that the two forms are told apart by the field they appear in and not by their bytes or their length, that the tree's derivation of a capability root changes with the rendering of the audience DID, and the three places in RFC-0985 that name the form. |
