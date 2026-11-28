# RFC-0975 (Networking): The Identity Is Derived — Key Holders Carry Keys, Boundaries Derive

> **Status:** Draft. The specification is complete; the implementation lands with the missions named in §Implementation Phases. The RFC is written at Draft because **the design** is what this round has to settle: RFC-0873 states the requirement and defers the mechanism, and the deferral has now cost two artifacts a stored identity that nobody can verify.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

Draft (v0.4). **The amendment set is stated once, in the table below**, and every
amendment carries its replacement text — the house convention RFC-0874 set for itself
when it amended RFC-0873.

| amended document                                              | what is amended                                                             | the replacement                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0873 §A1.1                                                | the fallback DID for a key that is not 32 bytes wide                        | _A key that is not 32 bytes wide has no canonical DID, and none is fabricated. A signer whose key is another width reports **no identity**, and the caller treats the value as unverified (Rule F8)._ The `CapabilitySigner::did()` contract is amended with it — see §Data Structures.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0873 Rule F5                                              | the deferral of the paid-query path's holder derivation                     | _A consumer that needs a public key obtains it from the signer or key holder that owns it… A spend-ledger row's holder DID is the canonical DID **derived from the holder's key**, and the holder's key is carried by the paid-query payload and proven by a key-holder proof (RFC-0975 Rule G1)._ The deferral sentence is **removed**: RFC-0975 defines it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0873 Rule F8                                              | the case a boundary cannot distinguish                                      | _…in that case the parser MUST accept it and MUST report a shape-agnostic mismatch. A boundary that cannot distinguish the accepted value from another form MUST obtain the identity form from the key holder (Rule F5) instead: it receives the key, derives the DID, and verifies the holder's proof of possession (RFC-0975 Rule G1)._ The rule's _instruction_ is unchanged; what changes is that the mechanism now exists.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0873 §Future Work FW-4                                    | the deferral itself                                                         | **Closed** by this document.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0873 §Future Work FW-1                                    | the wire-format tag                                                         | **Closed as not needed** by this document — see §Alternatives Considered.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0873 §Data Migration Mechanism, item 5                    | a row the migration cannot canonicalize                                     | _…a row it cannot canonicalize is **marked** and the migration continues: the record is kept, marked unverified, excluded from verified aggregates, and reported (RFC-0975 Rule G7). The migration aborts as a whole only on a row it cannot **read**._ The abort-on-any-row rule is what this document replaces, because a doubt about one row must not strand every other row's migration.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0873 §Implicit Assumptions Audit, the non-32-byte-key row | the residual for a key of another width                                     | The residual is **stated, not closed**: an identity in this substrate is an Ed25519 key, and a record whose key is another width keeps its existing spelling and is marked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0862 §No-DID-validation convention                        | the spend ledger's holder column, and the migration's abort-on-any-row rule | _The holder DID is **derived** from the holder's key, which the paid-query payload carries, and the holder's proof of possession is verified before the row is written. The write path **refuses** a holder it cannot derive. The marking of Rule G7 applies to a **stored row** the migration cannot canonicalize, not to a row the write path was asked to file: a doubt about a stored row's spelling must not cost a holder a balance, and a doubt about a request is a request that is refused._ The **abort-as-a-whole** rule (RFC-0862 v2.0.14, and TV-0862-14c/-14d with it) is **replaced** by the replacement text this document states once, in the RFC-0873 §Data Migration Mechanism row above: a row the migration cannot canonicalize is **marked** and the migration continues, and the migration aborts as a whole only on a row it cannot **read**. A doubt about one row's spelling must not strand every other row's migration, and it must not cost a holder a balance |
| RFC-0957 §Mint                                                | the mint request's holder                                                   | The mint request carries the holder's public key and a key-holder proof; the issuer derives the holder's canonical DID from the key. The request's `holder_did` becomes a non-authoritative echo (RFC-0975 Rule G5).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

**No other RFC is amended.** RFC-0874 is **not** amended: it governs how the DID forms
are _discriminated_, and this document changes what a boundary is _given_, not what it
can read. RFC-0009 is **not** amended: this document uses the algorithm registry
RFC-0009 already defines, and does not change it.

Where this document and RFC-0873 differ, this document governs **the derivation of an
identity** and RFC-0873 governs everything else about identity forms.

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

This RFC closes that gap structurally, in three parts. **First**, it defines the
**derived identity**: a `DerivedIdentity` that pairs a holder's 32-byte public key with
the DID _computed_ from it, so that the two can never disagree — the constructor takes a
key and nothing else, and the DID is derived, never asserted. It then pairs that with
the **authenticated identity**: the derived identity plus the holder's verified proof of
possession, because a public key is public, and a derived identity says only that a DID
is the canonical DID of a key — not that the presenter holds it. **Second**, it defines the
**key-holder proof**: the holder's signature over a domain-separated body that binds the
derived identity to the protocol context it is being used in, so a proof is neither
transferable nor replayable into another context. **Third**, it makes the mistake
**unrepeatable**: a gate fails the build when a protocol schema carries an asserted
identity string, with an explicit, reviewed exemption list for the two cases the RFCs
permit — an envelope's signature-form signer field, which is a signed artifact and
cannot be re-signed, and a DID carried as a **subject** (the target of a lookup), which
is not an assertion of the caller's identity.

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

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — the
  identity form, Rules F1–F11, and the migration mechanism this document reuses
- RFC-0874 (Networking): The DID Forms Are Told Apart by Shape — the discrimination of
  the DID forms, which this document does not change
- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical derivation
  (A1 of RFC-0873 delegates to it)
- RFC-0126 (Numeric): Deterministic Serialization — **Part 3 (DCS)**, the substrate's
  canonical encoding for signed bytes. RFC-0126 §JSON Allowed Contexts forbids JSON in
  cryptographic proofs, so the proof body is DCS and not JSON. This document uses the
  existing DCS primitives and introduces no new encoding.
- RFC-0957 (Economics): Capability Token Format — **the mint request this document
  amends** (see the amendment table in §Status). It is required, not optional: the mint
  request is the first protocol this document changes.
- RFC-0009 (Process): Identity Evolution — **the algorithm registry and the typed
  discriminator this document uses** for the proof's algorithm, and the model of one
  identity under several algorithms that Rule G3 must not regress.

**Optional:**

- RFC-0875 (Networking): The Node Envelope Path Runs the Dispatcher Check Set — the
  envelope's signer fields, which Rule G6 leaves alone
- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — the
  recipient rule, which is a _routing_ rule and not an identity assertion
- RFC-0862 (Networking): Writer Election Bootstrap — the spend ledger's holder column
- RFC-0968 (Economics): Reputation Registry — the one subsystem whose subject is a
  reputation identifier, not an identity
- RFC-0958 (Proof Systems): ZK Capability Subclass — the public inputs that carry a
  holder DID into a signed proof, which Rule G1 reaches

> Dependency validation: the graph is acyclic (RFC-0010 ← RFC-0873 ← RFC-0874, and
> RFC-0975 above all of them). No 2-cycle sibling is declared, so the §Dependency
> Validation Rules' 2-cycle atomic-promotion gate does not apply.

## Design Goals

| Goal | Target | Metric                                                                                                                                                         |
| ---- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | 0      | protocol schema fields that carry an **asserted** identity string for an actor whose key the protocol verifies — the gate's finding count, exemptions excluded |
| G2   | 0      | stored identities that no key can re-derive — the count of rows marked unverified in every DID-bearing artifact                                                |
| G3   | 1      | identity form a boundary must store: the canonical DID, derived from a key at every write                                                                      |
| G4   | 0      | identities derived from a DID string — the count of call sites that build an identity from a string rather than from a key                                     |
| G5   | ≤ 1 µs | identity derivation — one BLAKE3 hash plus one base58btc encode, unchanged from RFC-0873's target                                                              |
| G6   | 0      | balances or allowances that a spelling split can separate — the property RFC-0873 Rule F9 states, and the one this RFC makes structural                        |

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

### Why not a wire-format tag

RFC-0873 FW-1 proposes a tag that would make the canonical and signature forms
distinguishable from the bytes, and this document closes FW-1 as **not needed** — see
§Alternatives Considered. A tag is the right answer to the question "how does a reader
tell the forms apart?", and derivation makes the question go away: a boundary that has
to classify a spelling is a boundary that was given the wrong thing. Adding a tag to the
canonical form would change every stored DID in the tree and re-open the two-spellings
hazard RFC-0873 exists to close.

## Roles and Authorities

### Roles

| Role            | Identifier                          | Base capabilities                                                                                                                  | Who can assume it                                 | Who can revoke it                                       |
| --------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------- |
| Key Holder      | the holder's 32-byte public key     | signs a key-holder proof for one purpose and context; names itself by the DID derived from that key                                | any holder of an Ed25519 key                      | the holder, by rotating the key                         |
| Asserting Party | the request's sender                | supplies the public key it wants the identity derived from; supplies a proof when the context requires one                         | any protocol caller                               | n/a — the role ends with the request                    |
| Boundary        | the receiving component             | derives the identity from the supplied key; verifies a proof; refuses a disagreement between an asserted value and the derived one | any component that stores or compares an identity | the artifact's owner, by changing the artifact's schema |
| Artifact Owner  | the component that owns an artifact | decides the migration state of the artifact; decides the deprecation window for each retired spelling                              | the component that owns the artifact              | the platform maintainers                                |
| Adjudicator     | the operator                        | resolves a stored identity that no key can re-derive: re-derives it with the key, refunds it, or writes it off                     | the platform operator                             | the platform maintainers                                |

### Authorities

| Action                                       | Granting role  | Scope      | Expiry                                              | Audit trail                                     |
| -------------------------------------------- | -------------- | ---------- | --------------------------------------------------- | ----------------------------------------------- |
| Deriving an identity from a key              | Boundary       | read/write | none — a pure function                              | none — deterministic                            |
| Accepting a key-holder proof                 | Boundary       | read       | bound to the proof's context, never to a wall clock | the artifact's own record of the accepted proof |
| Refusing an asserted value that disagrees    | Boundary       | read/write | none                                                | the refusal's diagnostic names both values      |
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

| Role            | Identifier                      | Authority Scope | Lifecycle                                                        | Source/Ref                         |
| --------------- | ------------------------------- | --------------- | ---------------------------------------------------------------- | ---------------------------------- |
| Key Holder      | 32-byte public key              | none            | key rotation replaces the key, and with it the identity          | §Data Structures                   |
| Asserting Party | the request's sender            | none            | stateless — one request                                          | §Protocol Obligations              |
| Boundary        | the receiving component         | read/write      | stateless — a validation function, justified by §Data Structures | §Data Structures                   |
| Artifact Owner  | the artifact's owning component | admin           | stateless — the migration state is the artifact's version        | RFC-0873 §Data Migration Mechanism |
| Adjudicator     | the platform operator           | admin           | stateless — one decision per row                                 | §Algorithms (B4)                   |

## Specification

### System Architecture

```mermaid
graph TB
    H[Key Holder] -->|public key + proof| M[Mint request]
    M -->|derives the identity| W[Wallet mint boundary]
    W -->|CanonicalIdentity| L[Spend ledger]
    H -->|public key + proof| Q[Paid-query payload]
    Q -->|derives the identity| N[Wallet node paid-query handler]
    N -->|CanonicalIdentity| L
    W --> R[(Registries)]
    N --> R
    G[Gate: lint-asserted-identity] -.->|fails the build| M
    G -.->|fails the build| Q
```

The same derivation runs at every boundary: the key arrives, the identity is computed,
and the computed value is what is stored.

### Data Structures

#### The derived identity, and the authenticated identity

```rust
/// A holder's identity: a public key and the canonical DID derived from it.
///
/// The DID is **not** a field a caller can set. It is computed from the key
/// at construction, so a `DerivedIdentity` cannot carry a DID that
/// contradicts its key, and there is no code path that builds one from a
/// string.
///
/// The DID is derived from the key; the key's **possession** is a
/// separate fact, and this type does not assert it. A `DerivedIdentity`
/// says "this DID is the canonical DID of this key". It does not say
/// "this key's holder made this request" — and a public key is public,
/// so anyone can derive the first statement about anyone else's key.
/// Only an `AuthenticatedIdentity` says the second, and only a verified
/// proof produces one.
pub struct DerivedIdentity {
    public_key: [u8; 32],
    did: WireDid,
}

/// An identity whose holder proved possession of the key, in one context.
pub struct AuthenticatedIdentity {
    identity: DerivedIdentity,
    proof: IdentityProof,
}

impl DerivedIdentity {
    /// Derive the identity from a holder's public key.
    pub fn from_public_key(public_key: [u8; 32]) -> Self;

    /// The canonical DID — computed, never asserted.
    pub fn did(&self) -> &WireDid;

    /// The holder's public key.
    pub fn public_key(&self) -> &[u8; 32];

    /// Verify the holder's proof of possession **for this purpose and
    /// this context**, and return the authenticated identity.
    ///
    /// The signed body is **recomputed here** from the purpose, the
    /// context and the identity. A caller cannot supply the bytes that
    /// are verified, so a proof cannot be checked against a message the
    /// caller chose — which is what a caller-supplied `body` parameter
    /// would allow.
    ///
    /// # Errors
    /// `IdentityError::ProofInvalid` when the proof does not verify for
    /// this identity, purpose and context. The diagnostic does not
    /// distinguish "the wrong key" from "the wrong context": to the
    /// verifier they are the same failure, and a diagnostic that
    /// separated them would tell an attacker which half to fix.
    pub fn authenticate(
        &self,
        purpose: ProofPurpose,
        context: &ProofContext,
        proof: &IdentityProof,
    ) -> Result<AuthenticatedIdentity, IdentityError>;
}

impl AuthenticatedIdentity {
    /// The derived identity.
    pub fn identity(&self) -> &DerivedIdentity;

    /// The canonical DID — computed, never asserted.
    pub fn did(&self) -> &WireDid;

    /// The proof that was verified.
    pub fn proof(&self) -> &IdentityProof;
}
```

There is deliberately **no** `DerivedIdentity::from_did`. A canonical DID is a hash and
cannot yield the key it was minted from (RFC-0873 Rule F5 forbids treating a DID as
key-bearing), so an identity cannot be built from a DID string — only from a key.

#### The signer trait's amendment

Rule G3 retires the fallback DID, and the fallback lives in a trait: `CapabilitySigner::did()`
returns `String`, and for a key that is not 32 bytes it returns the retired hex form.
Retiring the fallback without amending the trait leaves the fabrication in place, so the
trait is amended with §A1.1:

```
trait CapabilitySigner {
    /// The signer's identity, if it has one.
    ///
    /// A 32-byte key has one: the canonical DID derived from it. A key of
    /// another width has **none**, and this returns `None` rather than a
    /// fabricated DID.
    fn did(&self) -> Option<WireDid>;

    /// The signer's public key. The width is the algorithm's.
    fn public_key_bytes(&self) -> Vec<u8>;
}
```

The change from `String` to `Option<WireDid>` is the most expensive part of this
document's migration: every consumer of `signer.did()` must now handle the case where a
signer has no identity. That is the point. A trait that returns a DID for a key that
has no DID form is the fabrication this document removes, and every consumer that
compares the result is comparing a value that was never an identity.

**The alternative, and why it was not taken.** The trait could keep returning `String`
and return an empty string for a key with no identity — but an empty string is a DID
that parses as nothing and compares unequal to everything, which is the same defect in
a worse disguise. The `Option` is the honest type: "no identity" is a state, and the
state is expressible.

#### The key-holder proof

```rust
/// The purpose a proof is made for.
///
/// A typed discriminator with a registry, not an enum: each protocol that
/// accepts a proof registers its own purpose, and an unregistered purpose
/// is refused rather than assumed to be the default. The purpose is part
/// of the signed body, so a proof made for one purpose does not verify for
/// another.
pub struct ProofPurpose(pub [u8; 16]);

/// The context a proof is made in — the protocol-specific binding.
///
/// The context is the **digest of the request the proof authorizes**: the
/// canonical encoding of the request's own fields, excluding the proof
/// itself, so a proof is valid for exactly one request and cannot be
/// replayed into another. The context therefore needs no epoch of its own,
/// and the tree has no authority epoch for an identity to carry: the only
/// `Epoch` in the tree is the governance-pulse counter of RFC-0105, which is
/// a clock-derived counter and would put a clock inside a proof.
///
/// A key's **supersession** does not need an epoch either. A proof names the
/// key that made it, and a superseded key derives a different DID, so a
/// request that names the new identity does not verify against the old
/// proof. Rotation is handled by the derivation, not by a counter.
pub struct ProofContext(Vec<u8>);

/// The holder's signature over the canonical body.
/// The holder's signature over the canonical body.
///
/// The algorithm is the substrate's existing typed discriminator,
/// `octo_ident::AlgorithmId`, dispatched through the algorithm registry
/// RFC-0009 already defines. This document introduces **no** second
/// algorithm identifier and **no** second registry: two identifiers for
/// one algorithm is the parallel-abstraction defect, and the substrate
/// already made the choice this document would otherwise have to make.
pub struct IdentityProof {
    pub algorithm: octo_ident::AlgorithmId,
    pub signature: Vec<u8>,
}
```

The algorithm is carried **in the signed bytes** (see the body below), not attached to
the signature afterwards. A verifier that dispatches on an algorithm the signature does
not commit to is verifying a signature under an algorithm the signer did not choose —
which is the gap mission `0009-e10` closed for the macaroon and which this document
must not reopen.

#### The canonical body

```
identity_proof_body(purpose, context, identity) =
    b"cipherocto/identity-proof/v1"
    ‖ algorithm_id.as_bytes()                       # the algorithm is IN the signed bytes
    ‖ dcs_serialize_struct(&[
         (0, dcs_serialize_string(purpose)),        # field index, then value
         (1, dcs_serialize_bytes(context)),         # the digest of the request it authorizes
         (2, dcs_serialize_string(identity.did())),  # the DERIVED canonical DID
         (3, dcs_serialize_bytes(identity.public_key())),
      ])
```

There is **no epoch field**. The body has three bindings — the purpose, the
context and the identity — and the context is the digest of the request the
proof authorizes, computed over that request's fields **excluding the proof
itself** (a body cannot contain its own digest). A proof therefore verifies
against exactly one request: it cannot be replayed into another request,
because another request has another digest, and it cannot be replayed into
the same request twice, because the envelope's nonce is the dispatcher's
replay check. A key's supersession needs no counter either — a proof names
the key that made it, and a superseded key derives a different DID, so the
request that names the new identity does not verify against the old proof.
The tree has no authority epoch for an identity to carry, and the only
`Epoch` it has is the governance-pulse counter of RFC-0105, which is
clock-derived and would put a clock inside a proof.

**The encoding is RFC-0126 Part 3 (DCS), not JSON.** RFC-0126 §JSON Allowed Contexts
forbids JSON serialization in cryptographic proofs — "use canonical binary" — and the
substrate's canonicalizer for signed bytes is
`octo_determin::dcs::dcs_serialize_bytes` and `dcs_serialize_struct`, the two functions
`crates/octo-ident/src/signable_prefix.rs` calls by path for exactly this reason. The
field indices are the declaration order, which is what DCS's struct encoding uses; the
values are the DCS primitives (`dcs_serialize_string`, `dcs_serialize_bytes`,
`dcs_serialize_u64`). Nothing in the body is JSON, and nothing in it is
"canonical JSON" — that encoding is not the substrate's canonical form for signed bytes
and RFC-0126 forbids it here.

The body embeds the **derived** DID, so a proof is bound to the identity it was made
for, and the purpose and the context, so it cannot be replayed into another use. The
context is the digest of the request the proof authorizes, so the proof's lifetime is
exactly one request. It carries **no timestamp** and **no epoch**: a proof's validity is
bound to its context, not to a clock and not to a counter, so no boundary's decision
depends on the time source (see §Implicit Assumptions Audit).

#### The unverified marker

```rust
/// A stored identity that no key can re-derive.
///
/// The row is **kept** — a balance is never destroyed by a doubt — but it
/// is marked, excluded from verified aggregates, and reported.
pub struct UnverifiedIdentity {
    pub artifact: String,
    pub record_id: String,
    pub stored_identity: String,
    pub reason: UnverifiedReason,
    pub observed_at_unix_ms: i64,
}

pub enum UnverifiedReason {
    /// No key was available to re-derive the identity from.
    NoKeyAvailable,
    /// The key was available and the identity does not derive from it.
    ContradictsItsKey,
    /// The value is a retired spelling that the artifact has migrated past.
    RetiredSpelling,
}
```

#### The gate's exemption list

```toml
# scripts/lint-asserted-identity-exemptions.toml
[[exemption]]
file = "crates/octo-governance/src/attest.rs"
field = "signer_did"
reason = "RFC-0975 Rule G6: an envelope's signer field is a signed artifact and cannot be re-signed; it is compared against the identity derived from the signer's key, never stored as an identity."
reviewer = "@mmacedoeu"
reviewed_on = "2026-11-27"
```

Every exemption is a **file, a field, a reason and a reviewer**. An exemption without a
reviewer is a finding.

### Algorithms

#### B1 — derive the identity

```
derive(public_key: [u8; 32]) -> CanonicalIdentity:
    return CanonicalIdentity {
        public_key,
        did: canonical_did_from_key(public_key),   # RFC-0873 A1
    }
```

#### B2 — derive and authenticate the identity from a request

```
identity_from_request(request) -> AuthenticatedIdentity:
    key = request.holder_public_key            # a [u8; 32] in the request
    identity = derive(key)
    if request carries an asserted identity echo:
        if not echo_names_this_key(echo, key):
            refuse: the asserted value names a different key
    # The proof is REQUIRED. A derived identity says only that the DID is
    # the canonical DID of the key; a public key is public, so without the
    # proof the request could name any party's identity.
    return identity.authenticate(request.purpose, request.context, request.proof)?
```

The echo is compared and discarded. It is never stored, and it is never the value a
downstream boundary reads. The proof is not optional: the request that names an
identity is the request that must show it holds the key.

**The disagreement test is by key, never by string.** The echo may be the canonical DID
or the signature DID — the two are byte-indistinguishable, and a holder whose
capability was minted under the signature spelling names the same key in a different
spelling. A string comparison would refuse that holder as "disagreeing" when the two
values name one key, and the refusal would be a refusal of the **wrong thing**: the
holder did nothing wrong, the spelling did. A refusal that cannot be told apart from
an attack is a refusal that trains the operator to ignore refusals. The test is
therefore:

```
echo_names_this_key(echo, key) -> bool:
    return echo == canonical_did_from_key(key)          # the canonical form
        or echo == signature_did_from_key(key)           # the signature form
```

Both spellings are the two forms RFC-0873 §A1 defines, and both are computable from
the key. Any other value — a legacy hex spelling, a scoped DID, a string that is not a
DID — does not name the key and is refused.

#### B3 — verify a key-holder proof

```
verify(identity, purpose, context, proof) -> AuthenticatedIdentity:
    body = identity_proof_body(purpose, context, identity)
    signature = verify_with(proof.algorithm, identity.public_key(), body, proof.signature)?
    return AuthenticatedIdentity { identity, proof }
```

The verification is over the **recomputed** body, computed inside `authenticate` from
the purpose and the context — a caller cannot supply the bytes it verifies. A proof
made for one context does not verify in another, a proof made by another key does not
verify at all, and a proof made by a **superseded** key does not verify against a
request that names the successor's identity, because the derived DID is in the body.

#### B4 — adjudicate an unverified stored identity

```
adjudicate(marker, decision) -> Result:
    match decision:
        Key(key)     -> rewrite the record under derive(key).did(); clear the marker
        Refund       -> release the balance to the operator; write the record off
        Unclaimable  -> write the record off; the operator records the reason
```

#### B5 — the migration of an unverifiable identity

An artifact that stores identities and holds the key beside each of them rewrites the
identities it can derive and **marks** the ones it cannot (RFC-0873 §Data Migration
Mechanism governs the mechanics; this is the classification it did not have). The
migration:

1. rewrites every record whose identity derives from the key beside it, recording the
   old-to-new mapping (RFC-0873 Rule F10);
2. **marks** every record whose identity does not derive from that key, leaving the
   record's bytes and its balance untouched and reporting it;
3. aborts as a whole on a record it cannot read at all (unchanged from RFC-0873).

The mark is **persisted**, so the operator sees the same set of unverified records on
every subsequent open, and the affected balances are surfaced with a total.

#### B6 — the gate

The gate is `scripts/lint-asserted-identity.py`. It scans the crates'
protocol schema types for a field that carries a DID as a string on an
**input** type, and fails the build on any that is not in the reviewed
exemption list. A struct that only _stores_ identities is not a finding:
the value it stores was derived at write time.

```
lint_asserted_identity(tree) -> Vec<Finding>:
    for each protocol schema struct in the scanned crates:
        for each field whose name ends in "_did" and whose type is a string:
            if the field is not exempted:
                report: an asserted identity string
```

The gate fails the build on a new finding. It is a **lint**, not a convention, because
the convention has already been stated once (RFC-0873 Rule F5) and the tree grew the
pattern anyway.

### Rules

- **Rule G1 — an identity is derived, never asserted, and possession is proven.** A
  protocol MUST NOT carry an asserted identity string for an actor whose key the
  protocol verifies. It carries the actor's public key, and the receiver derives the
  canonical DID from it (B2). The receiver MUST verify the actor's key-holder proof for
  the request's purpose and context before the derived identity is stored, compared, or
  acted on. A derived identity alone proves that a DID is the canonical DID of a key;
  it does not prove that the presenter holds that key, and a public key is public.
- **Rule G2 — the handle is the only identity type.** A boundary that stores or compares
  an identity MUST use the derived identity, or the canonical DID derived from it. A
  string in an identity field is a defect, and the gate reports it. The wallet's local
  `Did(String)` wrapper — a string with no derivation invariant — is **retired** by this
  rule and replaced by the derived identity; it is the third identity type the tree
  would otherwise carry, and a third type is a third spelling.
- **Rule G3 — an identity in this substrate is an Ed25519 key.** The DID is derived from
  a 32-byte key, and only from a 32-byte key. A key of another width has **no** DID,
  and a component that holds such a key MUST NOT fabricate one: RFC-0873 §A1.1's
  fallback DID is **retired** by this rule, and `CapabilitySigner::did()` — which
  fabricates one today — is amended with it to report **no identity** for such a key.
  This is scoped to the DID derivation: an algorithm with a different key width (the
  STARK-Schnorr prover key) is not a holder identity and keeps its own verification
  path; RFC-0009's model of one identity under several algorithms is unaffected,
  because the identity is the Ed25519 key and the other algorithms are not identities.
- **Rule G4 — a proof binds its purpose and its context.** A key-holder
  proof is valid only for the purpose and context it was made for, and only for the key
  that made it. The context is the digest of the request the proof authorizes, so a
  proof is valid for exactly one request and expires when that request does — with no
  clock and no counter involved.
- **Rule G5 — an asserted value may travel only as a non-authoritative echo.** If a
  protocol retains an identity field for compatibility, it is a display field: the
  receiver MUST derive the identity from the key, MUST refuse a value that does not
  name that key, and MUST NOT store the asserted value. The refusal is **by key**: the
  canonical form and the signature form are two spellings of one key, and both are
  accepted for the same key.
- **Rule G6 — envelopes keep the signature form; comparisons use the key.** RFC-0873
  Rule F2 stands: the signature form may appear in an envelope's `from_did` and
  `signer_did` fields, because a signed artifact cannot be re-signed. An envelope's
  signer field is compared against the identity **derived from the signer's key**,
  never by string equality, and the receipt's signer DID is the derived one.
- **Rule G7 — an unverifiable stored identity is marked, kept and reported.** A stored
  identity that cannot be derived MUST be marked unverified, MUST be excluded from
  verified aggregates, and MUST be surfaced to the operator with the balance it holds.
  It MUST NOT be destroyed: a doubt about a spelling is not a licence to destroy a
  balance.
- **Rule G8 — the gate.** The build MUST fail when a protocol schema carries an
  asserted identity string that is not exempted. The exemption list is reviewed. The
  gate is **baselined** on the tree's current inventory, so it fails on anything new
  from the day it lands, and the baseline shrinks as the migrations land; the
  exemption list holds the permanent exceptions the RFCs sanction, each with a reason
  and a reviewer. A field that is neither baselined nor exempted is a finding.
  The baseline is **append-restricted**: it may only shrink. A finding that is
  **new** may not be absorbed by rewriting the baseline; it requires an **amnesty
  record** — the site, the reason, the reviewer and the date — carried in the
  exemption file under the same discipline as an exemption. A **stale** baseline
  entry (a finding that has disappeared, because its migration landed) **fails** the
  build, so the baseline cannot rot into a permanent amnesty.
- **Rule G9 — a subject is not an actor.** Rule G1 governs the identity of the party
  that **acts**: the request's sender, the holder, the revoker. A DID carried as a
  **subject** — the target of a lookup, the subject of a query, the peer named in a
  market record — is not an assertion of the caller's identity, and a boundary that
  carries one is exempt from Rule G1 provided that (a) the caller's own identity is
  derived from the envelope's signature, and (b) the subject is never used as the
  actor's identity. A subject that is also the actor is **not** a subject: the
  identity that revokes itself (Rule G10) is the actor, and Rule G1 applies to it.
- **Rule G10 — a revocation names its actor.** A revocation is the one path where the
  subject and the actor are the same party, and it is the path where the two cannot
  be confused. The revocation request MUST carry the revoking party's public key and
  a key-holder proof over the request body; the boundary derives the identity (B2)
  and MUST refuse a revocation whose target is not that derived identity. The tree
  has no other authority that may revoke an identity, so **only the holder revokes
  its own identity**; a revocation of an identity the revoker does not hold is an
  assertion, and the gate reports it.

### Protocol Obligations

| Protocol                                                                                            | today                                                                                                                                                                                                                                                                                                                                                           | after this RFC                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the mint request                                                                                    | `holder_did: String` asserted by the requester                                                                                                                                                                                                                                                                                                                  | `holder_public_key: [u8; 32]` plus a key-holder proof over the request body; the wallet derives the identity (B2). The asserted `holder_did` becomes a non-authoritative echo (Rule G5). **The requester is the holder, or carries a holder-signed proof made for the mint context**: today the mint request carries no key and no signature at all, and the token's "holder" signature is the **issuer's** — so the RFC's proof has no signer unless the requester is named (see §Adversary Analysis, Decision 7)                                                                                                                                                                                                                                                                       |
| the paid-query payload (RFC-0873 FW-4)                                                              | no holder at all; the handler takes a caller-supplied hint                                                                                                                                                                                                                                                                                                      | the holder's key and proof travel in the payload; the ledger's holder column is written from the derived identity                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| the capability issue request (`IssueRequest::holder_did`)                                           | `holder_did: String` asserted by the requester at the capability issuer's node                                                                                                                                                                                                                                                                                  | `holder_public_key: [u8; 32]` plus a key-holder proof over the request body, exactly as the mint request does. The issuer derives the holder's canonical DID from the key and binds it in the caveat chain it mints the token with, so the token's holder field is derived rather than copied. This is the second site the gate's baseline names, and it is the same defect as the mint request: a DID the receiver cannot check                                                                                                                                                                                                                                                                                                                                                         |
| the capability token                                                                                | `holder_did: String`, copied verbatim at mint and **not covered by the holder's signature** — the signed message covers the algorithm, the root id and the caveats, not the holder field. The token's `holder_pub` is the **issuer's** key: `CapabilityToken::mint` takes the issuer as its signer, so the token holds the issuer's key beside the holder's DID | the issuer derives the holder's canonical DID from the request's key and **binds it in the caveat chain**, so the macaroon's chain commits to it; the holder's signature does not, and does not need to — the holder did not choose the field. The token's `holder_pub` field is **renamed to `issuer_pub`**, because it holds the issuer's key and a name that says "holder" is a lie the type currently tells. The token's `holder_sig` is renamed with it to `issuer_sig`, because it is the issuer's signature. The consequence is stated rather than hidden: **the token carries no holder key**, so the holder's identity cannot be re-derived from the token alone, and every later path that needs the holder — the drain — carries the key itself (the paid-query payload does) |
| the role-binding body                                                                               | `operator_did` asserted                                                                                                                                                                                                                                                                                                                                         | unchanged — RFC-0873 Rule F5 already takes the operator key from the signer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| the attestation envelope and receipt                                                                | `signer_did` (signature form) in the envelope                                                                                                                                                                                                                                                                                                                   | unchanged in the envelope (Rule G6); the receipt's `signer_did` is the derived identity                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| the spend ledger row                                                                                | `holder_did` primary key, written from a hint; **the write API and the drain API both take a caller-supplied string**, so the path that decides which row is charged still decides it by spelling                                                                                                                                                               | written from an **authenticated** identity, and **both** the write API and the drain API take that identity rather than a string. The drain is a read-modify-write, not a read, so changing only the write path would leave the charge decided by spelling. **The phase evaluates the re-key-by-capability-id alternative first** (§Alternatives Considered): if the balance's key is the capability rather than the identity, the split cannot happen and the migration is not needed                                                                                                                                                                                                                                                                                                   |
| the ZK capability's public inputs                                                                   | `holder_did: String`, **hashed into the signed message root**, so two spellings of one holder produce two roots and two proofs over one capability                                                                                                                                                                                                              | the ZK mint derives the holder's canonical DID from the holder's key and refuses a holder it cannot derive, and the public inputs carry the derived value (RFC-0958's public-input shape)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| the wallet's agent registry                                                                         | `holder_did` rewritten from the index key                                                                                                                                                                                                                                                                                                                       | unchanged — the rewrite already derives from the wallet's own key                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| the mesh peer table                                                                                 | `peer_did` asserted by the operator                                                                                                                                                                                                                                                                                                                             | **out of scope by design** — a peer is a subject, not an identity to verify; the table keeps the permissive rule and reports the value as unverified                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| the lookup and query requests (`IDENTITY_RESOLVE`, `REPUTATION_ANCHOR_QUERY`, `WALLET_RESOLVE_DID`) | a DID string naming the **subject** of the lookup. The caller's own identity is established by the envelope's signature, and the handler never compares the string against it; `WALLET_RESOLVE_DID` already refuses any query that is not the node's own derived DID                                                                                            | **unchanged by this RFC, and exempt under Rule G9** — a subject is not an actor. The lookup is by name because a lookup is what a name is for: the subject is resolved against the **stored** key, and the answer is derived from the registry, not from the request                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| the revocation request (`IDENTITY_REVOKE`)                                                          | a DID string naming the identity to revoke, and **no check at all that the caller holds it**: the handler parses the DID, the coordinator submits the hash, and the registry revokes the hash — no caller identity reaches either call, so any envelope that passes the dispatcher can revoke any DID                                                           | the request carries the revoking party's key and a key-holder proof; the boundary derives the identity and refuses a revocation whose target is not that identity (Rule G10). **This is a live defect today, not a design choice**: the gate's tuple-struct support surfaced it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| the settlement envelope (`SettlementEnvelope::holder_did`)                                          | a stored `holder_did: String` that **nothing binds**: the envelope carries no signature field, and its settlement hash excludes `holder_did`, so the field is an unbound asserted string on a record the tree reads                                                                                                                                             | the holder is written from the derived identity, and the envelope's hash **binds** it, so a record that names a holder it cannot derive is detectable rather than merely present                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| the vault record's `owner_did`                                                                      | `OwnerDid` (a `String` alias) in the vault's composite primary key `(chain_id, owner_did, asset_id)` and in the derived `vault_id`; only its canonical **spelling** is checked, never its derivation                                                                                                                                                            | the vault's owner is the wallet that holds the key; the owner is derived from that key at the boundary, and the primary key is written from the derived value. The vault's owner is a **subject** of the record and the actor that created it, so Rule G1 applies to it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| the specialized node record's `holder_did`                                                          | `Option<HolderDid>` on the record, set post-bind; the bind path writes it from the node's own registration                                                                                                                                                                                                                                                      | unchanged — the rewrite already derives from the node's own key, and the field is `None` until the bind that produces it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

### Lifecycle Requirements

No stateful actors are introduced by this RFC: the derived identity is a value, the proof
is a value, and the marker is a record. The **artifact** is stateful — its migration
state and its unverified set — and that state is governed by RFC-0873 §Data Migration
Mechanism, which this document does not change.

| From          | To                | Trigger                            | Deterministic? | Side effects                                                           | Signing required |
| ------------- | ----------------- | ---------------------------------- | -------------- | ---------------------------------------------------------------------- | ---------------- |
| pre-migration | migrated          | the artifact's migration runs      | Yes            | identities are rewritten; the mapping is recorded                      | no               |
| migrated      | migrated          | a later open                       | Yes            | the unverified set is re-reported                                      | no               |
| migrated      | migrated (marked) | a record's identity stops deriving | Yes            | the record is marked; the balance is excluded from verified aggregates | no               |

### Determinism Requirements

Every operation in §Algorithms is a pure function of its inputs: the derivation is a
hash and an encode, the body is a **DCS** encoding (RFC-0126 Part 3 — the substrate's canonical encoding for
signed bytes, not JSON, which RFC-0126 forbids in cryptographic proofs), the
verification is a
signature check, and the classification of a record is a comparison against a derived
value. No operation reads a clock, a random source, or an environment variable. The
proof's validity is bound to its context rather than to a timestamp, so a verifier's
decision does not depend on the time source — the one thing that makes a proof a
deterministic input to a consensus-adjacent path.

### RFC-0008 Execution Class Mapping

| Operation                        | Execution class | Notes                                               |
| -------------------------------- | --------------- | --------------------------------------------------- |
| Identity derivation              | A               | deterministic, a pure function of the key           |
| Proof body construction          | A               | deterministic, DCS over a fixed field set           |
| Proof verification               | A               | deterministic, one signature check                  |
| Request identity resolution      | A               | deterministic, derivation plus one comparison       |
| Unverified-record classification | A               | deterministic, a comparison against a derived value |
| The gate                         | B               | a scan of the tree, run in CI; it touches no state  |

Every operation in this table is deterministic and touches no consensus state, so no
operation is consensus-critical: the classification follows RFC-0008's rule that a
non-consensus-critical operation is Class A or B, and the gate is Class B because it
reads the tree.

### Error Handling

| Condition                                                         | Surface                                                                | Behaviour                                                                                                                                                                                                                                       |
| ----------------------------------------------------------------- | ---------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A request asserts an identity that disagrees with the derived one | `IdentityError::AssertedIdentityDisagrees`                             | refused; the diagnostic names both values; the asserted value is never stored                                                                                                                                                                   |
| A request carries no key                                          | `IdentityError::NoKeySupplied`                                         | refused                                                                                                                                                                                                                                         |
| A key is not 32 bytes wide                                        | the type makes it impossible; a runtime path that receives one refuses | refused                                                                                                                                                                                                                                         |
| A proof does not verify                                           | `IdentityError::ProofInvalid`                                          | refused; the diagnostic does not distinguish "wrong key" from "wrong context" (the two are the same failure to the verifier)                                                                                                                    |
| A proof verifies in another context                               | `IdentityError::ProofInvalid`                                          | refused — the body is recomputed, so a context mismatch is a verification failure                                                                                                                                                               |
| A stored identity cannot be derived                               | the artifact's marker set                                              | the record is kept and marked; the operator is told; the balance is excluded from verified aggregates                                                                                                                                           |
| An asserted identity string in a protocol schema                  | the gate                                                               | the build fails                                                                                                                                                                                                                                 |
| A proof fails to verify on the ledger path                        | `SpendLedgerError::ProofInvalid`                                       | refused, and the diagnostic **names the proof failure**. It MUST NOT be reported as an unknown holder: the two are different failures, and a mapping that turns every storage error into "unknown holder" hides the attack behind a lookup miss |

A generic "does not match" is the failure mode this family exists to remove, so every
diagnostic names the two values it compared.

## Performance Targets

| Metric                      | Target  | Rationale                                                                                                              |
| --------------------------- | ------- | ---------------------------------------------------------------------------------------------------------------------- |
| Identity derivation         | ≤ 2 µs  | one BLAKE3 hash plus one base58btc encode — the derivation RFC-0873 §A1 already specifies, unchanged by this document  |
| Proof body construction     | ≤ 5 µs  | one DCS encoding plus one hash                                                                                         |
| Proof verification          | ≤ 50 µs | one Ed25519 verification                                                                                               |
| Possession verification     | ≤ 50 µs | one additional Ed25519 verification, on the request path — the proof is a **precondition**, so this is on the hot path |
| The gate                    | ≤ 2 s   | a scan of the protocol schema crates, run in CI                                                                        |
| Request identity resolution | ≤ 1 µs  | derivation plus one string comparison                                                                                  |

The possession check adds **one signature verification** to the request path, which is
the price of the precondition in Rule G1 — a derived identity is free, an
authenticated one is not.

No hot path gains more than one hash. The **wire shape** of the existing payloads is
unchanged: the request's new fields travel under a **new payload kind**, because the
codec cannot extend a struct in place (§Compatibility), so an old payload's bytes are
exactly what they were.

## Implicit Assumptions Audit

| Assumption                                                                                                                                                                                    | Where Relied Upon                | Blast Radius if False                                                                                                                                             | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                         |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Operator trust** — the adjudicator resolves an unverified record honestly                                                                                                                   | B4, Rule G7                      | a holder's balance is written off that it was owed                                                                                                                | **accepted risk** — the adjudication record is audited, and the operator is the same trust domain as every other operator action in the tree; closure deadline: the audit trail ships with the adjudication mission                                                                                                                                                                                                         |
| **Identity stability** — a holder's key is stable, so the identity derived from it is stable                                                                                                  | B1, Rule G1                      | a key rotation changes the identity, and every artifact keyed by the old identity needs the RFC-0873 migration                                                    | the tree's rotation events already name a successor; the derivation follows the key, so the rotation path is the one place the identity legitimately moves                                                                                                                                                                                                                                                                  |
| **Deployment safety** — there is no fleet to be compatible with                                                                                                                               | the mint and paid-query payloads | a mixed-version network has nodes that cannot derive, and nodes that can                                                                                          | **not assumed** — the tree is pre-production: there is no deployment, no testnet, no generated DID and no stored DID, so there is no mixed-version network to survive. The payloads break cleanly, and the guidance for the deployment scenario is written down in §Compatibility rather than implemented                                                                                                                   |
| **Time source** — no operation depends on wall-clock time                                                                                                                                     | B3, the proof body               | a proof's validity would expire on a skewed clock, or never expire                                                                                                | **not assumed** — the proof binds its context, not a timestamp; the only timestamp in the design is the marker's observation time, which is informational                                                                                                                                                                                                                                                                   |
| **Network partition** — the key travels with the request                                                                                                                                      | the mint and paid-query payloads | a partition strands the request, but no state is split by it                                                                                                      | **not assumed** — the protocols are request/response and hold no cross-partition state                                                                                                                                                                                                                                                                                                                                      |
| **Configuration** — the gate's exemption list is kept honest                                                                                                                                  | Rule G8                          | the gate passes because the exemptions grew, and the pattern returns                                                                                              | every exemption carries a reviewer and a date; an exemption without a reviewer is a finding                                                                                                                                                                                                                                                                                                                                 |
| **Platform trust** — no external platform is trusted with an identity                                                                                                                         | the whole design                 | n/a                                                                                                                                                               | **not assumed**                                                                                                                                                                                                                                                                                                                                                                                                             |
| **Resource availability** — the derivation is a hash, not a lookup                                                                                                                            | B1                               | n/a                                                                                                                                                               | **not assumed**                                                                                                                                                                                                                                                                                                                                                                                                             |
| The holder's key is 32 bytes (Ed25519)                                                                                                                                                        | Rule G3                          | a holder on another curve has no identity form                                                                                                                    | **residual, stated** — the type refuses it and the RFC says so; a future curve is a new derivation, not a fallback                                                                                                                                                                                                                                                                                                          |
| The protocols that carry a key are the ones that verify it                                                                                                                                    | Rule G1                          | a protocol carries a key it never verifies, which is inert but misleading                                                                                         | the gate's finding is on the _string_ field, so a key field that is unused is visible in review, not automatically in the gate                                                                                                                                                                                                                                                                                              |
| The wallet's local `Did(String)` wrapper is the only other identity type in the tree                                                                                                          | Rule G2                          | a boundary keeps a string identity with no derivation invariant, and the "one identity type" claim is false on day one                                            | **the claim was false, and is corrected here** — the tree carries **four** string-carrying identity types: `WireDid` (the substrate's canonical form), `Did` (the wallet's wrapper, which Rule G2 retires), `HolderDid` (the specialized node record) and `OwnerDid` (the vault's, an alias of `String`). The gate now flags all four, so the one identity type is a state the tree is **moving towards**, not one it is in |
| **Keys travel in requests where a hashed identifier was deliberate** — the canonical DID is a hash of the key, so publishing it publishes one thing, and publishing the key publishes another | the protocol payloads            | a holder's key is now visible wherever a request names its holder, which is a correlation and privacy change the tree made deliberately when it chose a hash form | **accepted risk** — the key is public by nature and the capability path already carries public keys; closure deadline: the phase that changes a payload states what it publishes and why                                                                                                                                                                                                                                    |
| The gate classifies an input type by its **name**, not by its role                                                                                                                            | Rule G8                          | a request type with an unconventional name carries an asserted identity and the gate does not see it                                                              | **accepted risk** — the suffix list covers the tree's request types today, and the exemption list plus the baseline make every current case explicit; closure deadline: an annotation-based default replaces the name heuristic when the primitive phase lands                                                                                                                                                              |
| The gate sees a DID only in a **string** type                                                                                                                                                 | Rule G8                          | an identity held in a `Vec<u8>`, in a map, in a `serde_json::Value`, or in a type the gate does not know is invisible                                             | **residual, stated** — the gate flags the string and the tree's own string-carrying wrappers (`WireDid`, `Did`, `HolderDid`, `OwnerDid`), and a DID in bytes is a DID the tree does not have today; closure deadline: the primitive phase's type makes the byte case unrepresentable                                                                                                                                        |
| The gate's field-name list is a **name set**, not a rule                                                                                                                                      | Rule G8                          | a field named for something else that holds an identity is not a finding                                                                                          | **accepted risk** — the set is the substrate's vocabulary plus the names a DID takes when it is not called one; a name that fits two meanings (`subject`: a claim's subject, a WhatsApp group's title) is **not** on the list, because a name that cannot discriminate cannot be a signal                                                                                                                                   |
| The gate's **scope** is derived from the workspace manifest                                                                                                                                   | Rule G8                          | a new workspace member is unscanned, and its schemas are invisible                                                                                                | **closed in this document's scope** — the gate reads the root manifest's member globs and its path dependencies, so a new member is scanned from the day it lands                                                                                                                                                                                                                                                           |
| The **baseline** is a list of sites a mission will migrate                                                                                                                                    | Rule G8                          | the baseline becomes a permanent amnesty, and the pattern returns through the gate                                                                                | **closed in this document's scope** — the baseline may only **shrink**: a new entry needs an amnesty record with a reason, a reviewer and a date, and a **stale** entry (a finding that has disappeared because its migration landed) **fails** the build                                                                                                                                                                   |

## Security Considerations

- **Consensus attacks** — none. No operation in this RFC is consensus-critical; the
  derivation is a pure function and the proof is an input to a boundary's decision.
- **Economic exploits** — the exploit this family was written against is the _balance
  split_: one capability's allowance, filed under two spellings of its holder, becomes
  two rows, and two rows are two spendable balances — so the holder spends twice the
  cap. It is **not** "two budgets for one holder", which any second mint produces under
  any spelling or key; it is one allowance counted twice. Rule G1 closes the door at the source
  (the holder column is written from a derived identity), Rule G7 makes the residual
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

## Adversarial Review

| Threat                                                  | Impact                                                                                      | Mitigation                                                                                                                                                                                                                                                   |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A caller asserts an identity and the receiver stores it | an unverifiable identity in a primary key — the split this family exists to prevent         | Rule G1, Rule G2, Rule G5, and the gate (Rule G8)                                                                                                                                                                                                            |
| A caller supplies a key it does not hold                | the derived identity names a party who cannot act as it                                     | the key-holder proof (Rule G4): the boundary verifies possession before it acts                                                                                                                                                                              |
| A proof is replayed into another context                | a capability minted for one chain is used on another                                        | the body binds the purpose and the context; the body is recomputed                                                                                                                                                                                           |
| A proof is replayed later for the same context          | an old proof is used after the holder's authority changed                                   | the context is the digest of the request the proof authorizes, so a proof is valid for exactly one request; a superseded key derives a different DID, so the successor's request does not verify against the old proof                                       |
| A stored identity is silently dropped                   | a balance is destroyed                                                                      | Rule G7: the record is kept and marked; only an explicit adjudication writes it off                                                                                                                                                                          |
| An exemption grows until the gate is meaningless        | the pattern returns through the gate                                                        | every exemption carries a reviewer and a date; the exemption list is reviewed with the RFC                                                                                                                                                                   |
| A new protocol is added with an asserted identity       | the defect returns                                                                          | the gate scans the protocol schema crates, and the tree's layout is the gate's scope — a crate outside the scope is a **gate scope finding**, and the scope is reviewed with the tree's layout                                                               |
| A caller revokes an identity it does not hold           | a DID is destroyed by a party that never held it — a denial of service against one identity | Rule G10: the revocation request carries the revoking party's key and a key-holder proof, and the boundary refuses a revocation whose target is not the derived identity. **This is a live defect today**: no caller identity reaches the revoke path at all |

## Adversary Analysis

The 5-question test, applied to the two decisions with the largest blast radius.

### Decision 1 — Rule G1: an identity is derived, never asserted

1. **Who benefits from breaking it?** A holder who wants one key to hold two
   identities — two budgets, two reputations, two roles — and an operator who wants to
   file a record under an identity they do not hold.
2. **What does it cost them?** The protocol change: the caller must hold a key and sign
   a proof, and the boundary must verify it. A caller that cannot sign cannot assert.
3. **What do they gain if successful?** Two spendable budgets for one holder, or a
   record attributed to a party that never consented to it.
4. **What is our defense, and what does it cost legitimate operation?** The derivation
   (one hash per write) and the proof (one signature check per request). The defense
   costs one hash and one signature — the same cost the tree already pays for every
   signed request.
5. **What is the residual risk, and is it acceptable?** A caller that holds the key can
   still assert _the context_ it wants, so the proof binds the identity to the context
   but does not decide whether the context is legitimate — that is the policy layer's
   job (RFC-0967). The residual is acceptable because it is bounded by a policy check
   that already exists.

### Decision 2 — Rule G7: an unverifiable identity is marked, not destroyed

1. **Who benefits from breaking it?** An adversary who wants a holder's balance to
   vanish, or an operator who wants to bury an inconvenient row.
2. **What does it cost them?** Nothing: marking is cheaper than adjudicating, and the
   row stays.
3. **What do they gain if successful?** A stranded balance the holder cannot spend, or a
   report the operator never reads.
4. **What is our defense, and what does it cost legitimate operation?** The marker is
   persisted, the balance is excluded from verified aggregates, and the operator is
   told with the total. The cost is one extra row set per artifact.
5. **What is the residual risk, and is it acceptable?** The adjudication is an operator
   action, so a marked row can sit unadjudicated — a **liveness** risk rather than a
   safety one, and the same class of risk as every other operator queue in the tree.
   Acceptable, and it is why the marker is surfaced rather than merely recorded.

### Decision 3 — Rule G3: an identity in this substrate is an Ed25519 key

1. **Who benefits from breaking it?** An operator who wants a holder of a
   non-Ed25519 key to keep an identity, because the fallback DID is what lets that
   record keep working.
2. **What does it cost them?** The holder's key width changes, and their DID changes
   with it: a migration, an index rebuild, and a re-registration.
3. **What do they gain if successful?** A DID that no key can re-derive — the
   unverifiable identity this family exists to remove — kept alive by a fallback that
   fabricates an identity form out of key bytes.
4. **What is our defense, and what does it cost legitimate operation?** The type: a
   32-byte key and no other. The cost is the `CapabilitySigner::did()` contract
   change, which is the most expensive part of this document's migration.
5. **What is the residual risk, and is it acceptable?** A key of another width has
   **no** identity, so a holder on such a key is unable to act in any identity-bearing
   protocol until its key is rotated or the substrate grows a derivation for it. That
   is a **liveness** risk for a narrow population, and it is preferable to the safety
   risk the fallback carries.

### Decision 4 — FW-1's closure: no wire-format tag

1. **Who benefits from breaking it?** Anyone who wants to tell two spellings apart
   from the bytes alone — a boundary that receives a DID and has no key.
2. **What does it cost them?** The key must reach the boundary, which is the whole
   cost of this document.
3. **What do they gain if successful?** They can classify a spelling without a key, and
   a canonical DID that is provably canonical.
4. **What is our defense, and what does it cost legitimate operation?** Derivation: a
   boundary that must classify holds the key, and the derivation is one hash.
5. **What is the residual risk, and is it acceptable?** A boundary that holds **only** a
   string still cannot classify — and Rule F8 already tells it what to do: treat the
   value as unverified and do not record it as an identity. The residual is a boundary
   that wants a _classification_ it cannot have; the tag would give it one at the price
   of a second canonical spelling and a tree-wide migration.

### Decision 5 — the transferred responsibilities

1. **Who benefits from breaking it?** A peer or a market counterparty whose identity is
   never actually established, and an operator who believes it was.
2. **What does it cost them?** Nothing at the moment of the transfer — that is what
   makes the transfer tempting.
3. **What do they gain if successful?** An identity nobody checked, presented as
   checked.
4. **What is our defense, and what does it cost legitimate operation?** The transfer
   names the mechanism that does the work: the envelope's signature-form signer field
   carries the peer's key, so the peer's identity is verifiable where the envelope is
   verified. The cost is that the peer table must **say** the value is unverified.
5. **What is the residual risk, and is it acceptable?** A peer added to the table and
   never seen in an envelope is an unverified entry — which is what the table says it
   is. Acceptable, because the table never claimed otherwise; the risk was in the
   _silence_, and the silence is now a required report.

### Decision 6 — Rule G8: the gate fails the build

1. **Who benefits from breaking it?** Anyone who wants to add a protocol with an
   asserted identity without the design conversation.
2. **What does it cost them?** An exemption with a reviewer, or a redesign.
3. **What do they gain if successful?** The defect returns, one protocol at a time.
4. **What is our defense, and what does it cost legitimate operation?** The gate scans
   the tree in CI; the cost is one lint run.
5. **What is the residual risk, and is it acceptable?** A crate outside the gate's
   scope is unscanned. That is a **scope** risk, and the mitigation is that the scope
   is derived from the workspace manifest — a new member is scanned the day it lands —
   and a field whose _name_ or _representation_ the gate does not recognise is
   invisible. The name set is a heuristic and the RFC says so.

### Decision 7 — Rule G9 and Rule G10: a subject is not an actor, and a revocation names its actor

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
3. **What do they gain if successful?** Without Rule G10: the destruction of an
   identity by a party that never held it. Without Rule G9: a boundary that reads a
   subject as the actor and authorizes on the strength of a name.
4. **What is our defense, and what does it cost legitimate operation?** Rule G9
   draws the line where the tree's own semantics draw it: the **actor** is the party
   that acts, and it is derived; a **subject** is the party that is talked about, and
   it is a name. Rule G10 makes the revocation carry the actor's key and refuses a
   target that is not the derived identity. The cost is one signature check on the
   revoke path, and one DID's worth of bytes on the request.
5. **What is the residual risk, and is it acceptable?** The rule draws a line that a
   future protocol can get wrong — a boundary that treats a subject as an actor is
   still possible, and Rule G9's conditions (the caller's identity is derived, and
   the subject is never used as the actor) are obligations, not types. The residual
   is acceptable because the gate reports every subject field, so the boundary that
   carries one is visible in review even when the rule is satisfied. The tree has no
   other authority that may revoke an identity, so the revocation case has one
   legitimate caller and no ambiguity about who it is.

### Decision 8 — the mint request's requester, and the third-party-mint regression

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
   travels and the proof is verified (Rule G1). The cost is the regression named
   above: **the holder can no longer be acted for**, because a third party cannot
   produce the holder's signature. This RFC does not pretend otherwise — the
   regression is recorded here, in the obligations table, and in §Future Work.
5. **What is the residual risk, and is it acceptable?** The residual is a
   **functional** one, not a security one: a legitimate third-party mint stops
   working, and the honest options are a delegation mechanism (a holder signs once
   and grants the issuer the right to mint) or a holder-initiated flow. Both are
   **out of this RFC's scope**, and this RFC's own §Future Work names the first.
   The security residual — a proof that proves nothing because the proof is
   optional — is closed by Rule G1: possession is a **precondition**, not a call.

## Economic Analysis

This RFC has no token economics of its own: it changes how an identity is established,
not who holds stake or what a role pays. The dual-stake model
(`docs/04-tokenomics/token-design.md`) is unchanged, and no role's stake requirement is
affected.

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
  request and the paid-query payload carry the holder's key and the holder's proof,
  and their `holder_did` field is **gone** — not deprecated, not echoed, not
  retained. The payload kinds keep their ids: a payload kind identifies a **message
  type**, and the mint request is still the mint request. The tree's own precedent is
  the capability bundle's V2 envelope, which was introduced and whose V1 was deleted
  in the same effort.
- **The codec's constraint is still real, and it is why the shape is not extended.**
  The payloads are **borsh**, and borsh cannot extend a struct in place:
  `BorshDeserialize::try_from_slice` rejects a buffer it has not fully consumed
  ("Not all bytes read"), so a decoder given a payload with an extra field **fails
  the whole decode** rather than ignoring the new field, and a decoder given an old
  payload fails on the missing field (borsh has no default for a missing field). The
  lesson for the future is recorded below; today it only means that a shape change is
  a shape change.
- **The ledger refuses a holder it cannot derive, with no marking path.** Rule G1
  holds on every path: the write API and the drain API both take an authenticated
  identity, and a request that carries no key is refused with
  `IdentityError::NoKeySupplied`. There is no window in which the ledger accepts a
  holder it was given and marks it — the marking path in Rule G7 exists for a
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

## Test Vectors

### TV-0975-1 — the handle derives the canonical DID

The identity built from a key holds the same DID as RFC-0873's TV-0873-1 for that key.

### TV-0975-2 — an identity cannot be built from a DID

There is no constructor that takes a DID, and the runtime path that would parse one
returns `IdentityError::NoKeySupplied`. The signature form is not an identity source
either: a canonical DID is a hash and cannot yield its key.

### TV-0975-3 — a proof binds its context

A proof made for the mint context does not verify in the paid-query context, and a
proof made by one key does not verify for another.

### TV-0975-4 — an asserted identity that disagrees is refused

A request whose asserted `holder_did` differs from the DID derived from the supplied key
is refused with a diagnostic naming both values, and nothing is stored.

### TV-0975-5 — the paid-query payload derives the ledger's holder

A payload carrying the holder's key writes a ledger row whose `holder_did` equals the
DID derived from that key, and the row's balance is spendable by a presentation of the
same capability.

The second half of this vector **cannot be claimed until the drain path exists**. Today
the paid-query handler that takes a holder is `handle_with_holder`, it takes the holder
as an out-of-band hint rather than from the payload, and it has **no production
caller** — the live path that seeds a balance is the mint-time `ledger.seed`. A vector
that asserts a property of a path nobody calls asserts nothing, so the phase that
changes the payload **wires the drain** before this vector is claimed.

### TV-0975-6 — a key of the wrong width has no identity

The constructor takes 32 bytes, and a runtime path that receives a key of another width
refuses rather than fabricating a DID (RFC-0873 §A1.1, amended).

### TV-0975-7 — the unverified marker survives a reopen

A record whose stored identity cannot be derived is marked, is still marked after the
artifact is closed and reopened, is excluded from the verified aggregate, and the total
it holds is reported.

### TV-0975-8 — the proof body is byte-exact

The body's bytes are pinned, not merely its properties: the DCS encoding of a fixed
purpose, context and key is a fixed byte string, and a vector that carries the
expected bytes pins the encoding against a second implementation that "also uses DCS"
but orders its fields differently.

### TV-0975-9 — the gate rejects an asserted identity field

A fixture protocol type with a `holder_did: String` field is a gate finding; the
exempted envelope field is not. The gate's own scan of the tree is the second half of
the vector: it names the sites the missions migrate, and it names nothing else.

## Alternatives Considered

| Approach                                                                                                               | Pros                                                                                                                                                                                                                | Cons                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **A wire-format tag** (RFC-0873 FW-1)                                                                                  | makes the canonical and signature forms distinguishable from the bytes; every reader can then classify a spelling                                                                                                   | changes the canonical form's bytes, so every stored DID in the tree moves and a second canonical spelling exists in flight — the exact hazard RFC-0873 exists to close. And a tag invalidates every **signed artifact** that embeds a canonical DID: the agent manifests, the role bindings, the ZK roots. Those cannot be re-signed without re-signing the tree, so the tag's cost is not one migration but every signature in it. **Rejected**: with derivation mandatory, no boundary has to classify a spelling — and the closure is revisited in §Future Work if a boundary ever must |
| **Make the signature form the canonical form**                                                                         | one form, and it carries the key, so a DID is key-bearing                                                                                                                                                           | Rule F5 forbids treating a DID as key-bearing, and every stored DID moves again. It also loses the hash-based form's privacy: the signature form carries the key, so every identity string in the tree becomes a published key. **Rejected**                                                                                                                                                                                                                                                                                                                                               |
| **Keep asserting, and accept the residual**                                                                            | no protocol change, no migration                                                                                                                                                                                    | the residual is a balance split — money. **Rejected**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **Derive the identity, and gate the protocols** (chosen)                                                               | the boundary's input becomes the thing it can check; the invalid state is unrepresentable; the mistake is unrepeatable                                                                                              | the protocols change, and the gate has to be maintained                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **Quarantine the unverifiable rows in a separate table**                                                               | the unverified rows are unmistakably not identities                                                                                                                                                                 | a row moved out of the table is a row a presentation can no longer reach, and a balance that was reachable becomes unreachable. **Rejected** in favour of Rule G7: mark, keep, report                                                                                                                                                                                                                                                                                                                                                                                                      |
| **Derive only where the key is available, and leave the rest**                                                         | a smaller change                                                                                                                                                                                                    | the tree keeps the pattern in the places it could not be closed, which is how the pattern returned after RFC-0873 stated the rule. **Rejected**                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **Re-key the spend ledger by the capability id** (`macaroon_id`), keeping the holder DID as a label                    | the split disappears with **no** protocol change, no key in any request, no proof and no migration of stored identities: the ledger's key stops being an identity and becomes the capability the balance belongs to | the holder's balance is no longer keyed by an identity at all, so "whose balance is this" becomes a lookup rather than a key — which changes what a drain can prove and what a future multi-holder capability means. **Recorded as a serious competing design, not dismissed**: the devil's advocate's central objection is that the ledger does not have to be keyed by an identity at all, and this RFC's headline threat model is only honest if the ledger phase **evaluates** this option before migrating it                                                                         |
| **Make the capability token holder-signed** (`holder_pub` holds the holder's key, `holder_sig` the holder's signature) | the token becomes a possession-bearing artifact in its own right: a later verifier can check the holder's possession from the token, and the separate key-holder proof becomes partly redundant                     | the token's wire contents change for every stored token, the holder must sign at mint (the third-party-mint regression of Decision 8 again), and the token stops being an issuer artifact and becomes a two-party one. **Rejected in favour of the rename**: the issuer binds the holder's derived DID in the caveat chain, the proof is verified at the boundary where the key travels, and the token's bytes move without a second signature in the artifact                                                                                                                             |

## Implementation Phases

Each phase below becomes a **claimable mission** when this RFC is Accepted — a mission
is created when its RFC is Accepted (BLUEPRINT §Mission Lifecycle), and this RFC is
Draft. The phase identifiers (`0975a` and onward) name the phases so the missions can
take them, and they are referenced from the gate's baseline, which records the sites
the protocol phases migrate and the amnesty records that admit them.

### Phase 1 — the primitive

Phase `0975a`: the derived identity, the key-holder proof, the canonical body, and the
signature-algorithm registry, in the identity substrate. Acceptance: TV-0975-1, -2, -3,
-6.

### Phase 2 — the gate

Phase `0975b`: the gate script (`scripts/lint-asserted-identity.py`), the exception
file (`scripts/lint-asserted-identity-exemptions.toml`), and the CI wiring. Acceptance:
TV-0975-8, and the tree's existing asserted identity fields are each migrated or
exempted. **The gate ships before the migrations**: it is baselined on the tree's
current inventory, so it fails on anything new from the day it lands.

### Phase 3 — the protocols

Phase `0975c`: the mint request carries the holder's key and proof; the wallet derives
the identity; the asserted field becomes an echo. Phase `0975d`: the paid-query
payload carries the holder's key and proof, closing RFC-0873 FW-4; the ledger's holder
column is written from the derived identity, **and the phase evaluates the
re-key-by-capability-id alternative first**. Phase `0975g`: the revocation request
carries the revoking party's key and proof, and the boundary refuses a revocation
whose target is not the derived identity (Rule G10) — the live defect the gate
surfaced. Phase `0975h`: the settlement envelope's holder is written from the derived
identity and **bound in the settlement hash**, so a record that names a holder it
cannot derive is detectable. Acceptance: TV-0975-4, -5, and the revocation's
refusal.

### Phase 4 — the artifacts

Phase `0975e`: the registries' write paths take the key; the unverified marker is
persisted and reported; the ledger's convention is amended. Acceptance: TV-0975-7.

**The phase lands with the first data that needs it.** There is no stored DID and no
artifact holding an identity today, so the marker has nothing to mark and the
migration has nothing to migrate: the mechanism is implemented and inert, and the
classification it applies (B5) is decided now so that the first data is handled by a
rule rather than by an improvisation. The phase is claimed when there is a reason to
claim it.

### Phase 5 — the amendments

Phase `0975f`: the amendments this RFC implies, applied as in-place amendments to
RFC-0873, RFC-0874 and RFC-0862, and the amendment of RFC-0957's mint request.

## Future Work

- **The signature form's own retirement.** Rule G6 keeps the signature form legal in
  envelopes, because a signed artifact cannot be re-signed and a historical envelope
  must stay verifiable. A future RFC can retire it for _new_ envelopes if a
  distinguishable spelling is introduced for the envelope's signer field — the same
  trade-off as the wire-format tag, and the same answer: it is only worth it if a
  boundary has to classify an envelope's spelling, which Rule G6 says it does not.
- **A curve beyond Ed25519.** Rule G3 makes a non-32-byte key have no identity. A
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
- **Acting for a holder.** Rule G1's possession precondition means a third party can
  no longer mint a capability for a holder it cannot prove anything about — the
  regression named in §Adversary Analysis, Decision 8. The fix is a **delegation**: the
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

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-27 | Initial draft. Defines the derived identity, the key-holder proof, the canonical body, the unverified marker and the gate; amends RFC-0873 §A1.1, Rule F5, Rule F8 and FW-4; amends RFC-0862's convention; closes RFC-0873 FW-1 as not needed, on the grounds that derivation removes the need to classify a spelling at all.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 0.2     | 2026-11-27 | **Adversarial review round 1 applied (four lenses).** The proof body is **DCS, not JSON** — RFC-0126 §JSON Allowed Contexts forbids JSON in cryptographic proofs, and the substrate's canonicalizer for signed bytes is the DCS primitive the signable-prefix module already calls by path. Possession is now a **precondition**: the derived identity and the authenticated identity are separate types, and a boundary that stores an identity MUST verify the proof (a public key is public, so a derived identity alone names anyone). The proof's algorithm is the substrate's **existing** typed discriminator and registry, not a second one. The echo's disagreement test is **by key**, so a holder whose capability was minted under the signature spelling is not refused. The amendment set is stated **once**, with replacement text, and it now includes RFC-0957's mint request and RFC-0873's migration mechanism. The signer trait's `did()` is amended to `Option<WireDid>`. The obligations table gains the capability token, the ledger's write API and the ZK public inputs. The gate's input-type suffixes gain `Inputs`, which is what finds the ZK path.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3     | 2026-11-27 | **Adversarial review round 2 applied (two lenses: protocols and window; devil's advocate).** The compatibility plan is **corrected against the codec**: borsh cannot extend a struct in place, so the window is a **new payload kind** (`WALLET_MINT_CAPABILITY_V2`, `PAID_QUERY_VERIFY_V2`), not an additive field, and the old kinds retire **no later than 2027-03-01** — a named date and an acceptance criterion, with the per-boundary behaviour of the window stated in a table. Two new rules: **Rule G9**, a subject is not an actor (the lookup and query requests are exempt, and the rule says why), and **Rule G10**, a revocation names its actor — the gate's new tuple-struct support surfaced a **live defect**: no caller identity reaches the revoke path, so any admitted envelope can revoke any DID. Rule G8 gains the baseline's **append-restriction** (a new entry needs an amnesty record; a stale entry fails the build) and the gate's scope is derived from the workspace manifest. The obligations table gains the lookup and query requests, the revocation request, the settlement envelope, the vault's `owner_did` and the specialized node record's `holder_did`; the capability token's `holder_pub`/`holder_sig` are renamed to `issuer_pub`/`issuer_sig` with the consequence stated; the mint request's **requester** is named, and the third-party-mint regression it causes is recorded as an open item. The **ledger re-key-by-capability-id** alternative is recorded as a serious competing design that the ledger phase must evaluate, and the devil's advocate's four alternatives are answered in §Adversary Analysis, Decisions 7 and 8. Two exemption reasons that were **factually false** are corrected against the code. |
| 0.4     | 2026-11-27 | **The compatibility window is withdrawn — the tree is pre-production.** There is no deployment, no testnet, no generated DID and no stored DID, so nothing is owed a compatibility guarantee. v0.3 had specified a one-release window with a dated retirement, a dual-write risk, a per-boundary relaxation table and a rollback analysis — the right answers to a deployment question, asked before the deployment exists. §Compatibility is rewritten as a **clean break**: the request's shape changes and the old shape is deleted with it, the payload kinds keep their ids (a kind identifies a message type), Rule G1 holds on every path with no marking path on the write side, and the `0975i` window-retirement phase is deleted. What replaces the window is **forward-engineering guidance** — the rollout mechanism (a new kind id, the kind being the version), the dual-write hazard and the row-count guard that catches it, and the rollback question a version field would answer — written down so the deployment scenario is solved when it arrives, and implemented by the RFC that faces it. The artifact phase is conditioned on the first data that needs it. The house rule is `docs/BLUEPRINT.md` §Compatibility ("Clean breaks") and `CLAUDE.md` §The Tree Is Pre-Production — No Backwards Compatibility.                                                                                                                                                                                                                                                                                                                                                                                                                                       |
