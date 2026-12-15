---
title: "RFC-0137: The Canonical OctoID DID Wire Form (Amendment)"
status: Accepted
version: 0.3.0
created: 2026-12-11
updated: 2026-12-15
authors:
  - CipherOcto Core Team
related:
  - RFC-0009 (Process): Identity Management
  - RFC-0010 (Process): Canonical OctoID Identifier Codec
  - RFC-0011 (Process): octo CLI Substrate
  - RFC-0872 (Networking): Specialized Node Identity and Response Envelope
  - RFC-0873 (Networking): DID String Forms
  - RFC-0874 (Networking): The DID Forms Are Told Apart by Shape
  - RFC-0976 (Networking): Derived Identity and the Gate
  - RFC-0985 (Networking): The Configuration Carrier
---

# RFC-0137: The Canonical OctoID DID Wire Form (Amendment)

## Status

Accepted (2026-12-15), v0.3.0. The document has never been published; its
Version History records the revisions of it.

> **Note:** This is an **in-place amendment** to RFC-0009
> (`rfcs/accepted/process/0009-identity-management.md`) and, by §Amendment 9,
> to RFC-0011's `octo` CLI Substrate
> (`rfcs/accepted/process/0011-octo-cli-substrate.md`, whose file name shares
> the `0011-o` prefix with a second document). Both are Accepted, so this
> amendment does not edit them and does not renumber; a human applies it.
>
> **It deletes and cites; it writes no statement of its own.** The identity
> DID's payload is defined in exactly one place — RFC-0010 §Algorithms
> `mint` — and that definition is elected as the identity form in exactly one
> place — RFC-0976 Rules G2 and G3. This amendment removes every statement in
> RFC-0009 and RFC-0011 that restates that payload. Eight of the nine are
> replaced by a citation naming the document and the section a reader must
> open — RFC-0010 §Algorithms `mint` at six of them, RFC-0010's own vectors at
> one, and RFC-0873 Rule F5 with RFC-0976 Rule G2 at the one whose subject is
> where a key comes from — and the ninth, a rejected alternative, is deleted
> outright. It states no formula and no canonical payload, and it writes no DID
> string of its own except the malformed example it deletes (§Evidence,
> TV-0137-7). It changes **no byte sequence** of any key, any signature or any
> stored identity.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

RFC-0009 states the identity DID's payload in its §Identity Key Format bullet,
and restates it in six more places: its §Key Generation step, the Note under
its §Verification steps, its TV-1, an `id` field comment in §Identity Struct,
its TV-3 `audience_did` and a row of its §Role/Authority Coverage Table. Its
§Alternatives Considered rejects an alternative rather than stating the payload,
and RFC-0011 states it an eighth time, in its §Subcommand Taxonomy. Nine targets
in two Accepted documents: RFC-0009's seven statements and one row that rejects
an alternative, and RFC-0011's one statement.

**The corpus already states it once, and elects it once:**

- **RFC-0010 §Algorithms `mint`** defines the canonical DID's payload, and its
  §Algorithms `wire_to_raw` note says the 32-byte value the wire form carries
  "IS the canonical payload". RFC-0010's own §Dependencies said RFC-0009
  supplies that definition — the deferral recorded as the sixth site in
  §Statements corrected in place: the document that defines the payload was
  the one that deferred it, which was the clearest form of the defect this
  correction removed.
- **RFC-0976 Rule G2** elects the form a boundary must store: "the handle is
  the only identity type. A boundary that stores or compares an identity MUST
  use the derived identity, or the canonical DID derived from it… a third type
  is a third spelling." **Rule G3** states the key from which it is derived.
- **The tree** has one implementation. Every definition that derives an
  identity DID's wire string reaches `CanonicalCodec::mint`
  (`crates/octo-ident/src/lib.rs`); `IdentityKey::did` and
  `CapabilitySigner::did` both delegate to
  `octo_ident::did_forms::canonical_did_from_key`, which is that mint. Two
  accessors that could drift were made one implementation under RFC-0976
  Rule G2, and the comment on the delegation says why: the only way to
  guarantee they cannot drift apart is for there to be one implementation.

**So the defect is not only that RFC-0009's payload is wrong. The defect is
that there is a second statement to be wrong.** Two documents stating one
subject are two copies, and a copy drifts: RFC-0009's payload and the tree's
have already drifted apart, which is what the eleven documents in §Statements
corrected in place showed: some of them named a payload the tree does not
produce, and the rest a second copy of the one it does — in documents that cite
RFC-0010, RFC-0009, or nothing at all for it. Correcting RFC-0009's bullet
would leave two statements that agree today and nothing that keeps them
agreeing, which is the state the next correction would have to repair again.

**What this amendment does.** It deletes RFC-0009's seven statements of the
payload and the row that rejects an alternative, and RFC-0011's one statement. Eight of the nine are replaced by a citation of RFC-0010
§Algorithms `mint` at six of them, of RFC-0010's vectors at one, and of
RFC-0873 Rule F5 with RFC-0976 Rule G2 at the one whose subject is where a key
comes from; the ninth, a rejected alternative, is deleted outright. It adds no
statement, so it adds no copy.

**What does not change.** RFC-0009's **Encoding** line — the encoding of the
key itself — is a separate question, is not a statement of the DID's payload,
and is unchanged. No key, no signature and no stored identity changes.

## Why a deletion rather than a correction

A correction would have replaced RFC-0009's payload with the other payload.
That repair is wrong, for three reasons the tree already paid for:

1. **It adds a tenth statement.** A correction writes the payload into a
   second document again, so the next correction has two places to reach, and
   the one after that has three. A deletion writes nothing.
2. **It would make Accepted documents depend on a Draft.** A correction would
   be carried by this Draft, so every Accepted document citing it would be
   correct only once a human promotes the Draft, and a Draft would become the
   authority the Accepted corpus needs. A citation of RFC-0010 §Algorithms
   `mint` names an Accepted document, so the eleven were correctable in place
   without waiting for this Draft.
3. **It leaves the copies standing.** The eleven documents recorded in
   §Statements corrected in place stated the payload in their own words.
   Correcting RFC-0009 would have left them restating it; deleting it gave each
   of them one thing to cite.

The mechanism the corpus already uses for this is RFC-0976 Rule G2: retire the
second spelling, keep one implementation, and let a boundary that needs the
form obtain it from the one place. This amendment is that rule applied to the
documents.

## Statements corrected in place

Eleven Accepted documents stated the payload outside RFC-0009 and RFC-0011.
Each was corrected in place on 2026-12-15: the sites below were deleted, replaced
where the section still needs the bytes by a citation of RFC-0010 §Algorithms
`mint` (RFC-0871's TV1 names the signature-form DID RFC-0872 §Data Structures
assigns there, and RFC-0011-x keeps the property with no citation), and each
document's Version History records the in-place amendment. They are recorded here as the
population this deletion removed; they are also the reason the deletion
is the repair rather than a tidy-up.

**What counts as a statement.** A statement of the payload is a sentence an
implementation can be built from, or a sentence that says where the definition
lives. The first kind names the derivation that produces the bytes, or gives the
value — a DID string written out whose payload is a base58btc string, or a
named constructor asserted to return one — and giving the value states the payload by
example, which is the doctrine
§Evidence applies to RFC-0009's own expected values. The second kind is a
deferral, and it is counted because it is the sentence that becomes false when
the definition moves. Those are what two documents can state differently.

Two things are therefore not counted.

A sentence that the canonical DID is _a hash of the key_ names the derivation's
nature and not its bytes — nothing can be minted from it, and RFC-0976 Rule G3
already states it.

A character count, or an encoding given for a payload whose derivation the
sentence does not name and for which it writes out no multibase DID — a
placeholder like `did:octo:z1abc2def...` holds a character base58btc does not
use, so it is a sketch of the shape and not a value — states the form's
**shape** rather than its bytes, and a shape is what §Amendment 3 leaves
standing: RFC-0876's retired-spelling row and RFC-0873's legacy rows give a
rendering and a length as shape tests, so they are not statements of the
identity DID's payload and need no citation.

The line is stated because the count depends on it.

Two of the eleven showed the drift in its sharpest form. RFC-0968 presented a
spelling the codec does not emit as the canonical encoding, built a length
arithmetic on the rendering, and cited nothing for it; RFC-0873 §The DID string
forms records that spelling as one the codec does not produce and says its codec
path is unreachable. RFC-0871 wrote out a DID and labelled it "RFC-0009
canonical", and the value was a copy of the example §Amendment 1 deletes — 47
characters decoding to 34 bytes, where the canonical form's suffix decodes to 32
(TV-0137-7) — so the document that said canonical was the malformed one,
reproduced.

| Document                                                                                                                                                  | What it stated                                                                                                                                                                                                                                            | What the in-place edit deleted, and what it cites instead                                                                                                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rfcs/accepted/economics/0957-a1-holder-registry.md:82`                                                                                                   | a working `IdentityKey` stub that constructs the DID from the public key bytes                                                                                                                                                                            | the construction; the stub obtains the DID from `IdentityKey::did`, and cites RFC-0010 §Algorithms `mint`                                                                                                                                                                                                                                                                                                                  |
| `rfcs/accepted/process/0011-x-wallet-store-identity-substrate.md:915`                                                                                     | a rationale sentence asserting what `IdentityKey::did()` returns, and a length arithmetic built on it                                                                                                                                                     | the sentence and that arithmetic; the property the requirement is about — the slug is a pure function of the key — is unchanged                                                                                                                                                                                                                                                                                            |
| `rfcs/accepted/process/0011-a-audit-subcommands.md:168`                                                                                                   | the `subject_did` field's payload, attributed to RFC-0010's codec section                                                                                                                                                                                 | the payload; the line cites RFC-0010 §Algorithms `mint`, which is the section that exists                                                                                                                                                                                                                                                                                                                                  |
| `rfcs/accepted/economics/0957-capability-token-format.md:153` and `:639`                                                                                  | a field comment and a roles-table cell that state the payload and attribute it to RFC-0009's §Identity Key Format                                                                                                                                         | the payload; both cite RFC-0010 §Algorithms `mint`                                                                                                                                                                                                                                                                                                                                                                         |
| `rfcs/accepted/networking/0873-did-string-forms-and-migration.md:138`, `:140`, `:262`, `:285`, `:437` and `:979`, and §A5 at `:508` and Rule F7 at `:610` | a per-producer payload table with the sentence "All four are live", a mermaid diagram, the §Data Structures forms table, an algorithm block and a vector, each stating the canonical payload; §A5 and Rule F7 also accepting the cutover placeholder pair | the per-producer payloads, that sentence, the diagram's payload node, the forms table's payload cell, the algorithm's comments and the vector; each names RFC-0010 §Algorithms `mint` instead, and the sentence is corrected to match the forms table; §A5 and Rule F7 drop the second accepted pair `public_key == stored_hash` and the sentences saying the identity resolver node's registration path still produced it |
| `rfcs/accepted/process/0010-canonical-did-codec.md:9`, `:27`, `:891` and `:1035`                                                                          | a note and a §Dependencies entry that defer the wire-form definition to RFC-0009, an §Implicit Assumptions Audit row that names the derivation's input, and an §Appendix A paragraph that writes the hash derivation a second time                        | the deferral and both derivations; the codec names itself as the definition, which is the section this amendment cites, and the audit row and §Appendix A cite §Algorithms `mint`                                                                                                                                                                                                                                          |
| `rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md:35`, `:115`, `:126`, `:261`, `:318` and `:381`                          | the `mint` formula restated beside the signature form's, again in its §Summary at :35 and §Motivation at :115, a diagram, a code block and an enum comment                                                                                                | the formula at each site; the section names RFC-0010 §Algorithms `mint` and the signature form's own rendering, and states neither payload                                                                                                                                                                                                                                                                                 |
| `rfcs/accepted/networking/0876-a-request-names-its-recipient-by-its-canonical-did.md:295`, `:393`, `:627`, `:675` and `:707`                              | a DID written out in full, formula and all, in an argument about recipients, again at :393, and the derivation described in prose at :627, :675 and :707                                                                                                  | the rendering at each site and the prose derivation; the sentences name the canonical DID and cite RFC-0010 §Algorithms `mint`                                                                                                                                                                                                                                                                                             |
| `rfcs/accepted/networking/0871-specialized-node-protocol-envelope.md:543`                                                                                 | a test vector's input DID, written out in full and labelled the RFC-0009 canonical form                                                                                                                                                                   | the literal; the input names the signature-form DID the envelope's own rule assigns (`did:octo:z<base58btc(public_key)>`, RFC-0872 §Data Structures)                                                                                                                                                                                                                                                                       |
| `rfcs/accepted/proof-systems/0958-zk-capability-subclass.md:1228`                                                                                         | a migration table giving the canonical identity DID of each ZK mint vector's holder, three values written out                                                                                                                                             | the values; each fixture's holder DID is obtained from the codec's mint, and the table cites RFC-0010 §Algorithms `mint`                                                                                                                                                                                                                                                                                                   |
| `rfcs/accepted/economics/0968-reputation-registry.md:113`, `:257`, `:264`, `:1820`, `:1828`, `:1860`, `:2231`, `:2418`, `:3028` and `:3240`               | a passage presenting a retired DID spelling as the canonical encoding, with a length arithmetic on the render, and the rotation, recorder-binding and attestor-binding sentences state the binding as `blake3(pubkey) == did.hash_part`                   | the payload, the rendering, the arithmetic and the binding formula; §2 names the canonical DID and cites RFC-0010 §Algorithms `mint` for its bytes and RFC-0873 §The DID string forms for the spellings, and each binding sentence cites RFC-0010 §Algorithms `mint`                                                                                                                                                       |

This amendment's own authority on the subject is therefore RFC-0010, not this
document. If RFC-0010 §Algorithms `mint` changes, every citation above follows
it and this amendment does not need to change.

## Amendments

Each amendment names its target, quotes the text it is about, and states what
replaces it. Seven of the nine quote text they delete, §Amendment 5 quotes an
item it keeps and checks, and §Amendment 6 quotes nothing because what it
replaces is a premise rather than a text. The three sites in §Amendment 7 are
quoted so that no site is described in this document's own voice. Every quotation is the text
being acted on; this document states no payload of its own.

### Amendment 1 — §Identity Key Format, the DID format bullet

RFC-0009 §Identity Key Format carries this bullet:

> **DID format:** `did:octo:` + multibase(z) of raw 32 bytes (e.g.,
> `did:octo:z6MkhaXgBZDvotDkfaiztiGiC2QtKLGpbnnEGta2doK`)

The bullet is **deleted**, including its example, and replaced by:

> **DID format:** the canonical DID, defined by RFC-0010 §Algorithms `mint`
> and elected by RFC-0976 Rule G2.

The example is not carried over and not replaced. It is **not a well-formed
DID**: its payload is 42 characters and decodes to **31 bytes**, not 32, so it
is malformed under every form RFC-0874 distinguishes (the measurement is
TV-0137-7). RFC-0010's own vectors are the vectors for this form, and this
document publishes none.

That document's **Encoding** line — the encoding of the key itself — is
unchanged and is not this bullet's subject.

### Amendment 2 — §Key Generation, the DID step

RFC-0009 §Key Generation step 3 reads:

> 3. Compute DID: `did:octo:` + multibase(z) encoding

It is **deleted** and replaced by:

> 3. The DID is the canonical DID of RFC-0010 §Algorithms `mint`, rendered by
>    `raw_to_wire`. No step of this list states its payload.

Step 2, which encodes the public key itself, is unchanged.

### Amendment 3 — §Verification, the Note under the steps

RFC-0009 §Verification step 1 checks the DID's **shape** — the prefix, and
that the suffix decodes to 32 bytes — and is unchanged, because a shape check
is not a statement of what the bytes are.

The **Note** under the steps is deleted:

> Note: Step 1 in earlier draft redundantly compared parsed-DID bytes against
> Identity.public_key. Since Identity is the source of truth, the comparison is
> implicit. Verification checks (a) DID format, (b) signature validity.

It is replaced by:

> Note: Step 1 checks the DID's shape only. Where the public key is obtained
> from, and that no key is decoded out of a DID, are stated once — by RFC-0873
> Rule F5 — and RFC-0976 Rule G2 states the consequence for a stored or
> compared identity. This document states neither.

The Note's argument is the reason it must go: "the comparison is implicit"
holds only when the DID's bytes and the key are the same thing, and the corpus
elects a form for which they are not. A Note whose premise the corpus rejects
cannot be repaired by rewording; it has to be removed.

### Amendment 4 — TV-1, the round trip

RFC-0009's TV-1 states its expected value as a payload and its round trip as
the raw key:

> ```text
> Expected:
>   did: "did:octo:z<base58btc of 0x<32 bytes>>"
>   decoding_round_trip: parse(did) → Some(public_key_raw)
> ```

Both expected lines are **deleted**. The vector's `Input` stanza is unchanged,
and the vector is replaced by a pointer:

> **TV-1 is superseded by RFC-0010's vectors**, which pin the canonical DID's
> value in `crates/octo-ident/tests/`. This document publishes no DID vector
> of its own and restates no expected value.

The fixture path RFC-0009 names for this vector —
`crates/octo-wallet/tests/fixtures/tv1.json` — does not exist in the tree, so
the value the line names cannot be read back in any case.

### Amendment 5 — the Phase-1 checklist item

RFC-0009's Phase-1 item reads:

> - [ ] Define `DID` canonical wire form `did:octo:z<base58btc>` with
>       `to_wire()` + `from_wire()` round-trip

The item names the shape and leaves the payload open, so it is not a statement
of the payload and its wording is unchanged. It is **checked** as satisfied by
RFC-0010's codec, which the tree implements as
`CanonicalCodec::raw_to_wire`, `CanonicalCodec::wire_to_raw` and
`CanonicalCodec::mint`.

The companion line beneath it names `crates/octo-wallet/tests/fixtures/identity/`
as the directory holding TV-1 through TV-4. That directory does not exist in
the tree; the vectors that do exist are in `crates/octo-ident/tests/`, and
Amendment 4 points TV-1 at them.

### Amendment 6 — the consequence of the election

This amendment adds no rule of its own. The Note deleted in §Amendment 3
assumed that a DID's bytes and the public key are the same thing; two rules
answer the questions that assumption raised, and both are stated once,
elsewhere:

- Where a verifier obtains a public key, and that no key is decoded out of a
  DID: **RFC-0873 Rule F5**.
- What a boundary that stores or compares an identity uses, and how a stored
  DID and a stored key are kept consistent: **RFC-0976 Rules G2 and G3**.

RFC-0009's §Verification answers neither question after this amendment, and
nothing here re-answers them in other words. No sentence here states the
payload; the election is RFC-0976's and the provenance is RFC-0873's.

### Amendment 7 — the three remaining places that state the payload

Three further places in RFC-0009 state the payload. All three are **deleted**,
and each is quoted here — with its alignment whitespace normalised to the width
of this document — so that the document describes no site it does not show:

1. **The `id` field comment in §Identity Struct.** RFC-0009's struct carries:

   > pub id: String, // W3C DID: `did:octo:<multibase(z)-encoded-32-bytes>`

   The comment is **deleted**, and the field's replacement names the canonical
   DID and cites RFC-0010 §Algorithms `mint`, stating no payload.

2. **TV-3's `audience_did`.** The vector's input stanza carries:

   > audience_did: "did:octo:z<base58btc of pubkey B>" (ikm)

   The line is **deleted**, and its replacement names the canonical DID of pubkey
   B and cites RFC-0010 §Algorithms `mint`. The vector's expected capability
   root is a measurement of a DID string, so the vector's own value changes with
   the string; RFC-0009's expected line points at
   `crates/octo-wallet/tests/fixtures/tv3.json`, which is not in the tree, so
   this amendment records the consequence instead of editing a fixture that does
   not exist. The measurement that two strings derive two different roots is
   TV-0137-8.

3. **The Node Identity row of §Role/Authority Coverage Table.** The row's cell
   carries:

   > `DID = did:octo:<multibase(z)-32-bytes>`

   The cell is **deleted** and replaced by one naming the canonical DID and
   citing RFC-0010 §Algorithms `mint`. The row's authority and lifecycle columns
   are unchanged.

### Amendment 8 — the rejected row in §Alternatives Considered

RFC-0009 §Alternatives Considered carries this row:

> | **Hash(public_key)** as ID | Deterministic; ID is the public key | No channel separation; loses unlinkability across audiences | Rejected — violates pairwise unlinkability invariant |

The row is **deleted**, and **no citation replaces it**: the row states what
it rejects rather than where the payload is defined, and the form it rejects is
the one RFC-0976 Rule G2 elects, which this amendment names elsewhere. The
alternative it rejects is the form RFC-0010 §Algorithms `mint` derives and
Rule G2 elects, so a row rejecting it contradicts the corpus in the document
the corpus amends. Its **Cons** cell is
answered where it is raised: RFC-0009 §Capability Keys derives "an independent
capability key (SimpleX-style pairwise unlinkability)" for each
`(audience_did, channel_id)` pair, and that document's own §Adversarial Review
makes the capability key's derivation, not the identity form, the subject of
the unlinkability threat. Per-audience separation is therefore carried by the
capability key, and the identity form does not carry it.

### Amendment 9 — RFC-0011's CLI-side DID construction

RFC-0011 §Subcommand Taxonomy (`rfcs/accepted/process/0011-octo-cli-substrate.md`)
carries this line as item 2 of its `[ADD]` surface:

> 2. `octo_wallet::Did` — new newtype in `octo-wallet` Layer B. Substrate
>    today has no `Did` type. CLI-side construction: `did:octo:` prefix +
>    base32 encoding of `key.public_key_bytes()`. `[ADD] pub struct Did(pub
String)` + `IdentityKey::did(&self) -> Did`.

The **CLI-side construction** clause is **deleted** and replaced by:

> **CLI-side construction: none.** `IdentityKey::did` returns the canonical DID
> of RFC-0010 §Algorithms `mint`, which RFC-0976 Rule G2 elects as the form a
> boundary stores. The `Did` newtype and `IdentityKey::did(&self) -> Did` carry
> that value and construct nothing of their own.

The `Did` newtype and the method signature are unchanged.

The clause states a **third spelling** of the payload, and no other document in
the corpus uses it: it is neither RFC-0872's signature form nor either retired
hex spelling, and it carries no multibase marker. It also collides with a shape
RFC-0010's `parse` accepts: RFC-0010 §Algorithms `parse` step 3 reads a bare
`did:octo:` prefix whose suffix decodes as base32-no-pad in exactly 52
characters as a legacy input, and the tree implements that branch
(`allow_legacy_bare`). A DID built the way the clause says is exactly that
shape, so the tree reads it as the legacy form — and refuses it, because the
base32 decoder turns 52 characters into 32 bytes and the legacy renderer
demands 52 (TV-0137-6's sibling case). The clause names a string the tree
cannot read, which is the strongest available argument for deleting it rather
than correcting it.

## Conformance

This amendment states no payload, so it is not conformity to a payload that is
measured here. What it states is what the tree already does, because that is
what makes the deletion safe rather than merely tidy.

- **The tree has one implementation.** A search of every crate's source for
  the substrate's constructor and for the codec's mint, reading the enclosing
  definition of every hit and following the definitions that delegate to it,
  yields twenty-nine definitions that derive an identity DID's wire string
  from a public key, and every one of them reaches `CanonicalCodec::mint`;
  three more render the wire string from a hash the tree already holds, so the
  tree has thirty-two places that produce the identity's wire string and one
  definition behind all of them. The landed fix record
  `2026-12-11-0985-identity-wire-form.yaml` holds all thirty-two in its
  closure, so a lens re-runs the search against that list rather than against
  this sentence.
- **Two definitions in the codec look like producers and are not.**
  `CanonicalCodec::parse` validates a shape and returns the string it was
  given; its legacy branch calls `CanonicalCodec::legacy_to_wire`, whose base32
  decoder turns the retired spelling's 52 characters into 32 bytes where the
  renderer demands 52, so every retired base32 input fails with
  `InvalidLength`. The definition that re-mints the retired hex spellings by
  the key they carry is `did_forms::parse_identity_did`, which is among the
  twenty-nine and whose own comment says so.
- **One site still accepts the other reading, and it is named here.**
  `crates/octo-ident/src/registry.rs`'s `hash_key_pair_is_consistent` accepts a
  `(canonical_hash, public_key)` pair when the hash equals the key — the cutover
  placeholder — and no write path produces that shape. The tree is therefore
  conformant in what it mints and not yet conformant in what it accepts. This
  amendment does not close that site; mission `0137-a` does, and it is named
  here rather than left for a reader to find.
- **The other reading's rendering can be one the parser refuses.**
  `CanonicalCodec::parse` requires 43 to 44 characters, and a 32-byte payload
  renders shorter when its leading bytes are zero, so for some keys the
  reading RFC-0009 states produces a string the canonical parser refuses
  (TV-0137-6). Most such renderings fall inside that range and are accepted,
  the range itself being the one RFC-0873 §The DID string forms states, so a
  length check separates neither the form nor the payload — which is the reason
  the corpus separates the forms by field rather than by shape (RFC-0872
  Rule G1.2).

## Evidence

These measurements are about **the text being deleted**, not about the
payload: each one is a reason the deleted statement cannot stand. The payload's
own vectors are RFC-0010's.

| Evidence  | Measurement                                                                                                                                                                                                                                                                                                                                                                                                                 |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0137-7 | RFC-0009's example DID `did:octo:z6MkhaXgBZDvotDkfaiztiGiC2QtKLGpbnnEGta2doK` has a payload of 42 characters that decodes to 31 bytes, so it is not a well-formed DID under any form RFC-0874 distinguishes; and RFC-0871's `from_did`, labelled the RFC-0009 canonical form, is that same payload with `L5257` inserted — 47 characters decoding to 34 bytes, so an Accepted RFC's vector reproduces the malformed example |
| TV-0137-6 | For the key `000102…1f`, the raw-key rendering is 42 characters because its bytes begin with a zero byte, and `CanonicalCodec::parse` refuses it with `InvalidLength` because the codec requires 43 to 44                                                                                                                                                                                                                   |
| TV-0137-8 | For the key `0102…20`, whose raw-key rendering is 43 characters and is accepted, the raw-key rendering and the canonical rendering derive **different** capability roots: `19dd980d…5b2118` and `7619d244…a7a596a6`. The DID's string is the HKDF input keying material                                                                                                                                                     |
| TV-0137-9 | For the key in TV-0137-6, `AudienceId::from_str` refuses the raw-key rendering with `InvalidAudienceId`, so the tree derives no capability root under that rendering for that key                                                                                                                                                                                                                                           |

Each measurement was taken with the tree's own code:
`CanonicalCodec` in `crates/octo-ident/src/lib.rs` for the length checks, and
`derive_capability_key` in `crates/octo-wallet/src/identity.rs` for the two
roots, with the seed of RFC-0009 TV-3 and the channel `test-channel-001`.

**The identifiers are not renumbered.** The earlier draft of this amendment
carried nine vectors, TV-0137-1 to TV-0137-9, and the four above keep the
numbers they had. TV-0137-1 to TV-0137-5 measured the payload — the mint's
hash, the canonical DID, the raw-key rendering — and they are **retired with
it**: a vector of the payload states the payload by example, which is the copy
this amendment removes. The landed fix record
`2026-12-11-0985-identity-wire-form.yaml` cites -1, -2 and -3 for those three
values; each is reproducible from RFC-0010's own tests and from `mint` on the
key that record names, so a reader following that citation reaches the value
through the definition rather than through a retired table.

## Alternatives Considered

| Alternative                                                          | Why it was not chosen                                                                                                                                                                                                                                           |
| -------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Correct RFC-0009's bullet instead of deleting it                     | A correction writes the payload into a second document, which is the defect this amendment removes; and it would put the definition in a Draft every document citing it has to wait for. See §Why a deletion rather than a correction.                          |
| Keep RFC-0009's statement and rely on the reader to find RFC-0010    | The two documents would then state the same fact twice with no rule saying which governs, which is what produced the eleven documents in §Statements corrected in place.                                                                                        |
| Give the forms different prefixes, so a receiver can tell them apart | A wire-format break for a disagreement about a payload. RFC-0872 Rule G1.2 already accepts that the wrong form is undetectable and fixes the separation by field instead. A prefix change would invalidate every stored DID and every signature that names one. |
| Delete the bullets and add no citation                               | A deletion without a pointer leaves RFC-0009 silent about its own DID format, and a reader of that document alone would have nothing to follow. The citation is what makes the deletion safe.                                                                   |
| State the definition in this amendment, and cite it from RFC-0009    | That is the tenth statement again, in a Draft, which every document that needs the definition would then have to cite from a document under review. The definition is RFC-0010's and stays there.                                                               |

## Compatibility

| Surface                                                | Before                                                            | After                                                                                                                                                                                              |
| ------------------------------------------------------ | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The public key's own encoding                          | stated by RFC-0009 §Encoding                                      | not decided by this amendment                                                                                                                                                                      |
| The identity DID's payload                             | stated by RFC-0009 and eleven others                              | stated by RFC-0010 §Algorithms `mint` only; the eleven were corrected in place on 2026-12-15, and RFC-0009 by this amendment                                                                       |
| The identity form a boundary stores                    | stated by RFC-0009's bullet                                       | stated by RFC-0976 Rule G2 only                                                                                                                                                                    |
| The wallet's returned DID                              | the canonical DID                                                 | unchanged                                                                                                                                                                                          |
| RFC-0872's signature form                              | as RFC-0872 §Data Structures renders it                           | unchanged, and still not an identity                                                                                                                                                               |
| RFC-0985's `identity` field                            | named RFC-0009's DID form                                         | names the RFC-0010 canonical form                                                                                                                                                                  |
| The corpus's own RFC-0009 text                         | states it in seven places and rejects an alternative in an eighth | states it in none: five of its sites cite RFC-0010 §Algorithms `mint`, one cites RFC-0010's vectors, one cites RFC-0873 Rule F5 with RFC-0976 Rule G2, and one is deleted with no citation         |
| RFC-0011's CLI-side construction                       | built its own string from the key                                 | constructs nothing; returns `IdentityKey::did`                                                                                                                                                     |
| The eleven documents in §Statements corrected in place | stated the payload in their own words                             | each was corrected in place on 2026-12-15; the sites that still need the bytes cite RFC-0010 §Algorithms `mint`, RFC-0871's TV1 cites RFC-0872 §Data Structures, and RFC-0011-x leaves no citation |

## Dependencies

**Requires:**

- RFC-0009 (Accepted; the document this amendment amends)
- RFC-0011, the `octo` CLI Substrate (Accepted; `rfcs/accepted/process/0011-octo-cli-substrate.md`; the document §Amendment 9 amends)
- RFC-0010 (Accepted; the one definition this amendment cites)
- RFC-0976 (Accepted; the one election this amendment cites)
- RFC-0872 (Accepted; the signature form and the field→form rule)
- RFC-0873 (Accepted; Rule F5, and the retired spellings)

**Required By:**

- RFC-0985 (Draft; the configuration carrier, whose `identity` field names
  the form and whose Dependencies table lists this amendment).

No Accepted RFC depends on this amendment. RFC-0985 is a Draft and does, so
the dependency is stated here rather than left for a reader to discover.

**Optional:**

- RFC-0874 (Accepted; the shape test that tells the retired spellings apart)
- RFC-0876 (Accepted; §Statements records it as one of the eleven documents that
  stated the payload, and its row names what the in-place edit deleted)
- RFC-0957, RFC-0957-A1, RFC-0011-a, RFC-0011-x, RFC-0968, RFC-0871 and RFC-0958
  (Accepted; each restated the
  payload and was corrected in place on 2026-12-15 — see
  §Statements corrected in place)

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.2.0   | 2026-12-14 | Initial draft. Deletes RFC-0009's seven statements of the identity DID's payload and the row that rejects an alternative, and RFC-0011's one statement: eight of the nine targets are replaced by a citation — six of RFC-0010 §Algorithms `mint`, one of RFC-0010's vectors, one of RFC-0873 Rule F5 with RFC-0976 Rule G2 — and the ninth is deleted outright. Writes no statement of the payload itself, and records the eleven Accepted documents that restate it and are corrected by their own in-place amendments.                                                                                                                                                        |
| 0.3.0   | 2026-12-15 | **The eleven documents are corrected in place.** The eleven Accepted documents this document recorded as not touched were edited in place on 2026-12-15: each payload restatement was deleted and replaced where the section still needs the bytes by a citation of RFC-0010 §Algorithms `mint` (RFC-0871's TV1 names the signature-form DID RFC-0872 §Data Structures assigns there, and RFC-0011-x leaves no citation), and each document's Version History records the in-place amendment; RFC-0873's §A5 and Rule F7 also drop the cutover-placeholder pair, and the RFC-0875/RFC-0876 pair pin moves to v1.6 in both headers. §Statements records the population corrected. |
