# RFC-0976 (Networking): The Derived Identity — a DID that cannot be built from a string

> **Status:** **Accepted (v0.5)** (promoted 2026-11-28, amended in place 2026-11-28). The specification is complete; the implementation lands with the missions named in §Implementation Phases. This document is the **substrate half** of the identity-derivation work: it defines the type that cannot hold an asserted identity, the proof of possession, and the gate that fails the build. The **protocol half** — the payloads that carry the key — is RFC-0975.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

**Accepted (v0.5) — promoted 2026-11-28, amended in place 2026-11-28.** The amendment set is
stated once, in the table below**, and every
amendment carries its replacement text — the house convention RFC-0874 set for itself
when it amended RFC-0873.

| amended document                                              | what is amended                                         | the replacement                                                                                                                                                                                                                                                                         |
| ------------------------------------------------------------- | ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0873 §A1.1                                                | the fallback DID for a key that is not 32 bytes wide    | _A key that is not 32 bytes wide has no canonical DID, and none is fabricated. A signer whose key is another width reports **no identity**, and the caller treats the value as unverified (Rule F8)._ The `CapabilitySigner::did()` contract is amended with it — see §Data Structures. |
| RFC-0873 §Implicit Assumptions Audit, the non-32-byte-key row | the residual for a key of another width                 | The residual is **stated, not closed**: an identity in this substrate is an Ed25519 key, and a record whose key is another width keeps its existing spelling and is marked.                                                                                                             |
| RFC-0873 §A6 (the wallet index migration)                     | the abort on a record the migration cannot canonicalize | _A record the migration cannot canonicalize is **marked** and the migration continues: the record is kept, keeps its spelling, is marked unverified (Rule G7), is excluded from the verified set, and is reported. The migration aborts as a whole only on a row it cannot **read**._   |
| RFC-0873 §Error Handling, the wallet-record row               | the diagnostic the abort produced                       | _the record is **marked** and the migration continues; the diagnostic names the marked record and the reason its identity could not be derived._                                                                                                                                        |

**No other RFC is amended.** RFC-0873 Rule F5, Rule F8 and §Data Migration Mechanism
are **not** amended here: they govern what a _protocol_ carries and what an _artifact_
does with a stored identity, and that is RFC-0975's scope. The two rows this table
gained in v0.5 amend RFC-0873's own **A6** and its error-handling table, and they
amend them in the direction RFC-0975's §Data Migration Mechanism item 5 already
points: a migration marks what it cannot canonicalize and continues. RFC-0874 is **not**
amended: it governs how the DID forms are _discriminated_, and this document changes
what a boundary is _given_, not what it can read. RFC-0009 is **not** amended: this
document uses the algorithm registry RFC-0009 already defines, and does not change it.

Where this document and RFC-0873 differ, this document governs **the derivation of an
identity** and RFC-0873 governs everything else about identity forms.

### This document's own amendment — v0.3

**Amendment v0.3 (2026-11-28, in place while Accepted).** The canonical body's purpose
field is amended. It was first published as `dcs_serialize_string(purpose)`, which
contradicted RFC-0009 §Domain separation — a 16-byte identifier's signable form is its raw
bytes, not its textual form — and which did not compile against the type this document
itself declares, since a `ProofPurpose` is not a `&str`. The implementation landed the raw
form; the published text is brought into line, because the text is the oracle and a
published body that contradicts it is the defect.

| site                         | what is amended             | the replacement                                                                                                                   |
| ---------------------------- | --------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| §The canonical body, field 0 | the purpose's serialization | `dcs_serialize_bytes(purpose.as_bytes())` — the purpose's **raw 16 bytes**, never its textual form (RFC-0009 §Domain separation). |

No other site is amended. The body's structure, the domain prefix, the algorithm binding,
the three bindings, the absence of an epoch and the absence of a timestamp are unchanged,
and the byte-exact body pinned by TV-0976-6 is the amended form.

**This document is half of a pair, and the split is deliberate.** The devil's advocate
in RFC-0975's second review round made the case that the two halves — the type
discipline and the gate, which are cheap and stop the pattern from returning, and the
key-travel design, which changes every identity-carrying protocol and is the expensive
half — have very different prices and different blast radii. This document is the cheap
half, and it is **independently useful**: it lands the type that cannot be constructed
from a string, the proof of possession, the marker, and the enforcement, and it does
not change a single wire payload. RFC-0975 is the expensive half, and it **requires**
this document.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

An identity string that a boundary cannot verify is a liability, and RFC-0873 proved
that the substrate cannot verify one: the canonical DID and the signature DID are
byte-indistinguishable, so a boundary that is handed a DID **cannot know which form it
holds**. RFC-0873 Rule F8 answers that with an instruction the tree cannot currently
obey — a boundary that cannot distinguish MUST obtain the identity form from the key
holder — because **the holder's key does not reach the boundary that needs it**.

This document builds the machinery that instruction needs, and nothing else. **First**,
it defines the **derived identity**: a `DerivedIdentity` that pairs a holder's 32-byte
public key with the DID _computed_ from it, so that the two can never disagree — the
constructor takes a key and nothing else, the DID is derived, never asserted, and
there is deliberately no `from_did`. It then pairs that with the **authenticated
identity**: the derived identity plus the holder's verified proof of possession,
because a public key is public, and a derived identity says only that a DID is the
canonical DID of a key — not that the presenter holds it. **Second**, it defines the
**key-holder proof**: the holder's signature over a domain-separated body that binds
the derived identity to the protocol context it is being used in, so a proof is neither
transferable nor replayable into another context. **Third**, it makes the mistake
**unrepeatable**: a gate fails the build when a protocol schema carries an asserted
identity string, with an explicit, reviewed exemption list for the two cases the RFCs
permit — an envelope's signature-form signer field, which is a signed artifact and
cannot be re-signed, and a DID carried as a **subject** (the target of a lookup),
which is not an assertion of the caller's identity.

The result is that a boundary either **holds the key** and derives the identity, or
**holds no key** and treats the value as unverified and says so. There is no third
state in which a boundary stores an identity it cannot verify, and no protocol in which
that state is expressible.

**What this document does not do.** It changes no wire payload, no protocol schema and
no artifact's storage. The protocols that must carry the key — the mint request, the
paid-query payload, the revocation request, the spend ledger — are RFC-0975's scope,
and RFC-0975's missions are what migrate the tree's existing sites. The gate this
document defines is **baselined** on that inventory: it fails on anything new from the
day it lands, and its baseline shrinks as RFC-0975's migrations land.

## Dependencies

**Requires:**

- RFC-0873 (Networking): DID String Forms and Migration — the two DID forms, the
  canonical derivation, Rule F5's key-bearing rule and Rule F8's instruction to obtain
  the identity form from the key holder
- RFC-0126 (Numeric): Deterministic Serialization — **DCS** (RFC-0126 Part 3), the
  substrate's canonical encoding for signed bytes; RFC-0126 §JSON Allowed Contexts
  forbids JSON in cryptographic proofs
- RFC-0009 (Process): Identity Evolution — the **existing** signature-algorithm
  registry and its typed discriminator, which this document uses rather than
  inventing a second one

**Related (not required):**

- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the discrimination
  mechanism, which this document does not change and does not need
- RFC-0975 (Networking): The Key Travels — the protocol half; it requires this
  document, and its missions migrate the sites this document's gate baselines
- RFC-0958 (Proof Systems): ZK Capability Subclass — the public inputs that carry a
  holder DID into a signed proof, which RFC-0975 reaches
- RFC-0968 (Economics): Reputation Registry — a reputation identifier is a subject,
  not an identity, and this document does not change it

> Dependency validation: the graph is acyclic (RFC-0010 ← RFC-0873 ← RFC-0874, and
> RFC-0976 above all of them, with RFC-0975 above RFC-0976). No 2-cycle sibling is
> declared, so the §Dependency Validation Rules' 2-cycle atomic-promotion gate does not
> apply.

## Design Goals

| Goal | Target | Metric                                                                                                                                                                                         |
| ---- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | 0      | identity values that a boundary can construct from a string — the count of call sites that build an identity from a DID rather than from a key                                                 |
| G2   | 1      | identity form a boundary must store: the canonical DID, derived from a key at every write                                                                                                      |
| G3   | 0      | protocol schema fields that carry an **asserted** identity string for an actor whose key the protocol verifies — the gate's finding count, exemptions excluded, **beyond RFC-0975's baseline** |
| G4   | 0      | identities derived from a DID string — the count of call sites that build an identity from a string rather than from a key                                                                     |
| G5   | ≤ 1 µs | identity derivation — one BLAKE3 hash plus one base58btc encode, unchanged from RFC-0873's target                                                                                              |
| G6   | 0      | signers that report an identity for a key that has no identity form — the count of `CapabilitySigner::did()` implementations that fabricate one                                                |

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
be closed in code, because the code is the wrong place: the _protocol_ has to change,
and that is RFC-0975's work.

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

This document builds that type, and the gate that keeps the tree from growing another
one.

### The tree carries more than one identity type, and one of them has no invariant

The wallet's local `Did(String)` wrapper is a string with no derivation invariant: it
can hold anything, and nothing in the type says the value names the key it was minted
from. It is the third identity type the tree would otherwise carry, and a third type
is a third spelling. Rule G2 retires it.

The other fabrication is in a trait. `CapabilitySigner::did()` returns a `String`, and
for a key that is not 32 bytes wide it returns a **fallback** DID — a hex form that
names a key that has no canonical DID form. A trait that returns an identity for a key
that has no identity is the fabrication in its most general shape, and every consumer
that compares the result is comparing a value that was never an identity. Rule G3
retires the fallback, and the trait is amended with it.

### Why not a wire-format tag

RFC-0873 FW-1 proposes a tag that would make the canonical and signature forms
distinguishable from the bytes, and this document closes FW-1 as **not needed** — see
§Alternatives Considered. A tag is the right answer to the question "how does a reader
tell the forms apart?", and derivation makes the question go away: a boundary that has
to classify a spelling is a boundary that was given the wrong thing. Adding a tag to
the canonical form would change every stored DID in the tree and re-open the
two-spellings hazard RFC-0873 exists to close.

## Roles and Authorities

### Roles

| Role           | Identifier                          | Base capabilities                                                                                                                  | Who can assume it                                 | Who can revoke it                                       |
| -------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------- |
| Key Holder     | the holder's 32-byte public key     | signs a key-holder proof for one purpose and context; names itself by the DID derived from that key                                | any holder of an Ed25519 key                      | the holder, by rotating the key                         |
| Boundary       | the receiving component             | derives the identity from the supplied key; verifies a proof; refuses a disagreement between an asserted value and the derived one | any component that stores or compares an identity | the artifact's owner, by changing the artifact's schema |
| Artifact Owner | the component that owns an artifact | decides the migration state of the artifact; decides the deprecation window for each retired spelling                              | the component that owns the artifact              | the platform maintainers                                |
| Adjudicator    | the operator                        | resolves a stored identity that no key can re-derive: re-derives it with the key, refunds it, or writes it off                     | the platform operator                             | the platform maintainers                                |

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
| asserted (pre-RFC-0976) | derived     | the protocol starts carrying the key           | Yes            | the stored identity is rewritten            | no               |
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

| Role           | Identifier                      | Authority Scope | Lifecycle                                                        | Source/Ref                         |
| -------------- | ------------------------------- | --------------- | ---------------------------------------------------------------- | ---------------------------------- |
| Key Holder     | 32-byte public key              | none            | key rotation replaces the key, and with it the identity          | §Data Structures                   |
| Boundary       | the receiving component         | read/write      | stateless — a validation function, justified by §Data Structures | §Data Structures                   |
| Artifact Owner | the artifact's owning component | admin           | stateless — the migration state is the artifact's version        | RFC-0873 §Data Migration Mechanism |
| Adjudicator    | the platform operator           | admin           | stateless — one decision per row                                 | §Algorithms (B4)                   |

## Specification

### System Architecture

```mermaid
graph TB
    H[Key Holder] -->|public key + proof| P[Proof context and purpose]
    P --> A[authenticate: derive + verify]
    A -->|AuthenticatedIdentity| B[Boundary]
    B -->|derived identity| R[(Registries and artifacts)]
    B -.->|marks what it cannot derive| U[Unverified marker]
    G[Gate: lint-asserted-identity] -.->|fails the build| S[Protocol schema types]
```

The same derivation runs at every boundary: the key arrives, the identity is computed,
and the computed value is what is stored. The gate sits beside the tree and fails the
build when a schema grows a field that asserts an identity instead of carrying a key.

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
/// `Epoch` in the tree is the governance-pulse counter of RFC-0105, which
/// is a clock-derived counter and would put a clock inside a proof.
///
/// A key's **supersession** does not need an epoch either. A proof names the
/// key that made it, and a superseded key derives a different DID, so a
/// request that names the new identity does not verify against the old
/// proof. Rotation is handled by the derivation, not by a counter.
pub struct ProofContext(Vec<u8>);

/// The holder's signature over the canonical body.
///
/// The algorithm is the substrate's existing typed discriminator,
/// `octo_ident::AlgorithmId`, dispatched through the algorithm registry
/// RFC-0009 defines. The algorithm is carried **in the signed bytes** (see
/// the body below), not attached to the signature afterwards: a verifier
/// that dispatches on an algorithm the signature does not commit to is
/// verifying a signature under an algorithm the signer did not choose —
/// which is the gap mission `0009-e10` closed for the macaroon and which
/// this document must not reopen.
pub struct IdentityProof {
    pub algorithm: octo_ident::AlgorithmId,
    pub signature: Vec<u8>,
}
```

#### The canonical body

```
identity_proof_body(purpose, context, identity) =
    b"cipherocto/identity-proof/v1"
    ‖ algorithm_id.as_bytes()                       # the algorithm is IN the signed bytes
    ‖ dcs_serialize_struct(&[
         (0, dcs_serialize_bytes(purpose.as_bytes())),  # field index, then value
         (1, dcs_serialize_bytes(context)),         # the digest of the request it authorizes
         (2, dcs_serialize_string(identity.did())),  # the DERIVED canonical DID
         (3, dcs_serialize_bytes(identity.public_key())),
      ])
```

**The purpose signs as its raw 16 bytes, never its textual form.** `ProofPurpose` is
`pub struct ProofPurpose(pub [u8; 16])` — the same shape as RFC-0009's `AlgorithmId`,
`VerificationMethodId` and `CircuitId`, and under the same rule. RFC-0009
§Domain separation is explicit that a 16-byte identifier's signable form is **the 16 raw
bytes**, and that the 36-character hyphenated form is not the signable one: borsh encodes
the raw form and serde the textual one, and an implementation that picks differently from
its peers signs a different domain. The body therefore carries `purpose.as_bytes()`, not
`purpose.to_string()` and not a `dcs_serialize_string` of a rendered form. This is
**amendment v0.3** (see §Status): the body was first published with the purpose serialized
as a string, which contradicted RFC-0009's rule and did not compile against the type this
document itself declares — a `ProofPurpose` is not a `&str`. The replacement text is
`dcs_serialize_bytes(purpose.as_bytes())`, and the byte-exact body is pinned by
TV-0976-6.

There is **no epoch field**. The body has three bindings — the purpose, the context and
the identity — and the context is the digest of the request the proof authorizes,
computed over that request's fields **excluding the proof itself** (a body cannot
contain its own digest). A proof therefore verifies against exactly one request: it
cannot be replayed into another request, because another request has another digest,
and it cannot be replayed into the same request twice, because the envelope's nonce is
the dispatcher's replay check. A key's supersession needs no counter either — a proof
names the key that made it, and a superseded key derives a different DID, so the
request that names the new identity does not verify against the old proof. The tree has
no authority epoch for an identity to carry, and the only `Epoch` it has is the
governance-pulse counter of RFC-0105, which is clock-derived and would put a clock
inside a proof.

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

#### The gate's exception list

```toml
# scripts/lint-asserted-identity-exemptions.toml
[[exemption]]
file = "crates/octo-protocol/src/envelope.rs"
field = "NodeEnvelope::from_did"
reason = "RFC-0976 Rule G6: an envelope's signer field is a signed artifact and cannot be re-signed; it is compared against the identity derived from the signer's key, never stored as an identity."
reviewer = "@mmacedoeu"
reviewed_on = "2026-11-27"
```

Every exemption is a **file, a field, a reason and a reviewer**. An exemption without a
reviewer is a finding.

### Algorithms

#### B1 — derive the identity

```
derive(public_key: [u8; 32]) -> DerivedIdentity:
    return DerivedIdentity::from_public_key(public_key)   # the DID is computed inside
```

The derivation is RFC-0873 §A1's: one BLAKE3 hash of the key and one base58btc
encode. The **type** is the difference — there is no path that returns an identity
built from a DID.

#### B2 — authenticate: derive and verify

```
authenticate(public_key: [u8; 32], purpose, context, proof) -> AuthenticatedIdentity:
    identity = derive(public_key)
    return identity.authenticate(purpose, context, proof)?   # B3 verifies the body
```

The receiver **recomputes** the body from the purpose, the context and the identity it
derived itself. A caller cannot supply the bytes that are verified.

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

#### The by-key echo test

A protocol that keeps an asserted identity field for compatibility must refuse a value
that does not name the key it was given, and the refusal is **by key**: the canonical
form and the signature form are two spellings of one key, and both are accepted for the
same key.

```
echo_names_this_key(echo, key) -> bool:
    return echo == canonical_did_from_key(key)          # the canonical form
        or echo == signature_did_from_key(key)           # the signature form
```

Both spellings are the two forms RFC-0873 §A1 defines, and both are computable from
the key. Any other value — a legacy hex spelling, a scoped DID, a string that is not a
DID — does not name the key and is refused.

**The disagreement test is by key, never by string.** A string comparison would refuse a
holder as "disagreeing" when the two values name one key, and the refusal would be a
refusal of the **wrong thing**: the holder did nothing wrong, the spelling did. A
refusal that cannot be told apart from an attack is a refusal that trains the operator
to ignore refusals.

#### B4 — adjudicate an unverified stored identity

```
adjudicate(marker, decision) -> Result:
    match decision:
        Key(key)     -> rewrite the record under derive(key).did(); clear the marker
        Refund       -> release the balance to the operator; write it off
        Unclaimable  -> write it off; the operator records the reason
```

#### B5 — the gate

The gate is `scripts/lint-asserted-identity.py`. It scans every workspace member's
protocol schema types for a field that carries a DID as a string on an **input** type,
and fails the build on any that is not in the reviewed exception list or the baseline.

Three mechanisms, deliberately distinct:

- The **exception list** holds the _permanent_ exceptions — the cases the RFCs permit,
  each with a reason, a reviewer and a review date. Rule G6 sanctions the envelope's
  signature form; Rule G9 sanctions a **subject**.
- The **baseline** holds the tree's _current_ inventory — the sites RFC-0975's missions
  migrate. It may only **shrink**: a new entry needs an **amnesty record** with a
  reason, a reviewer and a date, and a **stale** entry (a finding that disappeared
  because its migration landed) **fails** the build.
- The **scope** is derived from the workspace manifest, so a new member is scanned from
  the day it lands.

The gate is not a lint that can be argued with. It is the mechanism that makes the
type discipline stick after the first few boundaries have been converted.

### Rules

These are the substrate's rules. RFC-0975 applies them to the protocols that carry the
key, and adds the three protocol rules of its own (P1, P2 and P3).

- **Rule G1 — an identity is derived, never asserted, and possession is proven.** A
  boundary that verifies an actor's key MUST derive the canonical DID from that key
  (B1) and MUST NOT accept an asserted identity string for that actor. It carries the
  actor's public key, and it verifies the actor's key-holder proof for the request's
  purpose and context (B3) before the derived identity is stored, compared, or acted
  on. A derived identity alone proves that a DID is the canonical DID of a key; it does
  not prove that the presenter holds that key, and a public key is public. **The proof
  is a precondition, not an optional call.**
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
- **Rule G4 — a proof binds its purpose and its context.** A key-holder proof is valid
  only for the purpose and context it was made for, and only for the key that made it.
  The context is the digest of the request the proof authorizes, so a proof is valid for
  exactly one request and expires when that request does — with no clock and no counter
  involved.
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
  from the day it lands, and the baseline shrinks as RFC-0975's migrations land; the
  exemption list holds the permanent exceptions the RFCs sanction, each with a reason
  and a reviewer. A field that is neither baselined nor exempted is a finding. The
  baseline is **append-restricted**: it may only shrink. A finding that is **new** may
  not be absorbed by rewriting the baseline; it requires an **amnesty record** — the
  site, the reason, the reviewer and the date — carried in the exemption file under the
  same discipline as an exemption. A **stale** baseline entry (a finding that has
  disappeared, because its migration landed) **fails** the build, so the baseline
  cannot rot into a permanent amnesty.
- **Rule G9 — a subject is not an actor.** Rule G1 governs the identity of the party
  that **acts**: the request's sender, the holder, the revoker. A DID carried as a
  **subject** — the target of a lookup, the subject of a query, the peer named in a
  market record — is not an assertion of the caller's identity, and a boundary that
  carries one is exempt from Rule G1 provided that (a) the caller's own identity is
  derived from the envelope's signature, and (b) the subject is never used as the
  actor's identity. A subject that is also the actor is **not** a subject: the
  identity that revokes itself (RFC-0975 Rule P3) is the actor, and Rule G1 applies to
  it.

### Lifecycle Requirements

No stateful actors are introduced by this document: the derived identity is a value, the
proof is a value, and the marker is a record. The **artifact** is stateful — its
unverified set — and that state is governed by RFC-0873 §Data Migration Mechanism, which
this document does not change.

| From          | To                | Trigger                            | Deterministic? | Side effects                                                           | Signing required |
| ------------- | ----------------- | ---------------------------------- | -------------- | ---------------------------------------------------------------------- | ---------------- |
| pre-migration | migrated          | the artifact's migration runs      | Yes            | identities are rewritten; the mapping is recorded                      | no               |
| migrated      | migrated          | a later open                       | Yes            | the unverified set is re-reported                                      | no               |
| migrated      | migrated (marked) | a record's identity stops deriving | Yes            | the record is marked; the balance is excluded from verified aggregates | no               |

**There is nothing to migrate today.** The tree is pre-production: there is no stored
DID and no artifact holding an identity, so the marker is implemented and **inert**.
The classification it applies is decided now, so that the first data is handled by a
rule rather than by an improvisation.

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
| Identity authentication          | A               | deterministic, derivation plus one comparison       |
| Unverified-record classification | A               | deterministic, a comparison against a derived value |
| The gate                         | B               | a scan of the tree, run in CI; it touches no state  |

Every operation in this table is deterministic and touches no consensus state, so no
operation is consensus-critical: the classification follows RFC-0008's rule that a
non-consensus-critical operation is Class A or B, and the gate is Class B because it
reads the tree.

### Error Handling

| Condition                                        | Surface                                                                | Behaviour                                                                                                                    |
| ------------------------------------------------ | ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| A proof does not verify                          | `IdentityError::ProofInvalid`                                          | refused; the diagnostic does not distinguish "wrong key" from "wrong context" (the two are the same failure to the verifier) |
| A proof verifies in another context              | `IdentityError::ProofInvalid`                                          | refused — the body is recomputed, so a context mismatch is a verification failure                                            |
| A key is not 32 bytes wide                       | the type makes it impossible; a runtime path that receives one refuses | refused                                                                                                                      |
| A stored identity cannot be derived              | the artifact's marker set                                              | the record is kept and marked; the operator is told; the balance is excluded from verified aggregates                        |
| An asserted identity string in a protocol schema | the gate                                                               | the build fails                                                                                                              |

A generic "does not match" is the failure mode this family exists to remove, so every
diagnostic names the two values it compared.

## Performance Targets

| Metric                  | Target  | Rationale                                                                                                             |
| ----------------------- | ------- | --------------------------------------------------------------------------------------------------------------------- |
| Identity derivation     | ≤ 2 µs  | one BLAKE3 hash plus one base58btc encode — the derivation RFC-0873 §A1 already specifies, unchanged by this document |
| Proof body construction | ≤ 5 µs  | one DCS encoding plus one hash                                                                                        |
| Proof verification      | ≤ 50 µs | one Ed25519 verification                                                                                              |
| The gate                | ≤ 2 s   | a scan of the protocol schema crates, run in CI                                                                       |

No hot path gains more than one hash, and **this document changes no hot path at
all**: it is a library and a lint. The protocols that pay the proof's cost are RFC-0975's.

## Implicit Assumptions Audit

| Assumption                                                                                   | Where Relied Upon  | Blast Radius if False                                                                                                  | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                         |
| -------------------------------------------------------------------------------------------- | ------------------ | ---------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Operator trust** — the adjudicator resolves an unverified record honestly                  | B4, Rule G7        | a holder's balance is written off that it was owed                                                                     | **accepted risk** — the adjudication record is audited, and the operator is the same trust domain as every other operator action in the tree; closure deadline: the audit trail ships with the adjudication mission                                                                                                                                                                                                         |
| **Identity stability** — a holder's key is stable, so the identity derived from it is stable | B1, Rule G1        | a key rotation changes the identity, and every artifact keyed by the old identity needs the RFC-0873 migration         | the tree's rotation events already name a successor; the derivation follows the key, so the rotation path is the one place the identity legitimately moves                                                                                                                                                                                                                                                                  |
| **Time source** — no operation depends on wall-clock time                                    | B3, the proof body | a proof's validity would expire on a skewed clock, or never expire                                                     | **not assumed** — the proof binds its context, not a timestamp; the only timestamp in the design is the marker's observation time, which is informational                                                                                                                                                                                                                                                                   |
| **Configuration** — the gate's exception list is kept honest                                 | Rule G8            | the gate passes because the exceptions grew, and the pattern returns                                                   | every exemption carries a reviewer and a date; an exemption without a reviewer is a finding                                                                                                                                                                                                                                                                                                                                 |
| **Platform trust** — no external platform is trusted with an identity                        | the whole design   | n/a                                                                                                                    | **not assumed**                                                                                                                                                                                                                                                                                                                                                                                                             |
| **Resource availability** — the derivation is a hash, not a lookup                           | B1                 | n/a                                                                                                                    | **not assumed**                                                                                                                                                                                                                                                                                                                                                                                                             |
| The holder's key is 32 bytes (Ed25519)                                                       | Rule G3            | a holder on another curve has no identity form                                                                         | **residual, stated** — the type refuses it and the RFC says so; a future curve is a new derivation, not a fallback                                                                                                                                                                                                                                                                                                          |
| The protocols that carry a key are the ones that verify it                                   | Rule G1            | a protocol carries a key it never verifies, which is inert but misleading                                              | the gate's finding is on the _string_ field, so a key field that is unused is visible in review, not automatically in the gate                                                                                                                                                                                                                                                                                              |
| The wallet's local `Did(String)` wrapper is the only other identity type in the tree         | Rule G2            | a boundary keeps a string identity with no derivation invariant, and the "one identity type" claim is false on day one | **the claim was false, and is corrected here** — the tree carries **four** string-carrying identity types: `WireDid` (the substrate's canonical form), `Did` (the wallet's wrapper, which Rule G2 retires), `HolderDid` (the specialized node record) and `OwnerDid` (the vault's, an alias of `String`). The gate now flags all four, so the one identity type is a state the tree is **moving towards**, not one it is in |
| The gate sees a DID only in a **string** type                                                | Rule G8            | an identity held in a `Vec<u8>`, in a map, in a `serde_json::Value`, or in a type the gate does not know is invisible  | **residual, stated** — the gate flags the string and the tree's own string-carrying wrappers (`WireDid`, `Did`, `HolderDid`, `OwnerDid`), and a DID in bytes is a DID the tree does not have today; closure deadline: the primitive phase's type makes the byte case unrepresentable                                                                                                                                        |
| The gate's field-name list is a **name set**, not a rule                                     | Rule G8            | a field named for something else that holds an identity is not a finding                                               | **accepted risk** — the set is the substrate's vocabulary plus the names a DID takes when it is not called one; a name that fits two meanings (`subject`: a claim's subject, a WhatsApp group's title) is **not** on the list, because a name that cannot discriminate cannot be a signal                                                                                                                                   |
| The gate's **scope** is derived from the workspace manifest                                  | Rule G8            | a new workspace member is unscanned, and its schemas are invisible                                                     | **closed in this document's scope** — the gate reads the root manifest's member globs and its path dependencies, so a new member is scanned from the day it lands                                                                                                                                                                                                                                                           |
| The **baseline** is a list of sites a mission will migrate                                   | Rule G8            | the baseline becomes a permanent amnesty, and the pattern returns through the gate                                     | **closed in this document's scope** — the baseline may only **shrink**: a new entry needs an amnesty record with a reason, a reviewer and a date, and a **stale** entry (a finding that has disappeared because its migration landed) **fails** the build                                                                                                                                                                   |
| The gate classifies an input type by its **name**, not by its role                           | Rule G8            | a request type with an unconventional name carries an asserted identity and the gate does not see it                   | **accepted risk** — the suffix list covers the tree's request types today, and the exception list plus the baseline make every current case explicit; closure deadline: an annotation-based default replaces the name heuristic when the primitive phase lands                                                                                                                                                              |
| **Deployment safety** — there is no fleet to be compatible with                              | the protocols      | a mixed-version network has nodes that cannot derive, and nodes that can                                               | **not assumed** — the tree is pre-production: there is no deployment, no testnet, no generated DID and no stored DID, so there is no mixed-version network to survive. The protocols RFC-0975 changes break cleanly, and the guidance for the deployment scenario is written down in RFC-0975 §Compatibility rather than implemented                                                                                        |

## Security Considerations

- **Consensus attacks** — none. No operation in this RFC is consensus-critical; the
  derivation is a pure function and the proof is an input to a boundary's decision.
- **Proof forgery** — a proof is an Ed25519 signature over a recomputed body that embeds
  the derived identity, the purpose and the context. Forgery requires the holder's key.
  The algorithm is a typed discriminator with a registry, so a future algorithm is
  registered and its verification is implemented — not a variant of the existing one.
- **Replay attacks** — a proof made for one context does not verify in another, because
  the body is recomputed over the context. A proof made for one purpose does not verify
  for another. A proof does not expire by clock, so it has no expiry race; it expires
  when its context does.
- **The residual that no type can close** — a boundary that receives only a DID string
  still cannot classify it. Rule G7 makes that boundary **say so**: the value is marked
  unverified, excluded from verified aggregates, and reported. The proof does not make
  the string verifiable; it makes the **absence of a key** visible.
- **Determinism violations** — none; every operation is a pure function, and the proof's
  validity is bound to a context rather than to a clock.

## Adversarial Review

| Threat                                                     | Impact                                                    | Mitigation                                                                                                                                                                                                             |
| ---------------------------------------------------------- | --------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A caller supplies a key it does not hold                   | the derived identity names a party who cannot act as it   | the key-holder proof (Rule G4): the boundary verifies possession before it acts                                                                                                                                        |
| A proof is replayed into another context                   | a capability minted for one chain is used on another      | the body binds the purpose and the context; the body is recomputed                                                                                                                                                     |
| A proof is replayed later for the same context             | an old proof is used after the holder's authority changed | the context is the digest of the request the proof authorizes, so a proof is valid for exactly one request; a superseded key derives a different DID, so the successor's request does not verify against the old proof |
| A stored identity is silently dropped                      | a balance is destroyed                                    | Rule G7: the record is kept and marked; only an explicit adjudication writes it off                                                                                                                                    |
| An exemption grows until the gate is meaningless           | the pattern returns through the gate                      | every exemption carries a reviewer and a date; the exemption list is reviewed with the RFC                                                                                                                             |
| A new protocol is added with an asserted identity          | the defect returns                                        | the gate scans every workspace member's protocol schema types, so a crate outside the scope is not a possibility                                                                                                       |
| A signer fabricates an identity for a key of another width | an identity that names no key is compared as if it did    | Rule G3 and the `Option<WireDid>` amendment: the trait reports **no identity**, and "no identity" is a state the type can express                                                                                      |

## Adversary Analysis

The 5-question test, applied to the three decisions with the largest blast radius.

### Decision 1 — Rule G1: an identity is derived, never asserted

1. **Who benefits from breaking it?** A holder who wants one key to hold two
   identities — two budgets, two reputations, two roles — and an operator who wants to
   file a record under an identity they do not hold.
2. **What does it cost them?** The type: the caller must supply a key rather than a
   string, and the boundary must verify possession. A caller that cannot sign cannot
   assert.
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
   disappear — a balance that is disputed, marked, or excluded from the aggregate is a
   balance that can be written off.
2. **What does it cost them?** Nothing visible, and nothing for long: the record stays
   readable and the operator's report names it.
3. **What do they gain if successful?** A balance in the dark.
4. **What is our defense, and what does it cost legitimate operation?** The marker is
   persisted and reported with the balance it holds; the adjudication is an explicit,
   audited operator decision. The cost is a marker table and a report.
5. **What is the residual risk, and is it acceptable?** The operator can still write a
   balance off. That is the operator's job and it is audited; RFC-0873 Rule F8 already
   says the same thing. The alternative — destroying the row — is worse, and the RFC
   rejects it explicitly.

### Decision 3 — Rule G8: the gate fails the build

1. **Who benefits from breaking it?** Anyone who wants to add a protocol with an
   asserted identity without the design conversation.
2. **What does it cost them?** An exemption with a reviewer, or a redesign.
3. **What do they gain if successful?** The defect returns, one protocol at a time.
4. **What is our defense, and what does it cost legitimate operation?** The gate scans
   the tree in CI; the cost is one lint run.
5. **What is the residual risk, and is it acceptable?** A field whose _name_ or
   _representation_ the gate does not recognise is invisible. The name set is a
   heuristic and the RFC says so, in §Implicit Assumptions Audit, rather than claiming
   the gate is complete.

## Economic Analysis

This RFC has no token economics of its own: it changes how an identity is established,
not who holds stake or what a role pays. The dual-stake model
(`docs/04-tokenomics/token-design.md`) is unchanged, and no role's stake requirement is
affected.

## Compatibility

**There is no compatibility burden, and this document states a clean break.** The tree
is **pre-production**: there is no deployment, no testnet, no generated DID, no stored
DID, and no artifact that holds an identity a deployment depends on. Nothing is owed a
compatibility guarantee, and this document specifies **no window, no dual-write period,
no dated retirement and no rollback analysis** — those are the right answers to a
deployment question, and answering it before the deployment exists buys nothing and
shapes the design around a problem the tree does not have. The house rule is
`docs/BLUEPRINT.md` §Compatibility ("Clean breaks").

- **The trait amendment is a breaking change, taken as one.** `CapabilitySigner::did()`
  returns `Option<WireDid>` instead of `String`, and every consumer that must handle a
  signer with no identity is changed in the same effort. The tree's own precedent is
  the capability bundle's V2 envelope, which was introduced and whose V1 was deleted in
  the same effort.
- **The type and the proof are new surfaces.** There is nothing to be compatible with:
  no wire form carries a `DerivedIdentity` yet, and the proof's wire form is RFC-0975's
  to define when the protocols carry it.
- **The gate's baseline is the tree's current inventory.** It is baselined on the sites
  RFC-0975's missions migrate, it may only shrink, and it fails on anything new from
  the day it lands.

### Forward-engineering guidance — what the production scenario will need

This is the part the pre-production period is for. It is **guidance, not an
obligation**: no phase below depends on it, and nothing in the tree implements it yet.
It is written down so that the deployment scenario is a solved problem when it
arrives, and so that the design does not preclude the answer.

1. **The rollout mechanism will be the payload kind.** A payload kind identifies a
   message type; under a fleet, a **shape change gets a new kind id** — the kind is
   the version — and the old kind is retired after the fleet moves. A node that does
   not implement a kind refuses it (the dispatcher fails closed on an unknown
   discriminator), so a new kind is refused cleanly by an old node, which is the
   property a rollout needs.
2. **The dual-write hazard is real and is already named.** If a rollout ever carries
   two shapes at once, a holder can be written under two spellings — the one the old
   path produces and the one the new path derives — which RFC-0873 Rule F9 forbids.
   The tree's artifact already has the mechanism to catch it: the spend ledger's
   migration is guarded by the **row count**, so a row written under the old path
   changes the count and the two-spellings detection re-runs at the next open.
3. **A rollback is invisible to the wire.** The wire carries no version field, so a
   node rolled back to an older release understands the older shape again. When a
   fleet exists, the answer will be either a **minimum version rule** at the boundary
   or a **shape-version field** in the payload — a question for the RFC that faces it,
   and not answered here.

## Test Vectors

### TV-0976-1 — the handle derives the canonical DID

The identity built from a key holds the same DID as RFC-0873's TV-0873-1 for that key.

### TV-0976-2 — an identity cannot be built from a DID

There is no constructor that takes a DID string. The type makes the mistake
unrepresentable rather than merely discouraged.

### TV-0976-3 — a proof binds its context

A proof made for one context does not verify in another, and a proof made by another
key does not verify at all.

### TV-0976-4 — a key of the wrong width has no identity

The constructor takes 32 bytes, and a runtime path that receives a key of another width
refuses. `CapabilitySigner::did()` returns `None` for such a key, and no DID is
fabricated.

### TV-0976-5 — the unverified marker survives a reopen

The marker is persisted: the artifact is closed and reopened, the record is still
marked, is excluded from the verified aggregate, and the total it holds is reported.

### TV-0976-6 — the proof body is byte-exact

The body's bytes are pinned, not merely its properties: the DCS encoding of a fixed
purpose, context and key is a fixed byte string, and a vector that carries the
expected bytes pins the encoding against a second implementation that "also uses DCS"
but orders its fields differently.

### TV-0976-7 — the gate rejects an asserted identity field

A fixture protocol type with a `holder_did: String` field is a gate finding; the
exempted envelope field is not. The gate's own scan of the tree is the second half of
this vector, and a finding that is neither baselined nor exempted fails the build.

## Alternatives Considered

| Approach                                                       | Pros                                                                                                                   | Cons                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A wire-format tag** (RFC-0873 FW-1)                          | makes the canonical and signature forms distinguishable from the bytes; every reader can then classify a spelling      | changes the canonical form's bytes, so every stored DID in the tree moves and a second canonical spelling exists in flight — the exact hazard RFC-0873 exists to close. And a tag invalidates every **signed artifact** that embeds a canonical DID: the agent manifests, the role bindings, the ZK roots. Those cannot be re-signed without re-signing the tree, so the tag's cost is not one migration but every signature in it. **Rejected**: with derivation mandatory, no boundary has to classify a spelling — and the closure is revisited if a boundary ever must |
| **Make the signature form the canonical form**                 | one form, and it carries the key, so a DID is key-bearing                                                              | Rule F5 forbids treating a DID as key-bearing, and every stored DID moves again. It also loses the hash-based form's privacy: the signature form carries the key, so every identity string in the tree becomes a published key. **Rejected**                                                                                                                                                                                                                                                                                                                               |
| **Keep asserting, and accept the residual**                    | no protocol change, no migration                                                                                       | the residual is a balance split — money. **Rejected**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **Derive the identity, and gate the protocols** (chosen)       | the boundary's input becomes the thing it can check; the invalid state is unrepresentable; the mistake is unrepeatable | the gate has to be maintained                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| **Quarantine the unverifiable rows in a separate table**       | the unverified rows are unmistakably not identities                                                                    | a row moved out of the table is a row a presentation can no longer reach, and a balance that was reachable becomes unreachable. **Rejected** in favour of Rule G7: mark, keep, report                                                                                                                                                                                                                                                                                                                                                                                      |
| **Derive only where the key is available, and leave the rest** | a smaller change                                                                                                       | the tree keeps the pattern in the places it could not be closed, which is how the pattern returned after RFC-0873 stated the rule. **Rejected**                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **The type discipline without the gate**                       | no lint to maintain, no exception list to keep honest                                                                  | the tree grows the next asserted identity under a name the scan does not recognise, and the discipline decays one field at a time. **Rejected**: the gate is what makes the type discipline hold across the tree's boundaries rather than only where a reviewer looked                                                                                                                                                                                                                                                                                                     |

## Implementation Phases

Each phase below **is** a claimable mission — a mission is created when its RFC is
Accepted (BLUEPRINT §Mission Lifecycle), and this RFC is Accepted. The phase identifiers
(`0976a` and onward) name the phases the missions take.

| Phase   | Mission                                                           | State   |
| ------- | ----------------------------------------------------------------- | ------- |
| `0976a` | `missions/claimed/0976a-derived-identity-and-key-holder-proof.md` | Claimed |
| `0976b` | `missions/claimed/0976b-asserted-identity-gate.md`                | Claimed |
| `0976c` | `missions/claimed/0976c-unverified-identity-marker.md`            | Claimed |
| `0976d` | `missions/claimed/0976d-rfc-0873-amendments.md`                   | Claimed |
| `0976e` | `missions/claimed/0976e-wallet-index-marks-the-doubtful.md`       | Claimed |

### Phase 1 — the primitive

Phase `0976a`: the derived identity, the authenticated identity, the key-holder proof,
the canonical body, the unverified marker, and the `Option<WireDid>` amendment of
`CapabilitySigner::did()` — the retirement of the wallet's `Did(String)` wrapper
included. Acceptance: TV-0976-1, -2, -3, -4, -6.

### Phase 2 — the gate

Phase `0976b`: the gate script (`scripts/lint-asserted-identity.py`), the exception
file (`scripts/lint-asserted-identity-exemptions.toml`), and the CI wiring. Acceptance:
TV-0976-7, and the tree's existing asserted identity fields are each migrated or
exempted. **The gate ships before the migrations**: it is baselined on the tree's
current inventory, so it fails on anything new from the day it lands, and the baseline
holds the sites RFC-0975's missions migrate.

### Phase 3 — the marker

Phase `0976c`: the unverified marker's persistence and the operator report. Acceptance:
TV-0976-5. **The phase lands with the first data that needs it**: there is no stored
DID today, so the marker is implemented and inert, and the classification it applies is
decided now so that the first data is handled by a rule rather than by an
improvisation.

### Phase 4 — the amendments

Phase `0976d`: this document's amendment set is applied to RFC-0873. The two sites
§Status names — §A1.1, which still named the retired hex form as the fallback DID
for a key that is not 32 bytes wide, and the non-32-byte-key row of the Implicit
Assumptions Audit — carry the replacement text this document states once. The
amended `CapabilitySigner::did()` contract is stated here, in §Data Structures, and
RFC-0873 refers to it rather than repeating it. **The code landed first**: phase
`0976a` returned `Option<WireDid>` and retired the fallback, and this phase brings
the published text onto it.

### Phase 5 — the wallet index

Phase `0976e`: the wallet index's migration marks what it cannot canonicalize. RFC-0873
§A6 aborted the whole migration over one doubtful record, which left **every** record
in the index under its legacy spelling — and the doubt was not even about an identity,
because a key of another width is not a holder identity at all (Rule G3). The index now
**marks** the record: it is kept, it keeps its spelling, it carries an RFC-0976
unverified marker in the index file, it is excluded from the verified set, and it is
reported. The migration aborts as a whole only on a row it cannot **read** — the rule
RFC-0873's §Data Migration Mechanism item 5 already states, and RFC-0975 amended.

**The protocols are not this document's phases.** The payloads that carry the key, the
ledger's write and drain APIs, the capability token, the revocation request and the
artifact migrations are RFC-0975's, and RFC-0975 requires this document.

## Key Files to Modify

| File                                             | Change                                                                           |
| ------------------------------------------------ | -------------------------------------------------------------------------------- |
| `crates/octo-ident/src/lib.rs`                   | the derived and authenticated identity types; the proof; the body's DCS encoding |
| `crates/octo-ident/src/registry.rs`              | the derivation helper used by the identity's constructor                         |
| `crates/octo-cap-macaroon/src/signer.rs`         | `CapabilitySigner::did()` returns `Option<WireDid>`                              |
| `crates/octo-wallet/src/identity_record.rs`      | the local `Did(String)` wrapper is retired in favour of the derived identity     |
| `scripts/lint-asserted-identity.py`              | the gate                                                                         |
| `scripts/lint-asserted-identity-exemptions.toml` | the reviewed exception list and the amnesty records                              |
| `scripts/lint-asserted-identity-baseline.txt`    | the shrinking baseline of sites RFC-0975's missions migrate                      |
| `.github/workflows/lint.yml`                     | the gate's CI step                                                               |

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
- **The wire-format tag, revisited.** This document closes RFC-0873 FW-1 as not needed,
  because derivation removes the need to classify a spelling. That closure holds
  **while every boundary that must classify holds the key**. If a boundary ever needs
  to classify a spelling from the bytes alone — a boundary that receives a DID and
  never a key, and must nevertheless decide whether to record it — the tag is the
  answer, and the closure is revisited then. The closure is a statement about the
  design's shape, not a permanent bar on the tag.
- **A version field on the wire.** The wire carries no version field today, and the
  payload kind is the version. When a fleet exists, a rollback is invisible to the
  wire, and the answer will be either a minimum version rule at the boundary or a
  shape-version field in the payload. The guidance is written down in §Compatibility;
  the implementation belongs to the RFC that faces the deployment.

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
load-bearing alone, and this document names both because the tree needs both.

**And this document is deliberately half of the work.** The type discipline and the
gate protect the tree from the day they land, at a price of one library and one lint.
The expensive half — the protocols that carry the key, and the migrations that move
the tree's existing sites — is RFC-0975, and it can be claimed, scheduled and
re-scoped on its own.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-27 | Initial draft. The **substrate half** of the identity-derivation work, split from RFC-0975 after the devil's advocate's second-round case that the type discipline and the gate are cheap and protective while the key travel is expensive and blast-heavy. Defines the derived identity (key + computed DID, with no `from_did`), the authenticated identity (derived + verified proof), the key-holder proof over a DCS body that binds the purpose, the request digest and the identity, the unverified marker, and the gate that fails the build with a reviewed exception list and a shrinking baseline. Amends RFC-0873 §A1.1 — the fallback DID is retired and `CapabilitySigner::did()` returns `Option<WireDid>` — and the non-32-byte-key row of RFC-0873's Implicit Assumptions Audit. No other RFC is amended: Rule F5, Rule F8 and §Data Migration Mechanism are RFC-0975's. The proof carries no epoch, because the tree has no authority epoch for an identity and the only `Epoch` it has is clock-derived; the context is the digest of the request the proof authorizes, so a proof is valid for exactly one request. The gate's scope is derived from the workspace manifest, the baseline may only shrink, and the tree's four string-carrying identity types are named rather than claimed to be one. |
| 0.2     | 2026-11-28 | **Promoted to Accepted.** The **substrate half** of the identity-derivation work, split from RFC-0975 after the devil's advocate's second-round case that the type discipline and the gate are cheap and protective while the key travel is expensive and blast-heavy. It carries the derived identity, the authenticated identity, the key-holder proof over its DCS body, the canonical body, the unverified marker, the `Option<WireDid>` amendment that retires RFC-0873's fallback DID, the gate, and the substrate's rules G1 to G9. Promoted on the maintainer's instruction; **one** maintainer approval is recorded here, and the second approval the house process asks for is outstanding and is to be recorded by the organisation account. Status header updated; file moved via `git mv` to `rfcs/accepted/networking/`. The three phases became missions `0976a` to `0976c`, all claimed, and the phase table above names them.                                                                                                                                                                                                                                                                                                                                                                             |
| 0.3     | 2026-11-28 | **Amended in place while Accepted.** The canonical body's purpose field is amended: it was published as `dcs_serialize_string(purpose)`, which contradicted RFC-0009 §Domain separation — a 16-byte identifier's signable form is its **raw bytes**, not its 36-character textual form — and which did not compile against the type this document itself declares, since a `ProofPurpose` is not a `&str`. The implementation landed the raw form; the published text is brought into line, because the text is the oracle. The replacement is `dcs_serialize_bytes(purpose.as_bytes())`, and TV-0976-6 pins the amended body byte-exactly. No other site is amended: the body's structure, the domain prefix, the algorithm binding, the three bindings, the absence of an epoch and the absence of a timestamp are unchanged. The amendment set is stated once, in §Status, with the replacement text.                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 0.4     | 2026-11-28 | **The amendment set is applied, and the fourth phase is named.** The two sites this document's §Status names in RFC-0873 carry the replacement text: §A1.1 loses the fallback DID and states that a key that is not 32 bytes wide has no canonical DID and none is fabricated, and the non-32-byte-key row of the Implicit Assumptions Audit states the residual rather than closing it. The amended `CapabilitySigner::did()` contract is stated here, in §Data Structures, and RFC-0873 refers to it. The phase table gains `0976d`, the mission that applies it. RFC-0873 is amended to v1.12 for this. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.5     | 2026-11-28 | **The amendment set gains two rows.** The wallet index's migration (RFC-0873 §A6) is amended: a record the migration cannot canonicalize is **marked** and the migration continues, and it aborts as a whole only on a row it cannot **read** — the rule RFC-0975's §Data Migration Mechanism item 5 already states. RFC-0873's error-handling table is amended with it: the record is marked, the migration continues, and the diagnostic names the marked record and the reason its identity could not be derived. The two rows close the gap where RFC-0873's §Data Migration Mechanism said _mark and continue_ while the wallet index still aborted. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

## Related RFCs

- RFC-0873 (Networking): DID String Forms and Migration — the two forms and the
  canonical derivation this document builds on
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the discrimination
  mechanism this document does not need
- RFC-0975 (Networking): The Key Travels — the protocol half; it requires this document
- RFC-0126 (Numeric): Deterministic Serialization — the DCS encoding of the proof body
- RFC-0009 (Process): Identity Evolution — the algorithm registry this document uses
