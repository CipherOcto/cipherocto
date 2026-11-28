# RFC-0975 (Networking): The Identity Is Derived — Key Holders Carry Keys, Boundaries Derive

> **Status:** Draft. The specification is complete; the implementation lands with the missions named in §Implementation Phases. The RFC is written at Draft because **the design** is what this round has to settle: RFC-0873 states the requirement and defers the mechanism, and the deferral has now cost two artifacts a stored identity that nobody can verify.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

Draft (v0.1). **Amends RFC-0873 §A1.1, Rule F5, Rule F8, §Future Work (FW-4) and
§Implicit Assumptions Audit; amends RFC-0874 §Data Structures** (the discrimination of
the DID forms is unchanged — this document changes what a boundary is _given_, not what
it can _read_); **amends RFC-0862 §No-DID-validation convention** (the spend ledger's
holder column is written from a derived identity).

No other RFC is amended. Where this document and RFC-0873 differ, this document governs
**the derivation of an identity** and RFC-0873 governs everything else about identity
forms.

**Why the amendment set is this one.** RFC-0873 §A1.1 is amended because it defines a
fallback DID for a key that is not 32 bytes wide — a _fabricated_ identity that no
boundary can verify and no key can re-derive. RFC-0873 Rule F5 is amended because it
defers the paid-query path's holder derivation to "the RFC that changes that payload";
this is that RFC, and the deferral sentence is replaced by the derivation it waits for.
Rule F8 is amended only to add the case it could not reach — a boundary that is _given_
the key has nothing left to guess. RFC-0873 FW-4 is closed. RFC-0874 is amended only to
record that the discrimination it specifies is no longer load-bearing for new protocols.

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
holder — because **no protocol carries the holder's key**. The mint request carries a
`holder_did` string; the paid-query payload carries no holder at all; the capability
token carries the issuer's key and not the holder's.

This RFC closes that gap structurally, in three parts. **First**, it defines the
**derived identity**: a `CanonicalIdentity` that pairs a holder's 32-byte public key with
the DID _computed_ from it, so that the two can never disagree — the constructor takes a
key and nothing else, and the DID is derived, never asserted. **Second**, it defines the
**key-holder proof**: the holder's signature over a domain-separated body that binds the
derived identity to the protocol context it is being used in, so a proof is neither
transferable nor replayable into another context. **Third**, it makes the mistake
**unrepeatable**: a gate fails the build when a protocol schema carries an asserted
identity string, with an explicit, reviewed exemption list for the one case the RFCs
permit (an envelope's signature-form signer field, which is a signed artifact and cannot
be re-signed).

The result is that a boundary either **holds the key** and derives the identity, or
**holds no key** and treats the value as unverified and says so. There is no third
state in which a boundary stores an identity it cannot verify, and no protocol in which
that state is expressible.

## Dependencies

**Requires:**

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — the
  identity form, Rules F1–F11, and the migration mechanism this document reuses
- RFC-0874 (Networking): The DID Forms Are Told Apart by Shape — the discrimination of
  the DID forms, which this document does not change
- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical derivation
  (A1 of RFC-0873 delegates to it)

**Optional:**

- RFC-0875 (Networking): The Node Envelope Path Runs the Dispatcher Check Set — the
  envelope's signer fields, which Rule G6 leaves alone
- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — the
  recipient rule, which is a _routing_ rule and not an identity assertion
- RFC-0957 (Economics): Capability Token Format — the mint request this document amends
- RFC-0862 (Networking): Writer Election Bootstrap — the spend ledger's holder column
- RFC-0968 (Economics): Reputation Registry — the one subsystem whose subject is a
  reputation identifier, not an identity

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
  report** the value as unverified. This is a named transfer: the responsibility to
  verify a peer's identity belongs to the transport's own handshake, not to a local
  address book.
- **The reputation identifier is a subject, not an identity.** RFC-0968's identifier is
  not a key's DID and this document does not change it.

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

#### The derived identity

```rust
/// A holder's identity: a public key and the canonical DID derived from it.
///
/// The DID is **not** a field a caller can set. It is computed from the key
/// at construction, so a `CanonicalIdentity` cannot carry a DID that
/// contradicts its key, and there is no code path that builds one from a
/// string.
///
/// The key is 32 bytes by type. A key of another width has **no** identity
/// form (RFC-0873 §A1.1 is amended by this document), and the type says so
/// rather than fabricating a DID for it.
pub struct CanonicalIdentity {
    public_key: [u8; 32],
    did: WireDid,
}

impl CanonicalIdentity {
    /// Derive the identity from a holder's public key.
    pub fn from_public_key(public_key: [u8; 32]) -> Self;

    /// The canonical DID — computed, never asserted.
    pub fn did(&self) -> &WireDid;

    /// The holder's public key.
    pub fn public_key(&self) -> &[u8; 32];

    /// Verify a key-holder proof over a canonical body for this identity.
    pub fn verify_proof(&self, body: &[u8], proof: &IdentityProof) -> Result<(), IdentityError>;
}
```

There is deliberately **no** `CanonicalIdentity::from_did`. A canonical DID is a hash and
cannot yield the key it was minted from (RFC-0873 Rule F5 forbids treating a DID as
key-bearing), so an identity cannot be built from a DID string — only from a key.

#### The key-holder proof

```rust
/// The identifier of a signature algorithm.
///
/// A typed discriminator with a registry, not a Rust enum: a new
/// signature algorithm is a registration, not a central edit
/// (RFC-0965's extension model). The registry maps the identifier to a
/// verifier; an unregistered identifier is refused rather than assumed
/// to be the default algorithm.
pub struct SignatureAlgorithmId(pub [u8; 16]);

/// The holder's signature over a canonical body.
pub struct IdentityProof {
    pub algorithm: SignatureAlgorithmId,
    pub signature: Vec<u8>,
}
```

#### The canonical body

```
identity_proof_body(purpose, context, identity) =
    b"cipherocto/identity-proof/v1" ‖ canonical_json({
        "purpose": purpose,        # "mint" | "paid-query" | "role-select" | ...
        "context": context,        # protocol-specific binding
        "subject": identity.did(), # the DERIVED canonical DID
        "public_key": hex(identity.public_key()),
    })
```

The body embeds the **derived** DID, so a proof is bound to the identity it was made
for, and the purpose and context, so it cannot be replayed into another use. The body
carries **no timestamp**: a proof's validity is bound to its context, not to a clock, so
no boundary's decision depends on the time source (see §Implicit Assumptions Audit).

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

#### B2 — derive the identity from a request

```
identity_from_request(request) -> CanonicalIdentity:
    key = request.holder_public_key            # a [u8; 32] in the request
    identity = derive(key)
    if request carries an asserted identity echo:
        if echo != identity.did():
            refuse: the asserted value disagrees with the derived one
    return identity
```

The echo is compared and discarded. It is never stored, and it is never the value a
downstream boundary reads.

#### B3 — verify a key-holder proof

```
verify(identity, purpose, context, proof) -> Result:
    body = identity_proof_body(purpose, context, identity)
    return identity.verify_proof(body, proof)
```

The verification is over the **recomputed** body, so a proof made for one context does
not verify in another, and a proof made by another key does not verify at all.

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

- **Rule G1 — an identity is derived, never asserted.** A protocol MUST NOT carry an
  asserted identity string for an actor whose key the protocol verifies. It carries the
  actor's public key, and the receiver derives the canonical DID from it (B2).
- **Rule G2 — the handle is the only identity type.** A boundary that stores or compares
  an identity MUST use the derived identity, or the canonical DID derived from it. A
  string in an identity field is a defect, and the gate reports it.
- **Rule G3 — 32 bytes, or no identity.** A key that is not 32 bytes has no identity
  form. A component that holds such a key MUST NOT fabricate one. RFC-0873 §A1.1's
  fallback DID is **retired** by this rule.
- **Rule G4 — a proof binds its context.** A key-holder proof is valid only for the
  purpose and context it was made for, and only for the key that made it.
- **Rule G5 — an asserted value may travel only as a non-authoritative echo.** If a
  protocol retains an identity field for compatibility, it is a display field: the
  receiver MUST derive the identity from the key, MUST refuse a disagreement, and MUST
  NOT store the asserted value.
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
  asserted identity string that is not exempted. The exemption list is reviewed.

### Protocol Obligations

| Protocol                               | today                                                      | after this RFC                                                                                                                                                                          |
| -------------------------------------- | ---------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the mint request                       | `holder_did: String` asserted by the requester             | `holder_public_key: [u8; 32]` plus a key-holder proof over the request body; the wallet derives the identity (B2). The asserted `holder_did` becomes a non-authoritative echo (Rule G5) |
| the paid-query payload (RFC-0873 FW-4) | no holder at all; the handler takes a caller-supplied hint | the holder's key and proof travel in the payload; the ledger's holder column is written from the derived identity                                                                       |
| the capability token                   | `holder_did: String`                                       | the holder field is the derived identity; the token's **issuer** envelope keeps the signature form (Rule G6)                                                                            |
| the role-binding body                  | `operator_did` asserted                                    | unchanged — RFC-0873 Rule F5 already takes the operator key from the signer                                                                                                             |
| the attestation envelope and receipt   | `signer_did` (signature form) in the envelope              | unchanged in the envelope (Rule G6); the receipt's `signer_did` is the derived identity                                                                                                 |
| the spend ledger row                   | `holder_did` primary key, written from a hint              | written from a derived identity; the read path compares canonically; a row whose holder is unverifiable is marked (Rule G7)                                                             |
| the wallet's agent registry            | `holder_did` rewritten from the index key                  | unchanged — the rewrite already derives from the wallet's own key                                                                                                                       |
| the mesh peer table                    | `peer_did` asserted by the operator                        | **out of scope by design** — a peer is a subject, not an identity to verify; the table keeps the permissive rule and reports the value as unverified                                    |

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
hash and an encode, the body is a canonical JSON encoding, the verification is a
signature check, and the classification of a record is a comparison against a derived
value. No operation reads a clock, a random source, or an environment variable. The
proof's validity is bound to its context rather than to a timestamp, so a verifier's
decision does not depend on the time source — the one thing that makes a proof a
deterministic input to a consensus-adjacent path.

### RFC-0008 Execution Class Mapping

| Operation                        | Execution class | Notes                                 |
| -------------------------------- | --------------- | ------------------------------------- |
| Identity derivation              | deterministic   | pure function of the key              |
| Proof body construction          | deterministic   | canonical JSON over a fixed field set |
| Proof verification               | deterministic   | one signature check                   |
| Request identity resolution      | deterministic   | derivation plus one comparison        |
| Unverified-record classification | deterministic   | a comparison against a derived value  |
| The gate                         | deterministic   | a scan of the tree, run in CI         |

### Error Handling

| Condition                                                         | Surface                                                                | Behaviour                                                                                                                    |
| ----------------------------------------------------------------- | ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| A request asserts an identity that disagrees with the derived one | `IdentityError::AssertedIdentityDisagrees`                             | refused; the diagnostic names both values; the asserted value is never stored                                                |
| A request carries no key                                          | `IdentityError::NoKeySupplied`                                         | refused                                                                                                                      |
| A key is not 32 bytes wide                                        | the type makes it impossible; a runtime path that receives one refuses | refused                                                                                                                      |
| A proof does not verify                                           | `IdentityError::ProofInvalid`                                          | refused; the diagnostic does not distinguish "wrong key" from "wrong context" (the two are the same failure to the verifier) |
| A proof verifies in another context                               | `IdentityError::ProofInvalid`                                          | refused — the body is recomputed, so a context mismatch is a verification failure                                            |
| A stored identity cannot be derived                               | the artifact's marker set                                              | the record is kept and marked; the operator is told; the balance is excluded from verified aggregates                        |
| An asserted identity string in a protocol schema                  | the gate                                                               | the build fails                                                                                                              |

A generic "does not match" is the failure mode this family exists to remove, so every
diagnostic names the two values it compared.

## Performance Targets

| Metric                      | Target  | Rationale                                                           |
| --------------------------- | ------- | ------------------------------------------------------------------- |
| Identity derivation         | ≤ 1 µs  | one BLAKE3 hash plus one base58btc encode — unchanged from RFC-0873 |
| Proof body construction     | ≤ 5 µs  | one canonical JSON encoding plus one hash                           |
| Proof verification          | ≤ 50 µs | one Ed25519 verification                                            |
| The gate                    | ≤ 2 s   | a scan of the protocol schema crates, run in CI                     |
| Request identity resolution | ≤ 1 µs  | derivation plus one string comparison                               |

No hot path gains more than one hash. The **wire shape** of the existing payloads is
unchanged except for the fields this RFC adds, which are additive.

## Implicit Assumptions Audit

| Assumption                                                                                   | Where Relied Upon                | Blast Radius if False                                                                                          | Mitigation / Status                                                                                                                                                                                                                        |
| -------------------------------------------------------------------------------------------- | -------------------------------- | -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Operator trust** — the adjudicator resolves an unverified record honestly                  | B4, Rule G7                      | a holder's balance is written off that it was owed                                                             | **accepted risk** — the adjudication record is audited, and the operator is the same trust domain as every other operator action in the tree; closure deadline: the audit trail ships with the adjudication mission                        |
| **Identity stability** — a holder's key is stable, so the identity derived from it is stable | B1, Rule G1                      | a key rotation changes the identity, and every artifact keyed by the old identity needs the RFC-0873 migration | the tree's rotation events already name a successor; the derivation follows the key, so the rotation path is the one place the identity legitimately moves                                                                                 |
| **Upgrade safety** — not every node carries the key in the same release                      | the mint and paid-query payloads | a mixed-version network has nodes that cannot derive, and nodes that can                                       | the compatibility window: the payload carries the key **additively** beside the old hint for one release; the new node prefers the key and refuses a disagreement, the old node ignores the key; the key field is removed after the window |
| **Time source** — no operation depends on wall-clock time                                    | B3, the proof body               | a proof's validity would expire on a skewed clock, or never expire                                             | **not assumed** — the proof binds its context, not a timestamp; the only timestamp in the design is the marker's observation time, which is informational                                                                                  |
| **Network partition** — the key travels with the request                                     | the mint and paid-query payloads | a partition strands the request, but no state is split by it                                                   | **not assumed** — the protocols are request/response and hold no cross-partition state                                                                                                                                                     |
| **Configuration** — the gate's exemption list is kept honest                                 | Rule G8                          | the gate passes because the exemptions grew, and the pattern returns                                           | every exemption carries a reviewer and a date; an exemption without a reviewer is a finding                                                                                                                                                |
| **Platform trust** — no external platform is trusted with an identity                        | the whole design                 | n/a                                                                                                            | **not assumed**                                                                                                                                                                                                                            |
| **Resource availability** — the derivation is a hash, not a lookup                           | B1                               | n/a                                                                                                            | **not assumed**                                                                                                                                                                                                                            |
| The holder's key is 32 bytes (Ed25519)                                                       | Rule G3                          | a holder on another curve has no identity form                                                                 | **residual, stated** — the type refuses it and the RFC says so; a future curve is a new derivation, not a fallback                                                                                                                         |
| The protocols that carry a key are the ones that verify it                                   | Rule G1                          | a protocol carries a key it never verifies, which is inert but misleading                                      | the gate's finding is on the _string_ field, so a key field that is unused is visible in review, not automatically in the gate                                                                                                             |

## Security Considerations

- **Consensus attacks** — none. No operation in this RFC is consensus-critical; the
  derivation is a pure function and the proof is an input to a boundary's decision.
- **Economic exploits** — the exploit this family was written against is the _balance
  split_: one holder, two spellings, two budgets. Rule G1 closes the door at the source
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

| Threat                                                  | Impact                                                                              | Mitigation                                                                                                                                                                                     |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A caller asserts an identity and the receiver stores it | an unverifiable identity in a primary key — the split this family exists to prevent | Rule G1, Rule G2, Rule G5, and the gate (Rule G8)                                                                                                                                              |
| A caller supplies a key it does not hold                | the derived identity names a party who cannot act as it                             | the key-holder proof (Rule G4): the boundary verifies possession before it acts                                                                                                                |
| A proof is replayed into another context                | a capability minted for one chain is used on another                                | the body binds the purpose and the context; the body is recomputed                                                                                                                             |
| A proof is replayed later for the same context          | an old proof is used after the holder's authority changed                           | the context carries the authority's own epoch or capability id; the body binds it                                                                                                              |
| A stored identity is silently dropped                   | a balance is destroyed                                                              | Rule G7: the record is kept and marked; only an explicit adjudication writes it off                                                                                                            |
| An exemption grows until the gate is meaningless        | the pattern returns through the gate                                                | every exemption carries a reviewer and a date; the exemption list is reviewed with the RFC                                                                                                     |
| A new protocol is added with an asserted identity       | the defect returns                                                                  | the gate scans the protocol schema crates, and the tree's layout is the gate's scope — a crate outside the scope is a **gate scope finding**, and the scope is reviewed with the tree's layout |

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

### Decision 3 — Rule G8: the gate fails the build

1. **Who benefits from breaking it?** Anyone who wants to add a protocol with an
   asserted identity without the design conversation.
2. **What does it cost them?** An exemption with a reviewer, or a redesign.
3. **What do they gain if successful?** The defect returns, one protocol at a time.
4. **What is our defense, and what does it cost legitimate operation?** The gate scans
   the tree in CI; the cost is one lint run.
5. **What is the residual risk, and is it acceptable?** A crate outside the gate's
   scope is unscanned. That is a **scope** risk, and the mitigation is that the scope
   is reviewed with the tree's layout and the finding is reported when a crate lands
   outside it.

## Economic Analysis

This RFC has no token economics of its own: it changes how an identity is established,
not who holds stake or what a role pays. The dual-stake model
(`docs/04-tokenomics/token-design.md`) is unchanged, and no role's stake requirement is
affected.

## Compatibility

- **The mint request** gains `holder_public_key` and the holder's proof. The existing
  `holder_did` field is **deprecated**, retained for one release as a non-authoritative
  echo (Rule G5) and then removed. A node on the old release ignores the new fields; a
  node on the new release requires the key, and refuses a disagreement.
- **The paid-query payload** gains the holder's key and proof **additively**. During the
  compatibility window the old payload is still served, and the ledger keeps RFC-0862's
  current behaviour of marking what it cannot derive (Rule G7) instead of refusing it.
  After the window, the unverified path is refused.
- **The capability token** is unchanged on the wire: its holder field already holds a
  canonical DID, and its issuer envelope keeps the signature form (Rule G6).
- **The attestation** is unchanged on the wire for the same reason.
- **The spend ledger's schema** does not change; the marker is a new table. RFC-0862's
  §No-DID-validation convention is amended to say that the holder column is written from
  a derived identity, and that an unverifiable row is marked rather than kept silently.
- **The stored artifacts** are migrated by the RFC-0873 mechanism, with the
  classification this RFC adds (B5): rewrite what derives, mark what does not.
- **The gate** fails the build for any new asserted identity field. The existing tree's
  asserted fields are the gate's first finding set, and each is either migrated by the
  missions or exempted with a reason.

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

### TV-0975-6 — a key of the wrong width has no identity

The constructor takes 32 bytes, and a runtime path that receives a key of another width
refuses rather than fabricating a DID (RFC-0873 §A1.1, amended).

### TV-0975-7 — the unverified marker survives a reopen

A record whose stored identity cannot be derived is marked, is still marked after the
artifact is closed and reopened, is excluded from the verified aggregate, and the total
it holds is reported.

### TV-0975-8 — the gate rejects an asserted identity field

A fixture protocol type with a `holder_did: String` field is a gate finding; the
exempted envelope field is not. The gate's own scan of the tree is the second half of
the vector: it names the sites the missions migrate, and it names nothing else.

## Alternatives Considered

| Approach                                                       | Pros                                                                                                                   | Cons                                                                                                                                                                                                                                                    |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A wire-format tag** (RFC-0873 FW-1)                          | makes the canonical and signature forms distinguishable from the bytes; every reader can then classify a spelling      | changes the canonical form's bytes, so every stored DID in the tree moves and a second canonical spelling exists in flight — the exact hazard RFC-0873 exists to close. **Rejected**: with derivation mandatory, no boundary has to classify a spelling |
| **Make the signature form the canonical form**                 | one form, and it carries the key, so a DID is key-bearing                                                              | Rule F5 forbids treating a DID as key-bearing, and every stored DID moves again. **Rejected**                                                                                                                                                           |
| **Keep asserting, and accept the residual**                    | no protocol change, no migration                                                                                       | the residual is a balance split — money. **Rejected**                                                                                                                                                                                                   |
| **Derive the identity, and gate the protocols** (chosen)       | the boundary's input becomes the thing it can check; the invalid state is unrepresentable; the mistake is unrepeatable | the protocols change, and the gate has to be maintained                                                                                                                                                                                                 |
| **Quarantine the unverifiable rows in a separate table**       | the unverified rows are unmistakably not identities                                                                    | a row moved out of the table is a row a presentation can no longer reach, and a balance that was reachable becomes unreachable. **Rejected** in favour of Rule G7: mark, keep, report                                                                   |
| **Derive only where the key is available, and leave the rest** | a smaller change                                                                                                       | the tree keeps the pattern in the places it could not be closed, which is how the pattern returned after RFC-0873 stated the rule. **Rejected**                                                                                                         |

## Implementation Phases

Each phase below becomes a **claimable mission** when this RFC is Accepted — a mission
is created when its RFC is Accepted (BLUEPRINT §Mission Lifecycle), and this RFC is
Draft. The phase identifiers (`0975a` and onward) name the phases so the missions can
take them, and they are referenced from the gate's baseline, which records the two
sites the protocol phases migrate.

### Phase 1 — the primitive

Phase `0975a`: the derived identity, the key-holder proof, the canonical body, and the
signature-algorithm registry, in the identity substrate. Acceptance: TV-0975-1, -2, -3,
-6.

### Phase 2 — the gate

Phase `0975b`: the gate script (`scripts/lint-asserted-identity.py`), the exemption
file (`scripts/lint-asserted-identity-exemptions.toml`), and the CI wiring. Acceptance:
TV-0975-8, and the tree's existing asserted identity fields are each migrated or
exempted. **The gate ships before the migrations**: it is baselined on the tree's
current inventory, so it fails on anything new from the day it lands.

### Phase 3 — the protocols

Phase `0975c`: the mint request carries the holder's key and proof; the wallet derives
the identity; the asserted field becomes an echo. Phase `0975d`: the paid-query
payload carries the holder's key and proof, closing RFC-0873 FW-4; the ledger's holder
column is written from the derived identity. Acceptance: TV-0975-4, -5.

### Phase 4 — the artifacts

Phase `0975e`: the registries' write paths take the key; the unverified marker is
persisted and reported; the ledger's convention is amended. Acceptance: TV-0975-7.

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
- **The peer table's verification.** The peer table is a contact list here. If the
  transport ever needs to verify a peer, the peer's key arrives with the handshake and
  the peer table becomes an identity boundary like any other.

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

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1     | 2026-11-27 | Initial draft. Defines the derived identity, the key-holder proof, the canonical body, the unverified marker and the gate; amends RFC-0873 §A1.1, Rule F5, Rule F8 and FW-4; amends RFC-0862's convention; closes RFC-0873 FW-1 as not needed, on the grounds that derivation removes the need to classify a spelling at all. |
