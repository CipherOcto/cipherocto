# RFC-0975 (Networking): The Key Travels — the protocols that carry the holder's key

> **Status:** **Accepted (v0.7)** (promoted 2026-11-28, amended in place 2026-11-28). The specification is complete; the implementation lands with the missions named in §Implementation Phases. This document is the **protocol half** of the identity-derivation work: it changes the payloads that carry a holder's identity, the artifacts that store it, and the migrations that move the tree's existing sites. The **substrate half** — the derived identity, the key-holder proof and the gate — is RFC-0976, which this document requires.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

**Accepted (v0.7) — promoted 2026-11-28, amended in place 2026-11-28.** **The amendment
set is stated once, in the table below**, and every amendment carries its replacement
text — the house convention RFC-0874 set for itself when it amended RFC-0873. This
document's **own** amendment set is stated once too, in §Status below that table.

| amended document                           | what is amended                                                             | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------ | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0873 Rule F5                           | the deferral of the paid-query path's holder derivation                     | _A consumer that needs a public key obtains it from the signer or key holder that owns it… A spend-ledger row's holder DID is the canonical DID **derived from the holder's key**, and the holder's key is carried by the paid-query payload and proven by a key-holder proof (RFC-0975 Rule P1)._ The deferral sentence is **removed**: this document defines it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| RFC-0873 Rule F8                           | the case a boundary cannot distinguish                                      | _…in that case the parser MUST accept it and MUST report a shape-agnostic mismatch. A boundary that cannot distinguish the accepted value from another form MUST obtain the identity form from the key holder (Rule F5) instead: it receives the key, derives the DID, and verifies the holder's proof of possession (RFC-0975 Rule P1)._ The rule's _instruction_ is unchanged; what changes is that the mechanism now exists.                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0873 §Future Work FW-4                 | the deferral itself                                                         | **Closed** by this document.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0873 §Future Work FW-1                 | the wire-format tag                                                         | **Closed as not needed** by RFC-0976 — see RFC-0976 §Alternatives Considered.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0873 §Data Migration Mechanism, item 5 | a row the migration cannot canonicalize                                     | _…a row it cannot canonicalize is **marked** and the migration continues: the record is kept, marked unverified, excluded from verified aggregates, and reported (RFC-0976 Rule G7). The migration aborts as a whole only on a row it cannot **read**._ The abort-on-any-row rule is what this document replaces, because a doubt about one row must not strand every other row's migration.                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0862 §No-DID-validation convention     | the spend ledger's holder column, and the migration's abort-on-any-row rule | _The holder DID is **derived** from the holder's key, which the paid-query payload carries, and the holder's proof of possession is verified before the row is written. The write path **refuses** a holder it cannot derive. The marking of RFC-0976 Rule G7 applies to a **stored row** the migration cannot canonicalize, not to a row the write path was asked to file: a doubt about a stored row's spelling must not cost a holder a balance, and a doubt about a request is a request that is refused._ The **abort-as-a-whole** rule (RFC-0862 v2.0.14, and TV-0862-14c/-14d with it) is **replaced** by the replacement text this document states once, in the RFC-0873 §Data Migration Mechanism row above. A doubt about one row's spelling must not strand every other row's migration, and it must not cost a holder a balance |
| RFC-0957 §Mint                             | the mint request's holder                                                   | The mint request carries the holder's public key and a key-holder proof; the issuer derives the holder's canonical DID from the key. The request's `holder_did` becomes a non-authoritative echo (RFC-0976 Rule G5).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

**No other RFC is amended.** RFC-0873 §A1.1 — the fallback DID for a key that is not 32
bytes wide — is **not** amended here: that is the substrate's business, and **RFC-0976
amends it** with the `CapabilitySigner::did()` change that retires the fabrication.
RFC-0874 is **not** amended: it governs how the DID forms are _discriminated_, and
this document changes what a boundary is _given_, not what it can read. RFC-0009 is
**not** amended: this document uses the algorithm registry RFC-0009 already defines, and
does not change it.

Where this document and RFC-0873 differ, this document governs **the derivation of an
identity** and RFC-0873 governs everything else about identity forms.

### This document's own amendment — v0.7

**Amendment v0.7 (2026-11-28, in place while Accepted).** The compatibility section's
first bullet is amended. It said the requests' `holder_did` field is "**gone** — not
deprecated, not echoed, not retained", which contradicted this document's own
obligations table, its own implementation phases, and the replacement text this
document states for RFC-0957 §Mint — all three of which make the asserted field a
**non-authoritative echo** (RFC-0976 Rule G5). A document that contradicts itself
cannot be an oracle, and the contradiction is resolved in favour of the three
statements that carry the rule's own citation.

| site                             | what is amended                | the replacement                                                                                                                                                                                                                                                                                                                                                                      |
| -------------------------------- | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| §Compatibility, the first bullet | the fate of the asserted field | The mint request's and the issue request's asserted `holder_did` survives **only as a non-authoritative echo** (RFC-0976 Rule G5): the receiver derives the identity from the key, refuses a value that does not name that key, and stores nothing asserted. The paid-query payload has no holder field to echo: its caller-supplied hint is replaced by the holder's key and proof. |

No other site is amended. The bullet's substance — a clean break, no window, no
dual-write period, no dated retirement, the payload kinds keeping their ids and the V2
precedent — is unchanged, and so is every other bullet.

**This document is half of a pair, and the split is deliberate.** The devil's advocate
in the second review round made the case that the two halves — the type discipline and
the gate, which are cheap and stop the pattern from returning, and the key-travel
design, which changes every identity-carrying protocol and is the expensive half — have
very different prices and different blast radii. **RFC-0976** is the cheap half: it
lands the type that cannot be constructed from a string, the proof of possession, the
marker and the enforcement, and it changes no wire payload. **This document** is the
expensive half: it changes the payloads, the artifacts and the migrations, and it
requires RFC-0976.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

An identity string that a boundary cannot verify is a liability, and RFC-0873 proved that
the substrate cannot verify one: the canonical DID and the signature DID are
byte-indistinguishable, so a boundary that is handed a DID **cannot know which form it
holds**. RFC-0873 Rule F8 answers that with an instruction the tree cannot currently
obey — a boundary that cannot distinguish MUST obtain the identity form from the key
holder — because **the holder's key does not reach the boundary that needs it**. The
mint request carries a `holder_did` string; the paid-query payload carries no holder at
all; and the capability token, which does carry a `holder_pub`, carries the **issuer's**
key and not the holder's, so it does not help the holder's own boundaries.

**RFC-0976 builds the machinery**: the derived identity, the key-holder proof, the
unverified marker, and the gate that fails the build on an asserted identity. This
document **applies it to the tree**. Every protocol that acts for a party now carries
that party's **key** and a **proof of possession**, and the boundary **derives** the
identity from the key and verifies the proof before it stores, compares, or acts on it.
The spend ledger's holder column is written from the derived identity and its drain
takes the same; the mint request's asserted `holder_did` becomes a non-authoritative
echo; the capability token's `holder_pub` is renamed to `issuer_pub`, because it holds
the issuer's key and a name that says "holder" is a lie the type currently tells; the
ZK capability's public inputs carry the derived value; and the **revocation request —
which today lets any admitted envelope revoke any DID — gains the revoking party's key**
and a check that the target is the identity that key derives.

The result is that a boundary either **holds the key** and derives the identity, or
**holds no key** and treats the value as unverified and says so. There is no third
state in which a boundary stores an identity it cannot verify, and no protocol in which
that state is expressible.

The tree is **pre-production** — no deployment, no testnet, no generated DID, no stored
DID, and nothing to be compatible with — so the change is a **clean break**: the
payload's shape changes and the old shape is deleted with it, with no window, no
dual-write period and no deprecation schedule. What the production scenario will need
is written down as **guidance** in §Compatibility, and implemented by the RFC that
faces it.

## Dependencies

**Requires:**

- RFC-0976 (Networking): The Derived Identity — the derived identity, the key-holder
  proof, the unverified marker and the gate; this document's protocols carry the key
  that RFC-0976's type derives from, and its migrations are what shrink that gate's
  baseline
- RFC-0873 (Networking): DID String Forms and Migration — the two DID forms, the
  canonical derivation, and Rule F9's prohibition on a dual-written identity
- RFC-0957 (Economics): Payment Caveat — the mint request this document changes
- RFC-0958 (Proof Systems): ZK Capability Subclass — the public inputs this document
  changes

**Related (not required):**

- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the discrimination
  mechanism, which this document does not change and does not need
- RFC-0968 (Economics): Reputation Registry — a reputation identifier is a subject,
  not an identity, and this document does not change it
- RFC-0967 (Economics): Policy — the policy layer that decides whether a context is
  legitimate, which the proof does not decide

> Dependency validation: the graph is acyclic (RFC-0010 ← RFC-0873 ← RFC-0874, and
> RFC-0976 above all of them, with RFC-0975 above RFC-0976). No 2-cycle sibling is
> declared, so the §Dependency Validation Rules' 2-cycle atomic-promotion gate does not
> apply.

## Design Goals

| Goal | Target | Metric                                                                                                                                                                                         |
| ---- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | 0      | protocol schema fields that carry an **asserted** identity string for an actor whose key the protocol verifies — the gate's finding count, exemptions excluded, **beyond RFC-0976's baseline** |
| G2   | 0      | stored identities that no key can re-derive — the count of rows marked unverified in every DID-bearing artifact                                                                                |
| G3   | 1      | identity form a boundary must store: the canonical DID, derived from a key at every write                                                                                                      |
| G4   | 0      | identities derived from a DID string — the count of call sites that build an identity from a string rather than from a key                                                                     |
| G5   | ≤ 1 µs | identity derivation — one BLAKE3 hash plus one base58btc encode, unchanged from RFC-0873's target                                                                                              |
| G6   | 0      | balances or allowances that a spelling split can separate — the property RFC-0873 Rule F9 states, and the one this RFC makes structural                                                        |

## Motivation

### The tree stores an identity nobody can verify

The spend ledger's `holder_did` column is a **primary key** over a prepaid balance, and
the ledger receives that value as a caller-supplied hint. The wallet node's paid-query
handler has no holder to derive it from, because the payload carries no holder at all.
RFC-0873 Rule F5 requires the ledger's holder DID to be the canonical DID of the holder
whose capability is presented, and it defers the paid-query path's holder derivation to
"the RFC that changes that payload" — RFC-0873 FW-4.

That RFC has not been written, and in the meantime the deferral is load-bearing. The
ledger's boundary check proves the **vocabulary**, not the canonicality: the canonical
DID and the signature DID are the same bytes, so the ledger accepts a value it cannot
classify and calls it canonical. The migration works around the gap by exploiting the
fact that the signature form is invertible — a row's canonical sibling is computable — so
it can detect _two spellings of one identity_ and refuse to merge them. That detection
catches the case where the holder has both spellings filed. It cannot catch a **lone**
signature-form row, which is byte-identical to a canonical row and is therefore
undetectable at that boundary, ever.

A boundary that cannot classify a value is a boundary that is storing a claim it cannot
check. The round-3 review of this family recorded that as the one finding that could not
be closed in code, because the code is the wrong place: the _protocol_ has to change.

### Asserting an identity is the shape of the mistake

Every instance of the defect has the same shape. A protocol has a field for a party's
identity. The field is a string. The party asserts its value. The receiver stores it.
The receiver cannot check it, because it has nothing to check it against — the other
party's key.

The pattern is not a bug in one artifact; it is a _type_. The fix is to make the type
unrepresentable: a protocol that needs an identity it can verify carries a **key**, and
the identity is derived from it at the boundary that verifies. A protocol that needs a
subject it cannot verify (a peer in a contact list, a subject in an attestation) carries
a string and is _required to say_ that the value is unverified.

**The type is RFC-0976's.** This document does not define it; it **carries** it. The
distinction is the one the devil's advocate drew: the type discipline is cheap and
protective, the protocols that must carry the key are expensive, and the tree needs the
second only because the first exists.

## Roles and Authorities

### Roles

| Role            | Identifier                          | Base capabilities                                                                                                                  | Who can assume it                                 | Who can revoke it                                       |
| --------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------- |
| Key Holder      | the holder's 32-byte public key     | signs a key-holder proof for one purpose and context; names itself by the DID derived from that key                                | any holder of an Ed25519 key                      | the holder, by rotating the key                         |
| Asserting Party | the request's sender                | supplies the public key it wants the identity derived from; supplies a proof when the context requires one                         | any protocol caller                               | n/a — the role ends with the request                    |
| Boundary        | the receiving component             | derives the identity from the supplied key; verifies a proof; refuses a disagreement between an asserted value and the derived one | any component that stores or compares an identity | the artifact's owner, by changing the artifact's schema |
| Issuer          | the node that mints the capability  | signs the capability with its own key; derives the holder's DID from the holder's key and binds it in the caveat chain             | a wallet or capability-issuer node                | the platform maintainers                                |
| Artifact Owner  | the component that owns an artifact | decides the migration state of the artifact; decides the deprecation window for each retired spelling                              | the component that owns the artifact              | the platform maintainers                                |
| Adjudicator     | the operator                        | resolves a stored identity that no key can re-derive: re-derives it with the key, refunds it, or writes it off                     | the platform operator                             | the platform maintainers                                |

### Authorities

| Action                                       | Granting role  | Scope      | Expiry                                              | Audit trail                                     |
| -------------------------------------------- | -------------- | ---------- | --------------------------------------------------- | ----------------------------------------------- |
| Deriving an identity from a key              | Boundary       | read/write | none — a pure function                              | none — deterministic                            |
| Accepting a key-holder proof                 | Boundary       | read       | bound to the proof's context, never to a wall clock | the artifact's own record of the accepted proof |
| Refusing an asserted value that disagrees    | Boundary       | read/write | none                                                | the refusal's diagnostic names both values      |
| Minting a capability for a holder            | Issuer         | write      | the holder's proof of possession                    | the capability's own caveat chain               |
| Revoking an identity                         | Key Holder     | write      | the derived identity matches the target             | the registry's revocation record                |
| Closing a deprecation window for an artifact | Artifact Owner | admin      | per artifact                                        | the artifact's version history                  |
| Adjudicating an unverified stored identity   | Adjudicator    | admin      | until the row is resolved                           | the adjudication record                         |

### Role transitions

| From                    | To          | Trigger                                        | Deterministic? | Side effects                                | Signing required |
| ----------------------- | ----------- | ---------------------------------------------- | -------------- | ------------------------------------------- | ---------------- |
| asserted (pre-RFC-0975) | derived     | the protocol starts carrying the key           | Yes            | the stored identity is rewritten            | no               |
| derived                 | unverified  | the key is no longer derivable for the row     | Yes            | the row is marked and reported              | no               |
| unverified              | derived     | the adjudicator supplies the key               | No             | the row is rewritten, the marker is cleared | no               |
| unverified              | written off | the adjudicator decides the row is unclaimable | No             | the balance is released to the operator     | yes              |

### Out-of-scope roles

- **The peer table is a contact list, not an identity-verifying boundary.** A peer in the
  mesh's peer table is a remote party whose key the operator does not hold, so the table
  cannot derive its identity. The table keeps its permissive rule and is **required to
  report** the value as unverified. This is a named transfer, and the mechanism it names
  exists: a peer's identity is verified where the peer's **envelope** is verified, and
  an envelope's `from_did` is the signature form — which carries the peer's key — so
  the canonical DID is derivable from the envelope alone. The verification belongs to
  the envelope path, not to a local address book.
- **The reputation identifier is a subject, not an identity.** RFC-0968's identifier is
  not a key's DID and this document does not change it.
- **The market record's counterparties are named, not verified.** The settling party
  names the buyer and the seller in a settlement record, and neither is verified there:
  the settling party presents its own capability, and the buyer presents no capability
  at settlement. The record's counterparty fields are therefore **named subjects**, and
  a counterparty's identity is established where that counterparty acts — under its own
  capability, not in the settlement record.

### Role/Authority Coverage Table

| Role            | Identifier                      | Authority Scope | Lifecycle                                                                 | Source/Ref                         |
| --------------- | ------------------------------- | --------------- | ------------------------------------------------------------------------- | ---------------------------------- |
| Key Holder      | 32-byte public key              | none            | key rotation replaces the key, and with it the identity                   | RFC-0976 §Data Structures          |
| Asserting Party | the request's sender            | none            | stateless — one request                                                   | §Protocol Obligations              |
| Boundary        | the receiving component         | read/write      | stateless — a validation function, justified by RFC-0976 §Data Structures | RFC-0976 §Data Structures          |
| Issuer          | the minting node                | write           | stateless — one capability per mint                                       | §Protocol Obligations              |
| Artifact Owner  | the artifact's owning component | admin           | stateless — the migration state is the artifact's version                 | RFC-0873 §Data Migration Mechanism |
| Adjudicator     | the platform operator           | admin           | stateless — one decision per row                                          | RFC-0976 §Algorithms (B4)          |

## Specification

### System Architecture

```mermaid
graph TB
    H[Key Holder] -->|public key + proof| M[Mint request]
    M -->|derives the identity| W[Wallet mint boundary]
    W -->|derived identity| L[Spend ledger]
    H -->|public key + proof| Q[Paid-query payload]
    Q -->|derives the identity| N[Wallet node paid-query handler]
    N -->|derived identity| L
    H -->|public key + proof| R[Revocation request]
    R -->|derives the identity| V[Registry revoke boundary]
    W --> REG[(Registries)]
    N --> REG
    V --> REG
```

The same derivation runs at every boundary: the key arrives, the identity is computed,
and the computed value is what is stored. The type that computes it is **RFC-0976's**;
this document is the set of boundaries that carry it.

### Data Structures

**There are none of this document's own.** The derived identity, the authenticated
identity, the key-holder proof, the canonical body and the unverified marker are
**RFC-0976 §Data Structures**, and this document uses them without redefining them.

What this document defines is the **shape of the payloads that carry the key**. The
mint request gains `holder_public_key: [u8; 32]` and a proof; the paid-query payload
gains the same; the revocation request gains the same; the spend ledger's APIs take the
authenticated identity rather than a string; and the capability token's `holder_pub` is
renamed to `issuer_pub`. Each is a row in §Protocol Obligations.

### Algorithms

The derivation, the proof's construction and its verification are **RFC-0976 §Algorithms
(B1, B2, B3)**. This document specifies only what happens at the boundaries that carry
the key:

```
resolve_actor(public_key, purpose, context, proof) -> AuthenticatedIdentity:
    # RFC-0976 B1 derives, RFC-0976 B3 verifies. The boundary does neither
    # step itself and cannot skip either.
    return authenticate(public_key, purpose, context, proof)?
```

and, at the ledger:

```
write_holder_row(authenticated: &AuthenticatedIdentity, capability) -> Result:
    # The row's key is the DERIVED canonical DID. A caller cannot file a
    # spelling, because a caller cannot supply one.
    return ledger.upsert(authenticated.did(), capability, balance)

drain(authenticated: &AuthenticatedIdentity, capability) -> Result:
    # The drain is a read-modify-write, so it decides which row is charged.
    # It takes the same authenticated identity the write path takes, for
    # the same reason: a charge decided by spelling is the defect.
    return ledger.try_deduct(authenticated.did(), capability, cost)
```

### Rules

- **Rule P1 — the key travels, and the identity is derived.** A protocol that acts for
  an actor MUST carry that actor's public key and the actor's key-holder proof. The
  boundary MUST derive the canonical DID from the key and MUST verify the proof before
  the derived identity is stored, compared, or acted on. The **proof is required**, not
  optional: a request that names an identity is the request that must show it holds the
  key, and a public key is public, so the key alone names anyone.
- **Rule P2 — an asserted value may travel only as a non-authoritative echo.** If a
  protocol retains an identity field for compatibility, it is a display field: the
  receiver MUST derive the identity from the key, MUST refuse a value that does not
  name that key, and MUST NOT store the asserted value. The refusal is **by key**
  (RFC-0976 §Algorithms): the canonical form and the signature form are two spellings
  of one key, and both are accepted for the same key.
- **Rule P3 — a revocation names its actor.** A revocation is the one path where the
  subject and the actor are the same party, and it is the path where the two cannot be
  confused. The revocation request MUST carry the revoking party's public key and a
  key-holder proof over the request body; the boundary derives the identity and MUST
  refuse a revocation whose target is not that derived identity. The tree has no other
  authority that may revoke an identity, so **only the holder revokes its own
  identity**; a revocation of an identity the revoker does not hold is an assertion,
  and the gate reports it.

**The substrate's rules are RFC-0976's**, and this document applies them: Rule G1 (an
identity is derived, never asserted), Rule G2 (the handle is the only identity type),
Rule G3 (an identity in this substrate is an Ed25519 key), Rule G4 (a proof binds its
purpose and its context), Rule G5 (an asserted value travels only as
a non-authoritative echo), Rule G6 (envelopes keep the signature form), Rule G7 (an
unverifiable stored identity is marked, kept and reported), Rule G8 (the gate) and Rule
G9 (a subject is not an actor).

### Protocol Obligations

| Protocol                                                                                            | today                                                                                                                                                                                                                                                                                                                                                           | after this RFC                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the mint request                                                                                    | `holder_did: String` asserted by the requester                                                                                                                                                                                                                                                                                                                  | `holder_public_key: [u8; 32]` plus a key-holder proof over the request body; the wallet derives the identity (B2). The asserted `holder_did` becomes a non-authoritative echo (RFC-0976 Rule G5). **The requester is the holder, or carries a holder-signed proof made for the mint context**: today the mint request carries no key and no signature at all, and the token's "holder" signature is the **issuer's** — so the RFC's proof has no signer unless the requester is named (see §Adversary Analysis, Decision 7)                                                                                                                                                                                                                                                              |
| the paid-query payload (RFC-0873 FW-4)                                                              | no holder at all; the handler takes a caller-supplied hint                                                                                                                                                                                                                                                                                                      | the holder's key and proof travel in the payload; the ledger's holder column is written from the derived identity                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| the capability issue request (`IssueRequest::holder_did`)                                           | `holder_did: String` asserted by the requester at the capability issuer's node                                                                                                                                                                                                                                                                                  | `holder_public_key: [u8; 32]` plus a key-holder proof over the request body, exactly as the mint request does. The issuer derives the holder's canonical DID from the key and binds it in the caveat chain it mints the token with, so the token's holder field is derived rather than copied. This is the second site the gate's baseline names, and it is the same defect as the mint request: a DID the receiver cannot check                                                                                                                                                                                                                                                                                                                                                         |
| the capability token                                                                                | `holder_did: String`, copied verbatim at mint and **not covered by the holder's signature** — the signed message covers the algorithm, the root id and the caveats, not the holder field. The token's `holder_pub` is the **issuer's** key: `CapabilityToken::mint` takes the issuer as its signer, so the token holds the issuer's key beside the holder's DID | the issuer derives the holder's canonical DID from the request's key and **binds it in the caveat chain**, so the macaroon's chain commits to it; the holder's signature does not, and does not need to — the holder did not choose the field. The token's `holder_pub` field is **renamed to `issuer_pub`**, because it holds the issuer's key and a name that says "holder" is a lie the type currently tells. The token's `holder_sig` is renamed with it to `issuer_sig`, because it is the issuer's signature. The consequence is stated rather than hidden: **the token carries no holder key**, so the holder's identity cannot be re-derived from the token alone, and every later path that needs the holder — the drain — carries the key itself (the paid-query payload does) |
| the role-binding body                                                                               | `operator_did` asserted                                                                                                                                                                                                                                                                                                                                         | unchanged — RFC-0873 Rule F5 already takes the operator key from the signer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| the attestation envelope and receipt                                                                | `signer_did` (signature form) in the envelope                                                                                                                                                                                                                                                                                                                   | unchanged in the envelope (RFC-0976 Rule G6); the receipt's `signer_did` is the derived identity                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| the spend ledger row                                                                                | `holder_did` primary key, written from a hint; **the write API and the drain API both take a caller-supplied string**, so the path that decides which row is charged still decides it by spelling                                                                                                                                                               | written from an **authenticated** identity, and **both** the write API and the drain API take that identity rather than a string. The drain is a read-modify-write, not a read, so changing only the write path would leave the charge decided by spelling. **The phase evaluates the re-key-by-capability-id alternative first** (§Alternatives Considered): if the balance's key is the capability rather than the identity, the split cannot happen and the migration is not needed                                                                                                                                                                                                                                                                                                   |
| the ZK capability's public inputs                                                                   | `holder_did: String`, **hashed into the signed message root**, so two spellings of one holder produce two roots and two proofs over one capability                                                                                                                                                                                                              | the ZK mint derives the holder's canonical DID from the holder's key and refuses a holder it cannot derive, and the public inputs carry the derived value (RFC-0958's public-input shape)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| the wallet's agent registry                                                                         | `holder_did` rewritten from the index key                                                                                                                                                                                                                                                                                                                       | unchanged — the rewrite already derives from the wallet's own key                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| the mesh peer table                                                                                 | `peer_did` asserted by the operator                                                                                                                                                                                                                                                                                                                             | **out of scope by design** — a peer is a subject, not an identity to verify; the table keeps the permissive rule and reports the value as unverified                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| the lookup and query requests (`IDENTITY_RESOLVE`, `REPUTATION_ANCHOR_QUERY`, `WALLET_RESOLVE_DID`) | a DID string naming the **subject** of the lookup. The caller's own identity is established by the envelope's signature, and the handler never compares the string against it; `WALLET_RESOLVE_DID` already refuses any query that is not the node's own derived DID                                                                                            | **unchanged by this RFC, and exempt under RFC-0976 Rule G9** — a subject is not an actor. The lookup is by name because a lookup is what a name is for: the subject is resolved against the **stored** key, and the answer is derived from the registry, not from the request                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| the revocation request (`IDENTITY_REVOKE`)                                                          | a DID string naming the identity to revoke, and **no check at all that the caller holds it**: the handler parses the DID, the coordinator submits the hash, and the registry revokes the hash — no caller identity reaches either call, so any envelope that passes the dispatcher can revoke any DID                                                           | the request carries the revoking party's key and a key-holder proof; the boundary derives the identity and refuses a revocation whose target is not that identity (Rule P3). **This is a live defect today, not a design choice**: the gate's tuple-struct support surfaced it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| the settlement envelope (`SettlementEnvelope::holder_did`)                                          | a stored `holder_did: String` that **nothing binds**: the envelope carries no signature field, and its settlement hash excludes `holder_did`, so the field is an unbound asserted string on a record the tree reads                                                                                                                                             | the holder is written from the derived identity, and the envelope's hash **binds** it, so a record that names a holder it cannot derive is detectable rather than merely present                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| the vault record's `owner_did`                                                                      | `OwnerDid` (a `String` alias) in the vault's composite primary key `(chain_id, owner_did, asset_id)` and in the derived `vault_id`; only its canonical **spelling** is checked, never its derivation                                                                                                                                                            | the vault's owner is the wallet that holds the key; the owner is derived from that key at the boundary, and the primary key is written from the derived value. The vault's owner is a **subject** of the record and the actor that created it, so RFC-0976 Rule G1 applies to it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| the specialized node record's `holder_did`                                                          | `Option<HolderDid>` on the record, set post-bind; the bind path writes it from the node's own registration                                                                                                                                                                                                                                                      | unchanged — the rewrite already derives from the node's own key, and the field is `None` until the bind that produces it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

### Lifecycle Requirements

No stateful actors are introduced by this document: the derived identity is a value, the
proof is a value, and the marker is a record. The **artifact** is stateful — its
migration state and its unverified set — and that state is governed by RFC-0873 §Data
Migration
Mechanism, which this document does not change.

| From          | To                | Trigger                            | Deterministic? | Side effects                                                           | Signing required |
| ------------- | ----------------- | ---------------------------------- | -------------- | ---------------------------------------------------------------------- | ---------------- |
| pre-migration | migrated          | the artifact's migration runs      | Yes            | identities are rewritten; the mapping is recorded                      | no               |
| migrated      | migrated          | a later open                       | Yes            | the unverified set is re-reported                                      | no               |
| migrated      | migrated (marked) | a record's identity stops deriving | Yes            | the record is marked; the balance is excluded from verified aggregates | no               |

**There is nothing to migrate today.** The tree is pre-production: there is no stored
DID and no artifact holding an identity, so the migration lands with the first data
that needs it, and its classification is decided now so that the first data is handled
by a rule rather than by an improvisation.

### Determinism Requirements

Every operation this document specifies is a pure function of its inputs: the write path
and the drain path take an already-derived identity and write its canonical DID, and
the revocation check is a comparison against a derived value. No operation reads a
clock, a random source, or an environment variable. The proof's validity is bound to
its context rather than to a timestamp, so a verifier's decision does not depend on the
time source — the one thing that makes a proof a deterministic input to a
consensus-adjacent path.

### RFC-0008 Execution Class Mapping

| Operation                        | Execution class | Notes                                                      |
| -------------------------------- | --------------- | ---------------------------------------------------------- |
| Request identity resolution      | A               | deterministic, derivation plus one comparison              |
| Possession verification          | A               | deterministic, one signature check                         |
| Ledger write and drain           | A               | deterministic, a keyed write and a keyed read-modify-write |
| Unverified-record classification | A               | deterministic, a comparison against a derived value        |
| The gate                         | B               | a scan of the tree, run in CI; it touches no state         |

Every operation in this table is deterministic and touches no consensus state, so no
operation is consensus-critical: the classification follows RFC-0008's rule that a
non-consensus-critical operation is Class A or B, and the gate is Class B because it
reads the tree.

### Error Handling

| Condition                                                         | Surface                                    | Behaviour                                                                                                                                                                                                                                       |
| ----------------------------------------------------------------- | ------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A request asserts an identity that disagrees with the derived one | `IdentityError::AssertedIdentityDisagrees` | refused; the diagnostic names both values; the asserted value is never stored                                                                                                                                                                   |
| A request carries no key                                          | `IdentityError::NoKeySupplied`             | refused                                                                                                                                                                                                                                         |
| A proof does not verify                                           | `IdentityError::ProofInvalid`              | refused; the diagnostic does not distinguish "wrong key" from "wrong context" (the two are the same failure to the verifier)                                                                                                                    |
| A proof verifies in another context                               | `IdentityError::ProofInvalid`              | refused — the body is recomputed, so a context mismatch is a verification failure                                                                                                                                                               |
| A stored identity cannot be derived                               | the artifact's marker set                  | the record is kept and marked; the operator is told; the balance is excluded from verified aggregates                                                                                                                                           |
| A proof fails to verify on the ledger path                        | `SpendLedgerError::ProofInvalid`           | refused, and the diagnostic **names the proof failure**. It MUST NOT be reported as an unknown holder: the two are different failures, and a mapping that turns every storage error into "unknown holder" hides the attack behind a lookup miss |
| An asserted identity string in a protocol schema                  | the gate                                   | the build fails                                                                                                                                                                                                                                 |

A generic "does not match" is the failure mode this family exists to remove, so every
diagnostic names the two values it compared.

## Performance Targets

| Metric                      | Target  | Rationale                                                                                                             |
| --------------------------- | ------- | --------------------------------------------------------------------------------------------------------------------- |
| Identity derivation         | ≤ 2 µs  | one BLAKE3 hash plus one base58btc encode — the derivation RFC-0873 §A1 already specifies, unchanged by this document |
| Possession verification     | ≤ 50 µs | one Ed25519 verification, on the request path — the proof is a **precondition**, so this is on the hot path           |
| Request identity resolution | ≤ 1 µs  | derivation plus one string comparison                                                                                 |
| Ledger write and drain      | ≤ 1 ms  | one keyed write, and a keyed read-modify-write under the ledger's own lock                                            |

The possession check adds **one signature verification** to the request path, which is
the price of the precondition in Rule P1 — a derived identity is free, an authenticated
one is not.

No hot path gains more than one hash. The **wire shape** of the existing payloads is
unchanged in the sense that matters: the request's new fields travel under the same
**message type**, because the tree has no fleet to be compatible with and the old shape
is deleted with the change (§Compatibility).

## Implicit Assumptions Audit

| Assumption                                                                                                                                                                                    | Where Relied Upon                | Blast Radius if False                                                                                                                                             | Mitigation / Status                                                                                                                                                                                                                                                                                       |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Operator trust** — the adjudicator resolves an unverified record honestly                                                                                                                   | RFC-0976 B4, Rule G7             | a holder's balance is written off that it was owed                                                                                                                | **accepted risk** — the adjudication record is audited, and the operator is the same trust domain as every other operator action in the tree; closure deadline: the audit trail ships with the adjudication mission                                                                                       |
| **Identity stability** — a holder's key is stable, so the identity derived from it is stable                                                                                                  | RFC-0976 B1, Rule G1             | a key rotation changes the identity, and every artifact keyed by the old identity needs the RFC-0873 migration                                                    | the tree's rotation events already name a successor; the derivation follows the key, so the rotation path is the one place the identity legitimately moves                                                                                                                                                |
| **Deployment safety** — there is no fleet to be compatible with                                                                                                                               | the mint and paid-query payloads | a mixed-version network has nodes that cannot derive, and nodes that can                                                                                          | **not assumed** — the tree is pre-production: there is no deployment, no testnet, no generated DID and no stored DID, so there is no mixed-version network to survive. The payloads break cleanly, and the guidance for the deployment scenario is written down in §Compatibility rather than implemented |
| **Time source** — no operation depends on wall-clock time                                                                                                                                     | B3, the proof body               | a proof's validity would expire on a skewed clock, or never expire                                                                                                | **not assumed** — the proof binds its context, not a timestamp; the only timestamp in the design is the marker's observation time, which is informational                                                                                                                                                 |
| **Network partition** — the key travels with the request                                                                                                                                      | the mint and paid-query payloads | a partition strands the request, but no state is split by it                                                                                                      | **not assumed** — the protocols are request/response and hold no cross-partition state                                                                                                                                                                                                                    |
| **Configuration** — the gate's exemption list is kept honest                                                                                                                                  | RFC-0976 Rule G8                 | the gate passes because the exemptions grew, and the pattern returns                                                                                              | every exemption carries a reviewer and a date; an exemption without a reviewer is a finding                                                                                                                                                                                                               |
| **Platform trust** — no external platform is trusted with an identity                                                                                                                         | the whole design                 | n/a                                                                                                                                                               | **not assumed**                                                                                                                                                                                                                                                                                           |
| **Resource availability** — the derivation is a hash, not a lookup                                                                                                                            | B1                               | n/a                                                                                                                                                               | **not assumed**                                                                                                                                                                                                                                                                                           |
| The holder's key is 32 bytes (Ed25519)                                                                                                                                                        | RFC-0976 Rule G3                 | a holder on another curve has no identity form                                                                                                                    | **residual, stated** — the type refuses it and the RFC says so; a future curve is a new derivation, not a fallback                                                                                                                                                                                        |
| **Keys travel in requests where a hashed identifier was deliberate** — the canonical DID is a hash of the key, so publishing it publishes one thing, and publishing the key publishes another | the protocol payloads            | a holder's key is now visible wherever a request names its holder, which is a correlation and privacy change the tree made deliberately when it chose a hash form | **accepted risk** — the key is public by nature and the capability path already carries public keys; closure deadline: the phase that changes a payload states what it publishes and why                                                                                                                  |

## Security Considerations

- **Consensus attacks** — none. No operation in this RFC is consensus-critical; the
  derivation is a pure function and the proof is an input to a boundary's decision.
- **Economic exploits** — the exploit this family was written against is the _balance
  split_: one capability's allowance, filed under two spellings of its holder, becomes
  two rows, and two rows are two spendable balances — so the holder spends twice the
  cap. It is **not** "two budgets for one holder", which any second mint produces under
  any spelling or key; it is one allowance counted twice. RFC-0976 Rule G1 closes the door at the source
  (the holder column is written from a derived identity), RFC-0976 Rule G7 makes the residual
  visible rather than silent, and RFC-0873 Rule F9 keeps the migration from
  dual-writing. The quarantine that would _hide_ a balance is explicitly rejected: a
  doubt must not make a holder's money disappear.
- **Proof forgery** — a proof is an Ed25519 signature over a recomputed body that embeds
  the derived identity, the purpose and the context. Forgery requires the holder's key.
  The algorithm is a typed discriminator with a registry, so a future algorithm is
  registered and its verification is implemented — not a variant of the existing one.
- **Replay attacks** — a proof made for one context does not verify in another, because
  the body is recomputed over the context. A proof made for one purpose does not verify
  for another. A proof does not expire by clock, so it has no expiry race; it expires
  when its context does.
- **Determinism violations** — none; every operation is a pure function, and the proof's
  validity is bound to a context rather than to a clock.

### Decision 1 — RFC-0976 Rule G9 and Rule P3: a subject is not an actor, and a revocation names its actor

The gate's tuple-struct support (a `struct X(pub String)` has no field names, so the
scanner could not see it) surfaced a live asserted identity on the revocation request
— and, in checking whether it was a subject, a **live defect**: no caller identity
reaches the revoke path at all. The handler parses the DID, the write coordinator
submits the hash, and the registry revokes the hash, so any envelope the dispatcher
admits can revoke **any** DID.

1. **Who benefits from breaking it?** Anyone who wants an identity destroyed, or
   wants a _subject_ case to become an _actor_ case — a lookup request that grows a
   field the receiver treats as the caller's identity.
2. **What does it cost them?** The subject case costs nothing: a lookup is what a
   name is for, and the caller's identity is already established by the envelope's
   signature. The revocation case costs a key-holder proof on one request path.
3. **What do they gain if successful?** Without Rule P3: the destruction of an
   identity by a party that never held it. Without RFC-0976 Rule G9: a boundary that reads a
   subject as the actor and authorizes on the strength of a name.
4. **What is our defense, and what does it cost legitimate operation?** RFC-0976 Rule G9
   draws the line where the tree's own semantics draw it: the **actor** is the party
   that acts, and it is derived; a **subject** is the party that is talked about, and
   it is a name. Rule P3 makes the revocation carry the actor's key and refuses a
   target that is not the derived identity. The cost is one signature check on the
   revoke path, and one DID's worth of bytes on the request.
5. **What is the residual risk, and is it acceptable?** The rule draws a line that a
   future protocol can get wrong — a boundary that treats a subject as an actor is
   still possible, and RFC-0976 Rule G9's conditions (the caller's identity is derived, and
   the subject is never used as the actor) are obligations, not types. The residual
   is acceptable because the gate reports every subject field, so the boundary that
   carries one is visible in review even when the rule is satisfied. The tree has no
   other authority that may revoke an identity, so the revocation case has one
   legitimate caller and no ambiguity about who it is.

### Decision 2 — the mint request's requester, and the third-party-mint regression

Today the mint request carries no key and no signature: `MintRequest` holds a
`holder_did: String`, the handler checks its **shape** only, and the capability
token's "holder" signature is the **issuer's** — `CapabilityToken::mint` takes the
issuer as its signer, so the token's `holder_pub` is the issuer's key. There is no
holder-signed artifact anywhere on the mint path.

1. **Who benefits from breaking it?** An issuer that wants to mint for a holder it
   never heard from — which is exactly what the tree does today, and it is a
   legitimate pattern for a market maker, a relay, or an onboarding service.
2. **What does it cost them?** The holder's participation: a proof needs the
   holder's key, so the mint becomes a two-party protocol, or the requester must
   carry a pre-signed artifact made for the mint context.
3. **What do they gain if successful?** A capability minted for a holder who never
   proved anything — which is not an attack on the holder but an **absence of the
   possession proof this RFC is about**. The tree's current state is that absence.
4. **What is our defense, and what does it cost legitimate operation?** The key
   travels and the proof is verified (RFC-0976 Rule G1). The cost is the regression named
   above: **the holder can no longer be acted for**, because a third party cannot
   produce the holder's signature. This RFC does not pretend otherwise — the
   regression is recorded here, in the obligations table, and in §Future Work.
5. **What is the residual risk, and is it acceptable?** The residual is a
   **functional** one, not a security one: a legitimate third-party mint stops
   working, and the honest options are a delegation mechanism (a holder signs once
   and grants the issuer the right to mint) or a holder-initiated flow. Both are
   **out of this RFC's scope**, and this RFC's own §Future Work names the first.
   The security residual — a proof that proves nothing because the proof is
   optional — is closed by RFC-0976 Rule G1: possession is a **precondition**, not a call.

## Compatibility

**There is no compatibility burden, and this RFC states a clean break.** The tree is
**pre-production**: there is no deployment, no testnet, no generated DID, no stored
DID, and no artifact that holds an identity a deployment depends on. Nothing is owed a
compatibility guarantee, and this document specifies **no window, no dual-write
period, no dated retirement and no rollback analysis** — those are the right answers
to a deployment question, and answering it before the deployment exists buys nothing
and shapes the design around a problem the tree does not have. The house rule is
`docs/BLUEPRINT.md` §Compatibility ("Clean breaks").

- **The request's shape changes, and the old shape is deleted with it.** The mint
  request, the issue request and the paid-query payload carry the holder's key and
  the holder's proof. The mint request's and the issue request's asserted `holder_did`
  field survives **only as a non-authoritative echo** (RFC-0976 Rule G5): the receiver
  derives the identity from the key, refuses a value that does not name that key, and
  stores nothing asserted — the stored identity is always the derived one. The
  paid-query payload has no holder field to echo: its caller-supplied hint is replaced
  by the holder's key and proof. The payload kinds keep their ids: a payload kind
  identifies a **message type**, and the mint request is still the mint request. The
  tree's own precedent is the capability bundle's V2 envelope, which was introduced and
  whose V1 was deleted in the same effort.
- **The codec's constraint is still real, and it is why the shape is not extended.**
  The payloads are **borsh**, and borsh cannot extend a struct in place:
  `BorshDeserialize::try_from_slice` rejects a buffer it has not fully consumed
  ("Not all bytes read"), so a decoder given a payload with an extra field **fails
  the whole decode** rather than ignoring the new field, and a decoder given an old
  payload fails on the missing field (borsh has no default for a missing field). The
  lesson for the future is recorded below; today it only means that a shape change is
  a shape change.
- **The ledger refuses a holder it cannot derive, with no marking path.** RFC-0976 Rule G1
  holds on every path: the write API and the drain API both take an authenticated
  identity, and a request that carries no key is refused with
  `IdentityError::NoKeySupplied`. There is no window in which the ledger accepts a
  holder it was given and marks it — the marking path in RFC-0976 Rule G7 exists for a
  **stored row** whose identity cannot be derived, which is a migration question and
  not a write-path question.
- **The capability token** keeps its **wire shape** — the rename of `holder_pub` to
  `issuer_pub` is a source-level rename, and borsh serializes positionally, so the
  bytes do not move — but its **contents** do: the issuer derives the holder's DID
  from the request's key and binds it in the caveat chain, so the token's bytes change
  with the derivation, and the token's issuer envelope keeps the signature form (Rule
  G6).
- **The attestation** keeps its wire shape for the same reason.
- **The spend ledger's schema** does not change; the marker is a new table. RFC-0862's
  §No-DID-validation convention is amended to say that the holder column is written from
  a derived identity, and that an unverifiable row is marked rather than kept silently.
- **The stored artifacts** are migrated by the RFC-0873 mechanism, with the
  classification this RFC adds (B5): rewrite what derives, mark what does not. There
  is nothing to migrate today — the migration lands with the first data that needs it,
  and its classification is decided now so that the first data is handled by a rule and
  not by an improvisation.
- **The gate** fails the build for any new asserted identity field. The existing tree's
  asserted fields are the gate's first finding set, and each is either migrated by the
  missions or exempted with a reason.

### Forward-engineering guidance — what the production scenario will need

This is the part the pre-production period is for. It is **guidance, not an
obligation**: no phase below depends on it, and nothing in the tree implements it
yet. It is written down so that the deployment scenario is a solved problem when it
arrives, and so that the design does not preclude the answer.

1. **The rollout mechanism will be the payload kind.** A payload kind identifies a
   message type; under a fleet, a **shape change gets a new kind id** — the kind is
   the version — and the old kind is retired after the fleet moves. A node that does
   not implement a kind refuses it (the dispatcher fails closed on an unknown
   discriminator), so a new kind is refused cleanly by an old node, which is the
   property a rollout needs. The kinds allocated for the new shapes here
   (`WALLET_MINT_CAPABILITY` and `PAID_QUERY_VERIFY`) are the ids the tree will
   carry until the next shape change, and that change will allocate new ones.
2. **The dual-write hazard is real and is already named.** If a rollout ever carries
   two shapes at once, a holder can be written under two spellings — the one the old
   path produces and the one the new path derives — which RFC-0873 Rule F9 forbids.
   The tree's artifact already has the mechanism to catch it: the spend ledger's
   migration is guarded by the **row count**, so a row written under the old path
   changes the count and the two-spellings detection re-runs at the next open. A
   rollout that must tolerate two shapes will lean on that guard, and it will be
   stated in the RFC that introduces the window.
3. **A rollback is invisible to the wire.** The wire carries no version field, so a
   node rolled back to an older release understands the older shape again. When a
   fleet exists, the answer will be either a **minimum version rule** at the boundary
   or a **shape-version field** in the payload — and the second is the cheaper one to
   add later, because a field added later is additive on a codec that tolerates it
   only if the shape version sits where borsh can read it without breaking the rest
   of the payload. That is a question for the RFC that faces it, and it is not
   answered here.
4. **Nothing else in this document needs a window.** The derivation, the proof, the
   marker and the gate are all **clean-break** changes: they either hold or they do
   not, and a node that has not migrated simply refuses to serve the path it has not
   migrated.

## Future Work

- **The signature form's own retirement.** RFC-0976 Rule G6 keeps the signature form legal in
  envelopes, because a signed artifact cannot be re-signed and a historical envelope
  must stay verifiable. A future RFC can retire it for _new_ envelopes if a
  distinguishable spelling is introduced for the envelope's signer field — the same
  trade-off as the wire-format tag, and the same answer: it is only worth it if a
  boundary has to classify an envelope's spelling, which RFC-0976 Rule G6 says it does not.
- **A curve beyond Ed25519.** RFC-0976 Rule G3 makes a non-32-byte key have no identity. A
  future curve needs a new derivation and a new key type, and the handle's constructor
  becomes a registry rather than a function — the same shape the signature-algorithm
  registry already has.
- **The peer table's verification.** The peer table is a contact list here, and the
  verification a peer needs happens where the peer's **envelope** is verified: an
  envelope's `from_did` is the signature form, which carries the key, so the peer's
  canonical DID is derivable from the envelope alone. A future change that makes the
  peer table itself an identity boundary would need the peer's key to arrive with the
  table entry — at which point the table is a boundary like any other.
- **The wire-format tag, revisited.** This document closes RFC-0873 FW-1 as not needed,
  because derivation removes the need to classify a spelling. That closure holds
  **while every boundary that must classify holds the key**. If a boundary ever needs
  to classify a spelling from the bytes alone — a boundary that receives a DID and
  never a key, and must nevertheless decide whether to record it — the tag is the
  answer, and the closure is revisited then. The closure is a statement about the
  design's shape, not a permanent bar on the tag.
- **Acting for a holder.** RFC-0976 Rule G1's possession precondition means a third party can
  no longer mint a capability for a holder it cannot prove anything about — the
  regression named in §Adversary Analysis, Decision 2. The fix is a **delegation**: the
  holder signs once and grants a named issuer the right to mint, and the mint carries
  the delegation instead of the holder's live signature. That is a capability design
  of its own, and it belongs in its own RFC; this document names the gap rather than
  filling it.
- **A version field on the wire.** The wire carries no version field today, and the
  payload kind is the version. When a fleet exists, a rollback is invisible to the
  wire, and the answer will be either a minimum version rule at the boundary or a
  shape-version field in the payload. The guidance is written down in §Compatibility;
  the implementation belongs to the RFC that faces the deployment.
- **Splitting this RFC in two.** The devil's advocate's case is that this document
  bundles two things of very different price: the **type discipline and the gate**,
  which are cheap and stop the pattern from returning, and the **key-travel design**,
  which changes every identity-carrying protocol and is the expensive half. The phase
  order already lands the cheap half first — the gate ships before the migrations —
  so the tree gets the part that protects it before the part that costs it. Whether
  the two halves become two RFCs is a **maintainer's call at Accept**, and this round
  does not take it unilaterally; what is recorded here is that the split is defensible
  and that the bundle's price is real.

## Rationale

The tree did not get this wrong because nobody thought about it. It got this wrong
because the **type** of the thing that was passed around was a string, and a string
carries no obligation. A protocol field typed `holder_did: String` says "a DID, please",
and every receiver inherited the question of whether the value could be checked.

The fix is not a better check at each receiver — a check that cannot distinguish two
forms is not a check — and it is not a new spelling — a new spelling is a new migration,
and the last three migrations in this family were caused by spellings. The fix is to
change what travels: the key travels, and the identity is derived where it can be
verified. That makes the unverifiable state unrepresentable rather than merely
discouraged, and the gate makes it unrepeatable rather than merely discouraged once
more.

**The proof is not the contribution; the type discipline and the gate are.** Strip the
proof and this document is a type discipline plus a lint — and that pair is what stops
the pattern from coming back. Strip the type discipline and it is a proof, which is a
good way to check possession and a poor way to keep a string from being an identity.
The devil's advocate's sharpest structural observation is that "a derived identity" and
"a signed assertion over the key" are not meaningfully different designs; they are the
same idea reached from two directions, and the difference is that one of them cannot
be constructed from a string. The proof buys the **context** — a proof is bound to the
request it authorizes — and the type buys the **unrepresentability**. Neither is
load-bearing alone, and the RFC names both because the tree needs both.

## Test Vectors

### TV-0975-1 — an asserted identity that disagrees is refused

A request whose asserted `holder_did` differs from the DID derived from the supplied key
is refused, and the asserted value is never stored. The refusal is **by key**: the
canonical form and the signature form are accepted for the same key, and any other
value — a legacy hex spelling, a scoped DID, a string that is not a DID — is refused.

### TV-0975-2 — the paid-query payload derives the ledger's holder

A payload carrying the holder's key writes a ledger row whose `holder_did` equals the
DID derived from that key, and the row's balance is spendable by a presentation of the
same capability.

The second half of this vector **cannot be claimed until the drain path exists**. Today
the paid-query handler that takes a holder is `handle_with_holder`, it takes the holder
as an out-of-band hint rather than from the payload, and it has **no production
caller** — the live path that seeds a balance is the mint-time `ledger.seed`. A vector
that asserts a property of a path nobody calls asserts nothing, so the phase that
changes the payload **wires the drain** before this vector is claimed.

## Alternatives Considered

The alternatives that bear on **this** document — the protocols, the artifacts and the
migrations — are here. The alternatives that bear on the **type** are RFC-0976's
§Alternatives Considered, and the wire-format tag is closed there.

| Approach                                                                                                               | Pros                                                                                                                                                                                                                | Cons                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Keep asserting, and accept the residual**                                                                            | no protocol change, no migration                                                                                                                                                                                    | the residual is a balance split — money. **Rejected**                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| **Re-key the spend ledger by the capability id** (`macaroon_id`), keeping the holder DID as a label                    | the split disappears with **no** protocol change, no key in any request, no proof and no migration of stored identities: the ledger's key stops being an identity and becomes the capability the balance belongs to | the holder's balance is no longer keyed by an identity at all, so "whose balance is this" becomes a lookup rather than a key — which changes what a drain can prove and what a future multi-holder capability means. **Recorded as a serious competing design, not dismissed**: the devil's advocate's central objection is that the ledger does not have to be keyed by an identity at all, and this document's headline threat model is only honest if the ledger phase **evaluates** this option before migrating it |
| **Make the capability token holder-signed** (`holder_pub` holds the holder's key, `holder_sig` the holder's signature) | the token becomes a possession-bearing artifact in its own right: a later verifier can check the holder's possession from the token, and the separate key-holder proof becomes partly redundant                     | the token's wire contents change for every stored token, the holder must sign at mint (the third-party-mint regression of §Adversary Analysis, Decision 2 again), and the token stops being an issuer artifact and becomes a two-party one. **Rejected in favour of the rename**: the issuer binds the holder's derived DID in the caveat chain, the proof is verified at the boundary where the key travels, and the token's bytes move without a second signature in the artifact                                     |
| **Assert the identity and make the assertion authoritative**                                                           | one field, one comparison, no proof                                                                                                                                                                                 | a signed assertion over a key is a proof with more ceremony, and the RFC's own observation is that "a derived identity" and "a signed assertion" are the same idea reached from two directions. **Rejected**                                                                                                                                                                                                                                                                                                            |

## Implementation Phases

Each phase below **is** a claimable mission — a mission is created when its RFC is
Accepted (BLUEPRINT §Mission Lifecycle), and this RFC is Accepted. The phase identifiers
(`0975a` and onward) name the phases the missions take. They are referenced from
RFC-0976's gate baseline, which records the sites these phases migrate.

| Phase   | Mission                                                                  | State   |
| ------- | ------------------------------------------------------------------------ | ------- |
| `0975a` | `missions/claimed/0975a-mint-request-carries-the-holder-key.md`          | Claimed |
| `0975b` | `missions/claimed/0975b-paid-query-payload-derives-the-ledger-holder.md` | Claimed |
| `0975c` | `missions/claimed/0975c-revocation-request-names-its-actor.md`           | Claimed |
| `0975d` | `missions/claimed/0975d-settlement-envelope-binds-its-holder.md`         | Claimed |
| `0975e` | `missions/claimed/0975e-artifacts-take-the-key.md`                       | Claimed |
| `0975f` | `missions/claimed/0975f-rfc-amendments.md`                               | Claimed |

**RFC-0976's phases come first**: the derived identity, the proof and the gate land
before the protocols that use them, so the gate is green and the type exists before the
first payload changes.

### Phase 1 — the protocols

Phase `0975a`: the mint request carries the holder's key and proof; the wallet derives
the identity; the asserted field becomes an echo. Acceptance: TV-0975-1.

Phase `0975b`: the paid-query payload carries the holder's key and proof, closing
RFC-0873 FW-4; the ledger's holder column is written from the derived identity, and the
**drain** is wired and takes the same identity. **The phase evaluates the
re-key-by-capability-id alternative first** (§Alternatives Considered): if the balance's
key is the capability rather than the identity, the split cannot happen and the
migration is not needed. Acceptance: TV-0975-2.

Phase `0975c`: the revocation request carries the revoking party's key and proof, and
the boundary refuses a revocation whose target is not the derived identity (Rule P3) —
the live defect the gate surfaced.

Phase `0975d`: the settlement envelope's holder is written from the derived identity and
**bound in the settlement hash**, so a record that names a holder it cannot derive is
detectable. The envelope carries no signature today and its hash excludes the holder, so
nothing binds it.

### Phase 2 — the artifacts

Phase `0975e`: the registries' write paths take the key; the unverified marker is
persisted and reported; the ledger's convention is amended. Acceptance: RFC-0976's
TV-0976-5.

**The phase lands with the first data that needs it.** There is no stored DID and no
artifact holding an identity today, so the marker has nothing to mark and the migration
has nothing to migrate: the mechanism is implemented and inert, and the classification it
applies is decided now so that the first data is handled by a rule rather than by an
improvisation. The phase is claimed when there is a reason to claim it.

### Phase 3 — the amendments

Phase `0975f`: the amendments this document implies, applied as in-place amendments to
RFC-0873, RFC-0862 and RFC-0957, in the replacement text this document states once, in
§Status.

## Key Files to Modify

| File                                                              | Change                                                                                   |
| ----------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `crates/octo-wallet-node/src/handlers/mint.rs`                    | the mint request carries the holder's key and proof; the token's holder field is renamed |
| `crates/octo-wallet-node/src/handlers/paid_query.rs`              | the payload carries the holder's key and proof; the drain is wired                       |
| `crates/octo-wallet-node/src/handlers/resolve.rs`                 | the wallet resolve request stays a subject request (RFC-0976 Rule G9)                    |
| `crates/octo-identity-resolver-node/src/handlers/registration.rs` | the revocation request carries the revoking party's key and proof                        |
| `crates/octo-capability-issuer-node/src/handlers/issue.rs`        | the issue request carries the holder's key and proof                                     |
| `crates/octo-cap-macaroon/src/token.rs`                           | `holder_pub` and `holder_sig` become `issuer_pub` and `issuer_sig`                       |
| `crates/octo-cap-zk/src/lib.rs`                                   | the public inputs carry the derived value                                                |
| `crates/quota-router-storage/src/stoolap_spend_ledger.rs`         | the write and drain APIs take an identity                                                |
| `crates/quota-router-storage/src/ask.rs`                          | the settlement envelope's holder is derived and bound in the hash                        |
| `crates/octo-vault/src/lib.rs`                                    | the vault's owner is derived at the boundary                                             |
| `crates/octo-network/src/specialized/node_record.rs`              | the node record's holder is the derived value                                            |
| `crates/octo-ident/src/registry.rs`                               | the registry's write path takes the key                                                  |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-27 | Initial draft. Defines the derived identity, the key-holder proof, the canonical body, the unverified marker and the gate; amends RFC-0873 §A1.1, Rule F5, Rule F8 and FW-4; amends RFC-0862's convention; closes RFC-0873 FW-1 as not needed, on the grounds that derivation removes the need to classify a spelling at all.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.2     | 2026-11-27 | **Adversarial review round 1 applied (four lenses).** The proof body is **DCS, not JSON** — RFC-0126 §JSON Allowed Contexts forbids JSON in cryptographic proofs, and the substrate's canonicalizer for signed bytes is the DCS primitive the signable-prefix module already calls by path. Possession is now a **precondition**: the derived identity and the authenticated identity are separate types, and a boundary that stores an identity MUST verify the proof (a public key is public, so a derived identity alone names anyone). The proof's algorithm is the substrate's **existing** typed discriminator and registry, not a second one. The echo's disagreement test is **by key**, so a holder whose capability was minted under the signature spelling is not refused. The amendment set is stated **once**, with replacement text, and it now includes RFC-0957's mint request and RFC-0873's migration mechanism. The signer trait's `did()` is amended to `Option<WireDid>`. The obligations table gains the capability token, the ledger's write API and the ZK public inputs. The gate's input-type suffixes gain `Inputs`, which is what finds the ZK path.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3     | 2026-11-27 | **Adversarial review round 2 applied (two lenses: protocols and window; devil's advocate).** The compatibility plan is **corrected against the codec**: borsh cannot extend a struct in place, so the window is a **new payload kind** (`WALLET_MINT_CAPABILITY_V2`, `PAID_QUERY_VERIFY_V2`), not an additive field, and the old kinds retire **no later than 2027-03-01** — a named date and an acceptance criterion, with the per-boundary behaviour of the window stated in a table. Two new rules: **Rule G9**, a subject is not an actor (the lookup and query requests are exempt, and the rule says why), and **Rule G10**, a revocation names its actor — the gate's new tuple-struct support surfaced a **live defect**: no caller identity reaches the revoke path, so any admitted envelope can revoke any DID. Rule G8 gains the baseline's **append-restriction** (a new entry needs an amnesty record; a stale entry fails the build) and the gate's scope is derived from the workspace manifest. The obligations table gains the lookup and query requests, the revocation request, the settlement envelope, the vault's `owner_did` and the specialized node record's `holder_did`; the capability token's `holder_pub`/`holder_sig` are renamed to `issuer_pub`/`issuer_sig` with the consequence stated; the mint request's **requester** is named, and the third-party-mint regression it causes is recorded as an open item. The **ledger re-key-by-capability-id** alternative is recorded as a serious competing design that the ledger phase must evaluate, and the devil's advocate's four alternatives are answered in §Adversary Analysis, Decisions 7 and 8. Two exemption reasons that were **factually false** are corrected against the code. |
| 0.4     | 2026-11-27 | **The compatibility window is withdrawn — the tree is pre-production.** There is no deployment, no testnet, no generated DID and no stored DID, so nothing is owed a compatibility guarantee. v0.3 had specified a one-release window with a dated retirement, a dual-write risk, a per-boundary relaxation table and a rollback analysis — the right answers to a deployment question, asked before the deployment exists. §Compatibility is rewritten as a **clean break**: the request's shape changes and the old shape is deleted with it, the payload kinds keep their ids (a kind identifies a message type), Rule G1 holds on every path with no marking path on the write side, and the `0975i` window-retirement phase is deleted. What replaces the window is **forward-engineering guidance** — the rollout mechanism (a new kind id, the kind being the version), the dual-write hazard and the row-count guard that catches it, and the rollback question a version field would answer — written down so the deployment scenario is solved when it arrives, and implemented by the RFC that faces it. The artifact phase is conditioned on the first data that needs it. The house rule is `docs/BLUEPRINT.md` §Compatibility ("Clean breaks") and `CLAUDE.md` §The Tree Is Pre-Production — No Backwards Compatibility.                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.5     | 2026-11-27 | **Split in two, and the protocol half is what remains here.** The devil's advocate's second-round case — that the type discipline and the gate are cheap and protective while the key travel is expensive and blast-heavy — is **taken**, and this document is now the protocol half alone. The substrate half — the derived identity, the authenticated identity, the key-holder proof, the canonical body, the unverified marker and the gate — is **RFC-0976**, which this document requires, and it is the half that lands first. The rules are redistributed: RFC-0976 owns G1 to G9 (the identity substrate's rules, including the by-key echo test and the gate's append-restriction), and this document owns P1 (the key travels), P2 (an asserted value travels only as a non-authoritative echo) and P3 (a revocation names its actor). The amendment set is redistributed with them: RFC-0976 amends RFC-0873 §A1.1 and its non-32-byte-key audit row, and this document keeps Rule F5, Rule F8, §Data Migration Mechanism item 5, RFC-0862's convention and RFC-0957's mint request. The test vectors are redistributed: TV-0975-1 and -2 stay here, and the substrate's seven become TV-0976-1 to -7. The phases are renumbered `0975a` to `0975f`, and RFC-0976's are `0976a` to `0976c`. Nothing in the design changed in this revision — the split moved text between two documents and took the maintainer's decision that the bundle was too big.                                                                                                                                                                                                                                                                                                          |
| 0.6     | 2026-11-28 | **Promoted to Accepted.** Two rounds of adversarial review completed and recorded in `docs/review/`: round 1 (three lenses) and round 2 (two lenses). Round 2's most consequential finding was that this document had specified a compatibility window for a fleet that does not exist — the tree is pre-production — so the window was withdrawn and the change became a clean break; its second finding was a live defect the gate could not see, because the gate read named fields only and the revocation request is a tuple struct. The devil's advocate's case produced the split: the substrate half is **RFC-0976**, which this document requires, and the ledger's re-key-by-capability-id is recorded as a serious competing design the ledger phase must evaluate. Promoted on the maintainer's instruction; **one** maintainer approval is recorded here, and the second approval the house process asks for is outstanding and is to be recorded by the organisation account. Status header updated; file moved via `git mv` to `rfcs/accepted/networking/`. The six phases became missions `0975a` to `0975f`, all claimed, and the phase table above names them.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.7     | 2026-11-28 | **Amended in place while Accepted.** The compatibility section's first bullet is amended: it said the requests' asserted `holder_did` field is "gone — not deprecated, not echoed, not retained", which contradicted this document's own obligations table, its own implementation phases and the replacement text this document states for RFC-0957 §Mint, all three of which make the asserted field a **non-authoritative echo** (RFC-0976 Rule G5). A document that contradicts itself cannot be an oracle, and the contradiction is resolved in favour of the three statements that carry the rule's own citation. The bullet's substance — a clean break, no window, no dual-write period, no dated retirement, the payload kinds keeping their ids and the V2 precedent — is unchanged, and so is every other bullet. The amendment set is stated once, in §Status, with the replacement text.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

## Related RFCs

- RFC-0976 (Networking): The Derived Identity — the substrate half this document requires
- RFC-0873 (Networking): DID String Forms and Migration — the two forms and the
  canonical derivation, and the rules this document amends
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the discrimination
  mechanism this document does not need
- RFC-0957 (Economics): Payment Caveat — the mint request this document changes
- RFC-0958 (Proof Systems): ZK Capability Subclass — the public inputs this document
  changes
