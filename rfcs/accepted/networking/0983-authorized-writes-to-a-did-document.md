---
title: "RFC-0983: Authorized Writes to a DID Document"
status: Accepted
version: 0.10.0
created: 2026-12-10
updated: 2026-12-18
authors:
  - CipherOcto Core Team
related:
  - RFC-0979 (Networking): Operational Key Derivation From a Root Identity Key
  - RFC-0975 (Networking): Derived Identity and Key-Holder Proof
  - RFC-0976 (Networking): Derived Identity and the Gate
  - RFC-0010 (Process): Canonical OctoID Identifier Codec
  - RFC-0009 (Process): Dual-format signature algorithms
  - RFC-0872 (Networking): Envelope construction
---

# RFC-0983: Authorized Writes to a DID Document

## Status

Accepted (2026-12-15), v0.10.0.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

Specify the authorization every document-content write to a DID document carries, so that an
identity's **root key** decides what its document may contain, and so that a
**derived operational key** can be published as a verification method and
subsequently admitted by a dispatcher.

RFC-0979 specifies a derivation whose output no dispatcher can admit: no path
publishes a verification method, nothing authorizes one to be added, and the
document carries no artifact that could carry an authorization. This RFC
specifies the missing surface. It adds a key-holder proof to the write path,
makes the **storage boundary** the enforcement point, gives a verification
method the provenance that RFC-0979's epoch discipline needs in order to be
checkable at all, and closes the two unauthenticated document-content write
paths, `register` and `register_in_chain`. The third write to a document row,
the identity-level `DidRegistry::revoke`, is recorded as a scoped exclusion
(§W4, Q7).

The proof reuses the existing construction — RFC-0976's `IdentityProof`,
`ProofPurpose` and `identity_proof_body`, RFC-0975's `resolve_actor` boundary,
and the landed `request_context` helper — with **no new cryptography and no
parallel abstraction**. What is new is the write contract and the checks that
contract obliges.

## Dependencies

**Requires:**

- RFC-0975 — the key-holder proof boundary and Rules P1, P2 and P3; its
  §Data Structures and §Algorithms delegate the proof's construction and
  verification to RFC-0976.
- RFC-0976 — the derived-identity rules and the proof's construction:
  `IdentityProof`, `ProofPurpose`, `identity_proof_body`, and B1, B2 and B3.
- RFC-0010 — the DID codec, the `DidDocument` and `VerificationMethod`
  definitions, and the `DidRegistry` and `DidRegistryError` definitions this RFC
  amends to the landed shapes (§Algorithms).
- RFC-0009 — the algorithm registry a proof's algorithm is dispatched through.

**Optional:**

- RFC-0979 — the derivation whose output this RFC makes publishable. This RFC
  is useful without it, and RFC-0979 is unusable without this RFC.

> **Dependency note.** RFC-0979 is a Draft. This RFC does not assume it is
> accepted, and does not depend on its derivation: the provenance a method
> carries is a `(purpose, epoch)` pair, and a method that is not a derived key
> carries none. The dependency runs the other way — RFC-0979's R3 is not
> satisfiable until this RFC's write path exists.

## Design Goals

| Goal | Target                                                                                | Metric                                                                                                                               |
| ---- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| G1   | No document-content write succeeds without the identity's root key                    | Zero successful unauthorized document-content writes in a test that forges one; `revoke` is a scoped exclusion (§W4, Q7)             |
| G2   | The enforcement point is the boundary that stores, not only the handler above it      | A direct `DidRegistry::register` call with `None` authorization is refused, and so is a direct `DidRegistry::register_in_chain` call |
| G3   | RFC-0979's epoch monotonicity is checkable from the document for every retained epoch | A write that regresses or resurrects an epoch is refused                                                                             |
| G4   | No write can persist a document that cannot subsequently be read                      | An over-bound write is refused rather than persisted                                                                                 |
| G5   | No new cryptographic construction                                                     | Zero new primitives; `IdentityProof` and `request_context` reused                                                                    |

## Motivation

### What is missing, measured

Seven facts, each read from source rather than from RFC-0979's account of them.

| #   | Fact                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Where                                                                                                                                              |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | `RegisterRequest` carries `canonical_did`, `public_key` and `revoked`, and **no key-holder proof**. `RevokeRequest` in the same module carries `revoker_public_key` and `revoker_proof: IdentityProof`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | `crates/octo-identity-resolver-node/src/handlers/registration.rs` §Request payload for `IDENTITY_REGISTER`, §Request payload for `IDENTITY_REVOKE` |
| F2  | `RegisterRequest::document()` builds its document with `..Default::default()`, so `verification_methods` is **always empty**. It is the only non-test producer of a `DidDocument` for registration inside the workspace                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | same module, §Construct the `DidDocument`                                                                                                          |
| F3  | `DidDocument` carries `public_key`, `revoked`, `service_endpoints`, `controllers`, `verification_methods` and `capability_delegations`. It has **no authorization, signature or proof field**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | `crates/octo-ident/src/registry.rs` §DID document                                                                                                  |
| F4  | `StoolapDidRegistry::register` checks only that `doc.public_key` equals the key passed, then rewrites all four rich columns **wholesale**. It calls no method-set validation                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | `crates/octo-ident-storage/src/did_registry.rs` §`impl DidRegistry for StoolapDidRegistry`                                                         |
| F5  | `check_key_binding` admits a signing key only when it is an **unrevoked verification method** of `from_did`'s document, and it runs only inside `if let Some(registry)`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | `crates/octo-protocol/src/dispatch.rs` §`check_key_binding`, §`verify_all`                                                                         |
| F6  | **No node crate attaches a registry.** The only two callers of `with_key_registry` are an integration-test target and the dispatcher's own test module                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | `crates/octo-protocol/src/dispatch.rs`, `crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs`                                           |
| F7  | **`DidRegistry` has three methods that write a document row, and the shipped storage overrides the two document-content write methods independently.** `register` and `register_in_chain` are separate trait items with separate bodies in `StoolapDidRegistry`: each re-derives the hash, re-encodes all four rich columns, re-runs the `SELECT` and re-checks `revoked`. The third, `revoke`, writes the identity-level `revoked` flag with no proof parameter and is outside this RFC's write contract (Q7). The trait's **default** `register_in_chain` forwards to `register`, so an implementation that overrides only `register` has one content write path — the shipped one does not | `crates/octo-ident/src/registry.rs` §`DidRegistry`, `crates/octo-ident-storage/src/did_registry.rs` §`impl DidRegistry for StoolapDidRegistry`     |

F7 is the fact this RFC's first revision missed, and it changes the shape of the
fix. A specification that names `register` as _the_ enforcement point leaves
`register_in_chain` as an unverified second door into the same table: a caller
that invokes it directly bypasses W1, W4, W5 and W7 entirely, because the
authorization parameter would be attached to the other method. **§W4.1 closes it
by requiring one enforcement body rather than two.**

`DidRegistry::revoke` is a third write to the row, but not a document-content
write: it sets the identity-level `revoked` flag from the key alone and carries
no proof. It is governed by the revocation proof path (`RevokeRequest`'s proof
under `cipherocto/identity-revoke/v1`), and a direct call to `DidRegistry::revoke`
bypasses that handler check. This RFC does not change `revoke`'s signature and
does not close that storage-boundary gap; Q7 records it as a scoped exclusion,
and neither W4 nor G1 is a claim about it.

F1 and F4 compose into the exposure: an identity's root public key is public, so
a caller who learns it satisfies `register`'s only check. RFC-0979 records that
the network path is not reachable today — `RegisterHandler::handle` refuses at
its coordinator step because every construction site passes
`write_coordinator: None` — so the exposure is a **direct local storage write**.
That narrowing does not reduce what this RFC must do: the authorization
artifact does not exist anywhere, at any boundary.

F2 and F5 compose into the uselessness: a key RFC-0979 derives cannot be
published, and therefore cannot be admitted. RFC-0979's own Q10 states the
composition.

### The gap this RFC found while drafting it

**An earlier revision said `VerificationMethod` has no field that can carry `key_epoch`.**
That is no longer the tree's state. The type carries
`derivation: Option<OperationalKeyProvenance>`, and `OperationalKeyProvenance`
carries `key_epoch: u64` — the field §W6 specifies has landed, alongside `id`,
`algorithm_id`, `public_key`, `revoked_at` and `custody`.

**What has not landed is the other half.** No path in the tree **produces** a
method that populates `derivation` (RFC-0979's Q5), and nothing authorizes one
to be added (RFC-0979's Q7). The gap is a producer and an authorization
artifact, not a field, and this RFC supplies the authorization artifact.

The obvious workaround does not work, and the reason is worth stating because
it is easy to assume otherwise. `VerificationMethodId` is a 16-byte UUIDv5
derived from a caller-supplied name, and **the derivation is not reversible**:
a verifier holding the id cannot recover the name, so an epoch encoded in the
name cannot be read back out. A method's id is therefore not a place to put an
epoch.

RFC-0979's R3 now records the same consequence: a `VerificationMethod` whose
`derivation` is `None` leaves the rule unverifiable for retained epochs too,
because nothing in the document says which epoch that method belongs to — a
verifier holding `{current, retired}` cannot order the two, and cannot tell
whether the current key is epoch 3 or epoch 9. That is exactly the state
`VerificationMethod::signature_validity()` reports as
`SignatureValidity::Undecidable` rather than guessing. RFC-0979 identifies the
provenance field as the missing carrier and records that no path populates it
(RFC-0979's Q5).

So publishing a method is not sufficient to make R3 satisfiable. The method has
to carry its provenance — which the type now carries — and this RFC specifies
what a writer MUST put in it (§W6) rather than leaving R3 unsatisfiable a second
time.

### Why this is a new RFC and not an amendment to RFC-0979

The two have different subjects. RFC-0979's subject is a **pure function** — a
labelled derivation with three byte-exact vectors, no state, no I/O, no clock.
This RFC's subject is an **authority boundary and a storage contract**: who may
write, what the write must carry, what the boundary must refuse, and what the
document must record for a later verifier.

An amendment would also invert the dependency. RFC-0979's R2 would have to gain
a third use of the root key (§W10), which makes RFC-0979 depend on a mechanism
it cannot define — the mechanism is the write path, and the write path is this
document. A Draft that must be amended by the thing it waits on is the shape
RFC-0979's Q5 already got wrong once by naming a mission as its carrier.

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer).** Every actor
> that affects correctness, security, accountability or consensus is named here
> with a stable identifier, an authority scope and a typed lifecycle.

### Roles

1. **Identity holder** — the party holding an identity's root private key. The
   only actor that may authorize a document-content write to that identity's document. Stable
   identifier: the canonical DID derived from the root public key. Assumed by
   whoever holds the key; not revocable by any other role in this RFC.
2. **Publisher** — the party that submits a write request. Carries the holder's
   root public key and a proof made by the root key. In the ordinary case the
   publisher **is** the holder; the role is separated because RFC-0975's
   Decision 2 records the same shape for the mint request, where a third party
   may carry a holder-signed proof. This RFC does not decide whether a
   third-party publisher is permitted — see §Open Questions Q4.
3. **Resolver node boundary** — `RegisterHandler`, which parses the request,
   verifies the proof, derives the identity, refuses a mismatch, and mediates
   through the write coordinator.
4. **Storage boundary** — the write path of `DidRegistry`. The enforcement
   point. `DidRegistry` exposes **two document-content** write methods (F7), and
   §W4.1 requires them to share **one** enforcement body: it re-verifies the
   proof, validates the method set, enforces the epoch rules and persists. The
   identity-level `DidRegistry::revoke` is outside this contract (§W4, Q7).
5. **Dispatcher** — `check_key_binding`. Reads a stored document and decides
   admission. Does **not** re-verify authorization; §W8 states why, and what it
   costs.
6. **Write coordinator** — mediates cross-instance writes. Its own authority is
   RFC-0862's and is out of scope here; §Out-of-scope roles.

### Authorities

| Action                                                       | Granting role     | Scope               | Expiry               | Audit trail                                         |
| ------------------------------------------------------------ | ----------------- | ------------------- | -------------------- | --------------------------------------------------- |
| Authorize a document-content write to an identity's document | Identity holder   | write, own document | permanent, key-bound | the proof itself, plus the persisted document       |
| Verify a write's authorization                               | Storage boundary  | none — it verifies  | stateless            | the refusal, which names the identity and the check |
| Admit a signer                                               | Dispatcher        | none — it reads     | stateless            | the `SignerBinding` variant returned                |
| Mediate a write across instances                             | Write coordinator | write, one shard    | election-bounded     | the WAL append                                      |

### Role transitions

| Transition                | Trigger                             | Deterministic? | Side effects                        | Signing requirement         |
| ------------------------- | ----------------------------------- | -------------- | ----------------------------------- | --------------------------- |
| Holder authorizes a write | a document state is chosen          | yes            | none until the write lands          | root key, over the document |
| Document is persisted     | either content write method accepts | yes            | the four rich columns are rewritten | already discharged          |
| Method is retired         | a write marks `revoked_at`          | yes            | the method stops being admitted     | root key, over the document |
| Epoch is retired          | a write omits or revokes a method   | yes            | the epoch leaves the document       | root key, over the document |

There is no transition that grants a second party authority over an identity's
document content, and no role that may write document content without the root
key's proof. The identity-level revocation transition (`DidRegistry::revoke`) is
outside this contract; §W4 and Q7 record its storage-boundary gap.

### Out-of-scope roles

- **The write coordinator's own authority** — RFC-0862 owns writer election,
  the WAL and cross-instance dispatch. This RFC adds an authorization check the
  coordinator does not perform and does not need to.
- **A controller writing a method on a controlled identity** — `DidDocument`
  carries `controllers`, and a controller-authorized write would be a **second
  authority** with a different proof purpose. This RFC does not specify one, and
  §W3's single-purpose choice would have to change if one is added.
- **Key custody** — `CustodyPosture` describes where a key lives. RFC-0009 owns
  it; this RFC neither reads nor enforces it.
- **The identity-level revocation transition (`DidRegistry::revoke`)** — it
  writes the identity-level `revoked` flag under the revocation proof path
  (`RevokeRequest`, `cipherocto/identity-revoke/v1`), and a direct call to
  `DidRegistry::revoke` is not authenticated at the storage boundary. This RFC
  does not change `revoke`'s signature and does not close that gap; Q7 records
  it as a scoped exclusion.

### Role/Authority Coverage Table

| Role              | Identifier                                                                              | Authority Scope     | Lifecycle                                           | Source/Ref           |
| ----------------- | --------------------------------------------------------------------------------------- | ------------------- | --------------------------------------------------- | -------------------- |
| Identity holder   | canonical DID from the root key                                                         | write, own document | key-bound; a rotated root is a different identity   | RFC-0976 B1, Rule G1 |
| Publisher         | the request's carried root key                                                          | submit only         | stateless — it holds no authority of its own        | RFC-0975 Rule P1     |
| Resolver boundary | `RegisterHandler`                                                                       | none — it verifies  | stateless with justification: a validating function | this RFC §W4         |
| Storage boundary  | `DidRegistry::register` and `register_in_chain` (content writes; `revoke` excluded, Q7) | none — it verifies  | stateless with justification: a validating function | this RFC §W4, §W4.1  |
| Dispatcher        | `check_key_binding`                                                                     | none — it reads     | stateless with justification: a lookup              | this RFC §W8         |
| Write coordinator | RFC-0862's elected writer                                                               | write, one shard    | election-bounded                                    | RFC-0862             |

## Specification

### System Architecture

```mermaid
graph TB
    H[Identity holder<br/>root private key] -->|signs the document state| P[Publisher]
    P -->|PublishMethodRequest<br/>root key + proof| R[Resolver boundary<br/>RegisterHandler]
    R -->|derive identity, verify proof| R
    R -->|coordinator mediation| C[Write coordinator<br/>RFC-0862]
    C -->|register / register_in_chain| S[Storage boundary<br/>one enforcement body]
    S -->|1 verify proof<br/>2 validate method set<br/>3 enforce epoch rules| S
    S -->|persist| D[(DID document)]
    D -->|resolve| X[Dispatcher<br/>check_key_binding]
    X -->|unrevoked method,<br/>purpose matches| A[Admitted]
    X -->|revoked, absent,<br/>wrong purpose, root| F[Refused]
    L[Direct local caller<br/>no handler above it] -->|register / register_in_chain| S
```

The two verification steps are not redundant. The resolver boundary verifies so
that a bad request is refused before it reaches the coordinator; the storage
boundary verifies because it is the only place a direct local write passes
through, and RFC-0975's principle is that a binding is discharged **at the
boundary that stores the record and not only in the handler above it**.

The diagram shows both write methods converging on one body. That convergence is
a requirement (§W4.1), not an implementation convenience: two methods carrying
two independent copies of the check is how an authorization parameter attached to
one of them becomes a bypass through the other.

### Data Structures

**The write authorization.** A new type in `octo-ident`, carrying the proof. It
is not stored in the document (§W2 explains why it cannot be).

```rust
/// The authorization a write to a DID document carries.
pub struct DocumentWriteAuthorization {
    /// The root key's proof over the document being written.
    pub proof: IdentityProof,
}
```

The purpose is **not** a field of this type. `write_document` supplies the
constant `document_write_purpose()` itself, so a caller cannot hand in a
different registered purpose and have the proof accepted under it; a proof made
under any other purpose fails verification under the mandated constant (W3).

**The domain and the purpose.** Both are constants, and both are new:

```rust
/// The domain a document write's context digest is taken under.
pub const DOCUMENT_WRITE_DOMAIN: &[u8] = b"cipherocto/did-document-write/v1";

/// The purpose a document write's proof is made for.
#[must_use]
pub fn document_write_purpose() -> ProofPurpose {
    ProofPurpose::derive("identity-document-write/v1")
}
```

**The method's provenance.** `VerificationMethod` already carries the
`derivation: Option<OperationalKeyProvenance>` field in the landed type; this
RFC specifies what a writer populates in it and adds no field. It is a single
`Option` rather than two independent ones so that a purpose without an epoch,
or an epoch without a purpose, is unrepresentable:

```rust
pub struct VerificationMethod {
    pub id: VerificationMethodId,
    pub algorithm_id: AlgorithmId,
    pub public_key: Vec<u8>,
    pub revoked_at: Option<u64>,
    /// The RFC-0979 purpose and epoch this key was derived under, or `None`
    /// for a key that is not a derived operational key.
    pub derivation: Option<OperationalKeyProvenance>,
    pub custody: CustodyPosture,
}

/// Why a published key exists, for a derived key.
pub struct OperationalKeyProvenance {
    /// The allocated purpose the seed was derived for.
    pub purpose: OperationalPurpose,
    /// The epoch the seed was derived at.
    pub key_epoch: u64,
}
```

`OperationalPurpose` is RFC-0979's own allocated set, reused rather than
restated — a second purpose vocabulary would be a parallel abstraction, and
RFC-0979's R4 exists precisely because two spellings of one purpose derive two
keys for one intent.

### Algorithms

**The context.** The proof's context is the digest of the document being
written, under the write domain:

```text
document_write_context(doc) = request_context(DOCUMENT_WRITE_DOMAIN, document_body(doc))
```

where `document_body` is the **DCS** encoding of the document — never borsh.
DCS is the substrate's canonicalizer for signed bytes and RFC-0126 forbids JSON
in cryptographic proofs; borsh is the _storage_ encoding, and putting a storage
encoding inside a signed body would invert the layering. `request_context` is the
landed helper in `crates/octo-ident/src/derived_identity.rs`; no Accepted RFC
defines it (RFC-0985 records the same gap), and this RFC uses it unchanged.

**`document_body` covers every field.** A field the body omits is a field an
attacker may alter without invalidating the proof, so the encoding is a DCS
struct with one field per document field, at its declaration index, and every
collection is a nested DCS struct with one field per element at its index:

```text
document_body(doc) = dcs_serialize_struct([
    (0, dcs_serialize_bytes(doc.public_key)),
    (1, dcs_serialize_bytes(&[u8::from(doc.revoked)])),
    (2, collection(doc.service_endpoints)),
    (3, collection(doc.controllers)),
    (4, collection(doc.verification_methods)),
    (5, collection(doc.capability_delegations)),
    (6, retention_selection_body(doc.retention_selection)),
    (7, retention_high_water_body(&doc.retention_high_water)),
])
```

Fields 6 and 7 are RFC-0984 §R6's fields — `retention_selection` and
`retention_high_water` — encoded as that section pins. They are present in
every regime (as `None` and an empty `DVEC` when unused), so the struct always
carries fields `0` through `7`.

**The byte layout is pinned by this revision (Q1).** Every primitive is
RFC-0126's DCS encoding: a struct is `u32_be(field_id) ‖ value` for each field
in ascending field-id order; `collection(items)` is a DCS struct whose field id
is the element's zero-based index (an empty collection is the empty struct, zero
bytes); BYTES is `u32_be(len) ‖ bytes`; STRING is the same over UTF-8; and an
`Option` is `0x00` absent or `0x01 ‖ payload` present. Each element encodes as:

- `service_endpoints`: a struct `{ 0: kind (STRING), 1: uri (STRING) }`.
- `controllers`: a struct `{ 0: did (STRING) }`.
- `capability_delegations`: a struct `{ 0: token_hash (BYTES) }`.
- `verification_methods`: a struct over the landed type's six fields, in
  declaration order — `0: id` (BYTES, the raw 16 bytes), `1: algorithm_id`
  (BYTES, the raw 16 bytes), `2: public_key` (BYTES), `3: revoked_at` (Option:
  `0x00` absent, `0x01 ‖ u64_be(epoch)` present), `4: derivation` (Option:
  `0x00` absent, `0x01 ‖ struct { 0: purpose (BYTES, the UTF-8 of
`OperationalPurpose::as_bytes()`), 1: key_epoch (u64_be) }` present), and
  `5: custody` (one byte: `0x01` Hardware, `0x02` Software, `0x03`
  Threshold).

§Test Vectors publishes byte-exact `document_body` vectors computed with an
encoder independent of the tree's (TV-0983-4 and TV-0983-5), so two
implementations following this section produce one byte string.

**Relationship to RFC-0010's data structures and trait.** RFC-0010 (v1.7)
defines `DidDocument` with `public_key`, `revoked`, `chain_depth`,
`chain_parent`, `verification_method`, `authentication` and `assertion_method`,
and defines `VerificationMethod` as an enum (`Ed25519 { public_key: [u8; 32] }`,
`Bls12381 { public_key: [u8; 48] }`). The landed document type in
`crates/octo-ident/src/registry.rs` has `public_key`, `revoked`,
`service_endpoints`, `controllers`, `verification_methods` and
`capability_delegations`, and its `VerificationMethod` is the six-field struct
in `crates/octo-ident/src/rich_document.rs` that the `document_body` above
encodes. The two definitions differ. RFC-0010 also defines a `DidRegistry`
trait (`register(&self, canonical_did: &WireDid, document: &DidDocument)`,
`resolve`, `revoke(&self, canonical_did: &WireDid)`, `list`) and a
`DidRegistryError` enum (`AlreadyRevoked(String)`, `UnknownDid(String)`,
`Storage(String)`), while the landed trait takes the `public_key` and
chain-scoped form and its error enum carries the unit `AlreadyRevoked`,
`UnknownDid`, `HashMismatch` and `Storage(String)` variants. **This RFC amends
RFC-0010's `DidDocument`, `VerificationMethod`, `DidRegistry` and
`DidRegistryError` definitions to the landed shapes and to the signatures,
error variants and enums this RFC adds**: RFC-0010's seven fields,
`VerificationMethod` enum, trait methods and error enum are not what the tree
implements or what `document_body` signs, and an implementation MUST NOT
construct `document_body` from RFC-0010's structures. RFC-0862 (Accepted)
reproduces RFC-0010's v1.5 `DidDocument` shape in its §Specification; the
amendment to the document structures extends to that reproduction, and RFC-0862
is not otherwise edited here. Until this RFC is accepted the divergence stands,
and an implementer following RFC-0010 alone cannot produce the `document_body`
bytes this RFC's proof signs or the `DidRegistry` surface it calls.

**Verification.** The storage boundary recomputes the context from the document
it was handed and calls RFC-0975's `resolve_actor` boundary. There is **one** such body,
reached through both write methods (§W4.1):

```text
write_document(chain_id, public_key, doc, authorization: Option<&DocumentWriteAuthorization>):
    if authorization is None:
        refuse Authorization { public_key, cause: NoProofSupplied }
    if doc.public_key != public_key:            refuse HashMismatch
    context = document_write_context(doc)
    purpose = document_write_purpose()          // the constant, never caller-supplied
    resolve_actor(doc.public_key, &purpose, &context, &authorization.proof)
        .map_err(|cause| Authorization { public_key, cause })?
    validate_methods(doc.public_key, &doc.verification_methods)
        .map_err(|violation| InvalidMethodSet { public_key, violation })?
    enforce_epoch_rules(stored(chain_id), doc)
        .map_err(|rule| EpochViolation { public_key, rule })?
    persist(chain_id, doc)

register(public_key, doc, authorization) = write_document(DEFAULT_CHAIN, public_key, doc, authorization)
register_in_chain(chain_id, public_key, doc, authorization) = write_document(chain_id, public_key, doc, authorization)
```

`DEFAULT_CHAIN` is the namespace `register` has always written to
(`MAINNET_CHAIN_ID_BYTES` in the shipped storage), so `register` is not a second
policy — it is the same write with the namespace pinned.

**E2 and E3 read the stored document, and the stored document is
chain-scoped.** `enforce_epoch_rules` MUST read the row for `(canonical_hash,
chain_id)` and not the row for any other namespace. A document on one chain is a
different document from the same identity's document on another, and a
monotonicity check that reads the wrong namespace is a check on the wrong state.

The identity is **derived** from `doc.public_key` inside `resolve_actor`
(RFC-0976 B1), so a caller cannot file a record under a spelling. The proof's
algorithm must be registered in the process-wide `AlgorithmRegistry` and the
purpose in the `ProofPurposeRegistry`; both are fail-closed, and an
unregistered purpose is refused rather than assumed to be the default.

### Requirements

**W1 — every document-content write carries the root key's proof.** A write to
an identity's DID document content MUST carry a key-holder proof made by that
identity's **root** key, over the document being written. An implementation
MUST NOT accept a write whose proof is absent, invalid, made by a key other
than the document's root key, or made under any purpose other than the
mandated constant. An absent authorization is refused as `NoProofSupplied`,
which is a different fact from a proof that failed verification
(`ProofInvalid`); an unregistered mandated purpose is refused as
`PurposeNotRegistered`.

A proof made by the **operational** key would not do. An operational key is
derived from the root, and RFC-0979's R2 exists so that the root stays cold —
but an operational key is exactly the key an attacker obtains when a node is
compromised. A publication path authorized by the key it publishes would let a
compromised node authorize its own successors.

**W2 — the authorization is in the request, and is not stored in the document.**
The proof travels with the write and is verified at the boundary. The document
MUST NOT carry it.

Storing it would not work, and the reason is a replay. `register` rewrites
`verification_methods` wholesale, so a stored proof would be re-presentable
forever: whoever can read the document can re-register it. Revocation would not
help — the stored proof would have to exclude `revoked_at` to survive a
revocation, which is exactly what makes an un-revocation replayable. A
per-write proof has no such window: it authorizes one document state, once.

**W3 — one purpose, one domain, and the purpose is registered.** A document
write's proof MUST be made under `identity-document-write/v1` and its context
MUST be taken under `cipherocto/did-document-write/v1`. The write path MUST
supply the constant `document_write_purpose()` to `resolve_actor`; the purpose
is **not** a caller-supplied field. A proof made under any other purpose fails
verification under that constant and is refused as `ProofInvalid`.

**Why one purpose rather than one per message kind.** A purpose separates
_authorities_ and _effects_. Here there is exactly one authority — the root —
and exactly one effect: the document becomes what the root signed. The context
already binds the exact document state, so two writes with different documents
never share a context. A per-message-kind purpose would be a second
discriminator with no differing authority behind it, which is the parallel
abstraction the design principles forbid. §Alternatives Considered records the
option and when it would become necessary.

**The domain is not length-separated from the body, and the purpose is what
closes that.** `request_context(domain, body)` hashes `domain ‖ body` with no
length prefix between them, so two different splits of one byte string collide.
Measured: `request_context("ab", "c")` and `request_context("a", "bc")` produce
the same digest — `6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85`
for both. When one fixed domain is a prefix of the other, a crafted body could
therefore make one concatenation equal another; the domain strings this RFC relies
on are not prefix-comparable, and the purpose binding below is what closes the
cross-protocol case regardless. **The purpose is in the signed
body** — `identity_proof_body` binds the purpose, the context and the identity
— so a proof made for one protocol's domain does not verify under another's
purpose. That is the property, and it is why W3's single purpose must be
registered rather than assumed: an unregistered purpose is the only way to
reach a default, and a default would be a second spelling of the same write.

**W4 — the storage boundary is the enforcement point.** Every method on
`DidRegistry` that **writes document content** MUST verify the authorization
itself. An implementation MUST NOT rely on a handler above it having verified,
because a direct call to the registry is a path that bypasses every handler, and
RFC-0979 records that this is the exposure that actually exists today.

`DidRegistry` has two document-content write methods (F7): `register` and
`register_in_chain`. **Both** MUST carry the
`authorization: Option<&DocumentWriteAuthorization>` parameter and **both** MUST
enforce W1, W3, W5 and W7. Passing `None` is the expressible absence of a proof
and MUST be refused as `NoProofSupplied`; it is not an acceptable write. An
implementation that enforces on one and not the other has not implemented this
RFC — it has implemented a door and a wall.

This changes the trait's signature. Both methods gain the
`Option<&DocumentWriteAuthorization>` parameter, and every implementation of
`DidRegistry` — including the in-memory one — MUST verify. The tree is
pre-production, so the old signatures are deleted in the same change.

**`DidRegistry::revoke` is outside this contract.** `revoke(public_key)` writes
the identity-level `revoked` flag and takes no proof. It is governed by the
revocation proof path (`RevokeRequest`, `cipherocto/identity-revoke/v1`), and a
direct call to `DidRegistry::revoke` bypasses that handler check at the storage
boundary. This RFC does not change `revoke`'s signature and does not close that
gap; Q7 records it as a scoped exclusion. A reader MUST NOT read G1, W4 or
§Roles as saying every write to a DID row is authenticated by this RFC.

**W4.1 — one enforcement body, reached through both write methods.** An
implementation that overrides both write methods MUST NOT carry two independent
copies of the verification, validation and epoch rules. Exactly one method MUST
hold the body; the other MUST be a delegation to it.

| Implementation shape                              | Required shape                                                                               |
| ------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| overrides `register` only                         | the trait's default `register_in_chain` already forwards to `register` — one body, unchanged |
| overrides `register_in_chain` only                | impossible: `register` has no default, so every implementation supplies it                   |
| overrides both (the shipped `StoolapDidRegistry`) | `register` MUST delegate to `register_in_chain` with the default namespace                   |

**The direction is forced, and the reason is a cycle.** The trait's default
`register_in_chain` forwards to `register`. If `register_in_chain` were instead
required to delegate to `register`, and `register` were required to delegate to
`register_in_chain`, an implementation supplying both would recurse forever. The
rule above avoids that: the default already points at `register`, so an
implementation that adds a real `register_in_chain` reverses the arrow by
implementing `register` as the delegation. An implementation MUST NOT leave both
methods holding bodies.

**Why a MUST and not a style note.** Two independent bodies drift. The shipped
pair already demonstrates the drift: `register` and `register_in_chain` are
separate bodies today, and the authorization parameter specified by this RFC
would have been attached to one of them. A caller holding the root public key
would then write through the other. A rule that cannot be checked is not a rule,
so G2's metric names the check, and it is three tests rather than one:

| Test                                      | What it does                                                            | Refuses if                                                           |
| ----------------------------------------- | ----------------------------------------------------------------------- | -------------------------------------------------------------------- |
| `register_refuses_without_proof`          | calls `register` directly with `None` authorization                     | W1 — no proof at all                                                 |
| `register_in_chain_refuses_without_proof` | calls `register_in_chain` directly with `None` authorization            | W4 — the second door is closed                                       |
| `both_write_methods_refuse_identically`   | feeds one document through both methods against equivalent stored state | W4.1 — the two methods disagree, which is the drift the rule forbids |

The third is the one that catches a partial implementation. The first two can
both pass on an implementation that still carries two bodies, as long as both
bodies happen to verify; the third fails when one body is later edited and the
other is not.

**W5 — the method set is validated before it is persisted.** The write path
MUST refuse a document whose `verification_methods` fails validation, rather than
persisting it. Validation MUST cover:

| Check                                                             | Why                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| count ≤ `MAX_VERIFICATION_METHODS`                                | `validate_methods` is called only from the decode and migration paths today, never from the write path. An over-bound write therefore **succeeds**, and every subsequent `resolve` fails — which `check_key_binding` maps to `AuthorizationFailed`, refusing **every** signature from that identity including the current epoch. An identity that exceeds the bound does not get a refusal; it becomes unverifiable |
| each key non-empty and ≤ `MAX_PUBLIC_KEY_LEN`                     | the same validator already checks this on decode; a write path that skips it lets an unbounded blob be persisted                                                                                                                                                                                                                                                                                                    |
| `id` unique within the document                                   | two methods sharing an `id` produce an identical signable prefix, so per-key revocation cannot tell them apart. `VerificationMethod::new` documents uniqueness as the writer's obligation and enforces nothing                                                                                                                                                                                                      |
| no method carries the document's root public key                  | `check_key_binding` tests `doc.public_key == signer_key` **first** and maps it to `RootKey`, which is refused. A method duplicating the root key is dead on arrival, and persisting one is a footgun the writer cannot see                                                                                                                                                                                          |
| no `revoked_at` or `derivation.key_epoch` equals `RESERVED_EPOCH` | the landed `validate_methods` calls `VerificationMethod::validate_epochs`, which refuses the reserved zero in either field (RFC-0985 §C8); dropping this check on the write path would persist a method that `resolve` and `list` reject on decode, violating G4                                                                                                                                                    |

The root-key duplicate check needs the root key, so the validator takes the
document's root `public_key` as well as the method list, and it returns the typed
violation rather than the landed `String`: the landed
`validate_methods(methods) -> Result<(), String>` signature is extended to
`validate_methods(public_key, methods) -> Result<(), MethodSetViolation>`.
Publication is what makes all five reachable: no code outside test targets inside
the workspace writes any verification method today — the only writers inside the
workspace are test targets, including integration-test targets that carry no
`#[cfg(test)]` attribute, and the one workspace-external experiment
(`experiments/octo-auth-spike/src/bin/ext_wallet.rs`, outside
`members = ["crates/*"]`) registers into an in-memory registry — so none of these
can fire. This RFC is what makes them reachable, so this RFC is what must close
them.

**W6 — a method carries its derivation provenance.** A `VerificationMethod`
MUST carry `derivation: Some(OperationalKeyProvenance { purpose, key_epoch })`
when the key it names was produced by RFC-0979's derivation, and MUST carry
`None` when it was not. An implementation MUST NOT encode the epoch anywhere
else — in particular, MUST NOT rely on `VerificationMethodId` carrying it,
because the id is a UUIDv5 of a caller-supplied name and the derivation is not
reversible.

This is the field RFC-0979's R3 needs; it has landed on the type (§The gap this
RFC found while drafting it), and what is missing is a producer that populates
it and the authorization artifact that admits it. It is also adjacent to mission
`0010-verification-relationships-and-key-rotation`'s second scope item, which
proposes a key epoch and successor linkage on the same type — see §Open
Questions Q2.

**W7 — epoch discipline is enforced at the write boundary, as far as it can
be.** For each purpose `P`, let `stored(P)` be the set of `key_epoch` values
carried by the **stored** document's methods whose provenance purpose is `P` — the
stored document being the one in the write's own chain namespace —
and `incoming(P)` the same for the document being written. The write path MUST
refuse a write that violates any of:

| Rule                     | Condition                                                                                                                              | What it prevents                                                 |
| ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| **E1 — no duplicate**    | two methods in the incoming document carry the same `(P, key_epoch)`                                                                   | two methods for one derivation, which makes revocation ambiguous |
| **E2 — no regression**   | `max(incoming(P)) < max(stored(P))`                                                                                                    | a rotation that goes backwards, which is R3's monotonicity       |
| **E3 — no resurrection** | an incoming method carries `(P, key_epoch)` that the stored document held **and marked revoked**, and the incoming method is unrevoked | re-deriving a retired key — the silent failure R3 names          |

`max` is defined only over a non-empty set. When `incoming(P)` is empty the
write publishes no method for `P` — the lifecycle's method-removal transition —
and when `stored(P)` is empty there is no earlier epoch. In either case E2's
condition is false and E2 refuses nothing; E1 and E3 are likewise vacuously
false on an empty `incoming(P)`. A first write has an empty `stored(P)`; a write
that omits every method has an empty `incoming(P)`.

**E4 — reuse of an evicted epoch is not detectable, and this RFC does not
claim otherwise.** If the stored document no longer holds a method for `(P, e)`
at all — because a previous write omitted it, and the bound evicted it — then a
later write presenting `(P, e)` cannot be distinguished from a first
publication. Detection requires retention, and retention is bounded at
`MAX_VERIFICATION_METHODS = 2`. E1–E3 are checks against the retained document;
a deployment that needs to detect reuse of an evicted epoch selects one of
RFC-0984's retention policies, whose document-carried high-water and ledger
mechanisms record it across eviction. This RFC does not restate that seam, and
E4 is not a pending item of this RFC.

Stating E4 as unenforceable is the point. A rule the boundary cannot check
MUST NOT be written as a MUST on the boundary.

**W8 — the dispatcher admits a published method, and refuses a cross-purpose
one.** `check_key_binding` MUST admit an unrevoked verification method of
`from_did`'s document as the signer for `Authorization::Signature`, and MUST
refuse an unrevoked method whose `derivation` names a purpose other than
`envelope-sign`, returning `ProtocolError::SignerNotBound` with the new
`SignerBinding::WrongPurpose` variant. This adds one variant to `SignerBinding`
in `crates/octo-protocol/src/error.rs`; no existing variant denotes a
wrong-purpose method.

The second half is new. Without it, a `key-agreement` derived key could be
published as a method and admitted as a signer — the cross-use RFC-0979's R4
exists to prevent, reached through the admission surface rather than through
the derivation. A method with `derivation: None` is not a derived key and is
not subject to the purpose check.

**The dispatcher does not re-verify the authorization, and that is a decision
with a cost.** A document read from the registry has already passed the write
path, which verified the proof, so a verifier need not repeat the work. The cost is
that **a compromised storage backend can inject a method and the dispatcher will
not catch it**: the dispatcher's guarantee is conditional on the registry's
integrity. An implementation MUST NOT describe the admission check as
verifying that the identity authorized the method. It verifies that the
registry's document lists the method.

**W9 — the path is wired, or none of this is reachable.** Two obligations that
are not this RFC's mechanism but without which it delivers nothing:

- **A node crate MUST attach a DID registry to its dispatcher.** F6 measures
  that none does. Until one does, `check_key_binding` is never called and a
  published method changes nothing.
- **The announce builder MUST accept `signer_did` separately from `from_did`.**
  `build_announce_envelope` binds the two, and the signature is verified against
  the key recovered from `signer_did`. Leaving `from_did` as the root's DID
  produces a signature that does not verify against the key `signer_did` names;
  setting `from_did` to the operational key's DID makes `check_key_binding`
  resolve an identity the registry does not hold. This is an API change, not a
  wire change.

**W10 — RFC-0979's R2 gains a third use of the root key.** RFC-0979 limits the
root private key to two uses: deriving operational keys, and signing rotation
and revocation linkage. Authorizing a document write is a **third**, and this
RFC requires RFC-0979 to admit it.

The withdrawal history matters here. RFC-0979's R2 withdrew the third use —
"authorizing the publication of an operational key as a verification method" —
because no artifact could carry such an authorization, and its R7 was withdrawn
for the same reason. RFC-0979's R2 now records that this RFC specifies the
artifact, that the withdrawal's ground is contested rather than settled, and
that if this RFC is accepted, R2 must admit the third use. Its R7 does not yet
mention this RFC: R7 still states both clauses are withdrawn, and its Q7 says
this RFC does not restore R7 and that R7 stays withdrawn because the
authorization artifact does not exist in the tree. **This RFC is that
artifact.** On acceptance, R2 must be amended to admit the third use and R7
must be restored; until then the two documents disagree about R7, and this RFC
records that disagreement rather than claiming RFC-0979 already conditions R7 on
it.

The use is consistent with the cold-root posture, and the distinction is worth
stating: the root signs **state transitions**, never traffic. A document write
is a rare, deliberate act of the same category as rotation linkage. A root that
signs a rotation and a root that signs a document write are both cold; a root
that signs envelopes is not, and remains forbidden.

### Lifecycle Requirements

The stateful actor is the **document**, and its states are:

| State                  | Entered by                                     | Exited by                                                    | Deterministic? | Signing requirement                                              |
| ---------------------- | ---------------------------------------------- | ------------------------------------------------------------ | -------------- | ---------------------------------------------------------------- |
| Unregistered           | —                                              | a first write                                                | yes            | root key, over the document                                      |
| Registered, no methods | a first write                                  | a write that adds a method                                   | yes            | root key, over the document                                      |
| Holding methods        | a write that adds, rotates or revokes a method | a write that omits every method                              | yes            | root key, over the document                                      |
| Revoked                | `DidRegistry::revoke`                          | nothing — both content write methods return `AlreadyRevoked` | yes            | identity-level revocation path, outside this RFC's contract (Q7) |

There is no state in which a document's method set changes without a root-key
proof, and no state from which a revoked identity returns.

### Determinism Requirements

`request_context` is BLAKE3 over a fixed concatenation and is deterministic.
`document_body` is a total function of the document's fields, and its exact
byte layout is pinned by §Algorithms; TV-0983-4 and TV-0983-5 pin it (§Test
Vectors). Two implementations given one document produce one byte string.

The write path's epoch rules read the **stored** document, so the outcome of a
write depends on the stored state and not only on the request. That is intended —
E2 and E3 are meaningless otherwise — and it means a write is not idempotent
across a changed document. An implementation MUST NOT cache a write's outcome.

**A write's outcome is a function of `(chain_id, public_key, doc,
authorization)` and the stored row for that namespace.** `register` fixes
the namespace to `DEFAULT_CHAIN` and `register_in_chain` takes the namespace
argument, so a document written through one is not thereby written through the
other when the chain ids differ; a `register_in_chain` call naming
`DEFAULT_CHAIN` addresses the same row as `register`. E2's monotonicity is
checked per namespace, and an implementation MUST NOT consult another
namespace's row to decide a write.

### RFC-0008 Execution Class Mapping

| Path                                         | Class                                | Reason                                                                                                                                                                        |
| -------------------------------------------- | ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `document_body`, `document_write_context`    | A                                    | pure and I/O-free, and the byte layout is pinned (§Algorithms, TV-0983-4, TV-0983-5); an independent encoder reproduces the vector byte for byte                              |
| the write path's verification and validation | A for the checks, B for the read     | the checks are pure; E2 and E3 read the stored document, which is state                                                                                                       |
| the write path's persist                     | B — stateful, single-writer          | it rewrites four columns under the existing row lock                                                                                                                          |
| the second write method's delegation         | B — stateful, same as the write path | it forwards into the single enforcement body, which reads the stored row and persists; §W4.1 requires it to carry no body of its own                                          |
| `check_key_binding`                          | B — reads an identity's key history  | it consults a registry (state); RFC-0957-A2 D8 states that an attribution path consulting identity key history would reclassify out of class A, and this read is classified B |

### Error Handling

The write boundary returns `DidRegistryError`; `resolve_actor` returns
`IdentityError`, which the boundary wraps so every refusal crosses one error
type. `DidRegistryError` keeps its existing variants and gains three:

```rust
pub enum DidRegistryError {
    // existing variants unchanged: AlreadyRevoked, UnknownDid, HashMismatch, Storage
    /// The write's authorization was refused; `public_key` names the identity
    /// and `cause` names the proof-side check.
    Authorization { public_key: [u8; 32], cause: IdentityError },
    /// The verification-method set failed validation.
    InvalidMethodSet { public_key: [u8; 32], violation: MethodSetViolation },
    /// An epoch rule was violated.
    EpochViolation { public_key: [u8; 32], rule: EpochRule },
}

pub enum MethodSetViolation {
    TooManyMethods,
    EmptyOrOversizeKey,
    DuplicateId,
    RootKeyDuplicated,
    ReservedEpoch,
}

pub enum EpochRule {
    DuplicateEpoch,
    Regression,
    Resurrection,
}
```

| Condition                                                                                | Refusal                                                                                         | Fail-closed? |
| ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | ------------ |
| authorization absent (`None`)                                                            | `DidRegistryError::Authorization { public_key, cause: IdentityError::NoProofSupplied }`         | yes          |
| proof invalid                                                                            | `DidRegistryError::Authorization { public_key, cause: IdentityError::ProofInvalid }`            | yes          |
| proof names an algorithm the process lacks                                               | `DidRegistryError::Authorization { public_key, cause: IdentityError::UnknownAlgorithm(_) }`     | yes          |
| purpose not registered                                                                   | `DidRegistryError::Authorization { public_key, cause: IdentityError::PurposeNotRegistered(_) }` | yes          |
| document's key is not the key passed                                                     | `DidRegistryError::HashMismatch`                                                                | yes          |
| method set fails validation                                                              | `DidRegistryError::InvalidMethodSet { public_key, violation }`                                  | yes          |
| epoch rule violated                                                                      | `DidRegistryError::EpochViolation { public_key, rule }`                                         | yes          |
| stored record is revoked                                                                 | `DidRegistryError::AlreadyRevoked`                                                              | yes          |
| admitted method's provenance names a purpose other than `envelope-sign` (dispatcher, W8) | `ProtocolError::SignerNotBound { binding: SignerBinding::WrongPurpose }`                        | yes          |

The new variants carry both the identity and the check: `public_key` is the root
key the write named (the canonical DID is derived from it), `cause` names the
proof-side check, and `violation` and `rule` name the method-set or epoch check
that refused. `HashMismatch` and `AlreadyRevoked` are pre-existing unit variants:
they name the check, and the `public_key` argument the caller supplied names the
identity. A refusal MUST name the identity and the check that failed —
RFC-0975's pattern, because an operator reading it has to see which identity was
claimed and which check refused it. An absent proof is `NoProofSupplied`, not
`ProofInvalid`; the two are different facts, and the landed `IdentityError`
carries both variants. The dispatcher's refusal is the new
`SignerBinding::WrongPurpose` variant of `ProtocolError::SignerNotBound`.

**Every write row above applies to both write methods.** A refusal that one
method returns and the other does not is a W4.1 violation, not a difference in
policy: the two methods are one enforcement body behind two names.

## Performance Targets

A document write is a **state transition, not a hot path**: it happens at
registration, at publication and at rotation. No throughput target is set,
because none is meaningful for an operation whose rate is a holder's decision.

| Metric                  | Target                                                                                 | Measured                          |
| ----------------------- | -------------------------------------------------------------------------------------- | --------------------------------- |
| Write verification cost | one Ed25519 verification, one BLAKE3 over the document, one `SELECT` of the stored row | `null` — no implementation exists |
| Read-path cost added    | one field comparison per method; no signature verification                             | `null` — no implementation exists |

The read-path cost is the one that matters, and it is the reason W8 does not
re-verify: an admission check on every envelope would pay a signature
verification per envelope to defend against a compromised storage backend, which
is a different threat than the one the check is for.

## Implicit Assumptions Audit

| Assumption                                                                                           | Where Relied Upon | Blast Radius if False                                                                                                            | Mitigation / Status                                                                                                                                                                                                                                 |
| ---------------------------------------------------------------------------------------------------- | ----------------- | -------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The root private key is held only by the holder                                                      | §W1               | total: the holder can authorize any method set, including one that un-revokes a retired epoch — except E3 refuses that           | **Partly mitigated.** E3 bounds the damage; nothing in the tree enforces custody, and RFC-0009's `CustodyPosture` describes rather than enforces. ACCEPTED RISK: custody is an operational obligation, as RFC-0979 already records for cold storage |
| The storage backend returns the document that was written                                            | §W8               | a backend that rewrites a document can inject or revoke methods, and the dispatcher will not catch it                            | **Not mitigated, and stated.** §W8 says the admission check is conditional on registry integrity. Closing it would mean verifying the authorization on every envelope, which §Performance Targets records as a cost paid for a different threat     |
| The process-wide `AlgorithmRegistry` and `ProofPurposeRegistry` are populated before a write arrives | §W1, §W3          | every write refuses, including legitimate ones                                                                                   | **Fail-closed, which is correct.** An unpopulated registry refuses rather than guessing. The cost is that a node must register `identity-document-write/v1` at startup, which §Implementation Phases makes a step                                   |
| `OperationalPurpose`'s allocated set is the right vocabulary for a method's provenance               | §W6               | if mission 0010's W3C relationship vocabulary replaces it, the provenance field changes shape and every stored method re-encodes | **Open.** §Open Questions Q2. The tree is pre-production, so a re-encode is a clean break with no data to migrate                                                                                                                                   |
| A holder's epoch discipline is honest                                                                | §W7               | a holder can publish epoch 9 then epoch 4 with no retained record, and E2 cannot see it                                          | **Partly mitigated.** E2 catches a regression against a _retained_ epoch; E4 is unenforceable and §W7 says so                                                                                                                                       |
| Nodes run one version of the document encoding                                                       | §Determinism      | a mixed fleet cannot verify each other's writes                                                                                  | **No mitigation specified, deliberately.** The tree is pre-production; §Compatibility specifies a clean break and no window                                                                                                                         |
| The write coordinator does not strip the authorization                                               | §W4               | a coordinator that submits a document without its proof makes every write refuse                                                 | **Fail-closed.** The refusal is the mitigation; §Key Files to Modify names the coordinator call site                                                                                                                                                |

**Categories considered.** Operator trust — yes, the holder's custody, above.
Platform trust — the storage backend, above. Time source — **none**; no clock
enters the proof, and RFC-0975 records that a proof's validity is bound to its
context rather than to a clock or a counter. Network partition — the
coordinator's, out of scope. Upgrade safety — above. Configuration — the two
registries, above. Identity stability — the root key is the identity, and a
rotated root is a different identity; E2 and E3 are scoped per document, so a
root rotation starts a fresh document. Resource availability — the method bound
caps the document, which caps the validation cost.

## Security Considerations

**Proof forgery.** The proof is an Ed25519 signature over the
`identity_proof_body` RFC-0976 defines, verified through `resolve_actor`. Forging it requires the
root private key. No new construction is introduced, so no new forgery surface
is either.

**Replay.** A proof authorizes exactly one document state, because the context
is the digest of that state. Replaying it against a different document fails the
context. Replaying it against the _same_ document is a no-op — `register` is an
upsert and E2/E3 make the outcome depend on the stored state.

**The domain/body collision.** `request_context` does not length-separate the
domain from the body, and §W3 demonstrates the collision with a computed digest.
The purpose binding in `identity_proof_body` is what prevents cross-protocol
replay, and an implementation MUST NOT add a second write purpose without
re-deriving that argument.

**An unpublished key is still unattributable.** This RFC makes a published key
attributable: a verifier holding a DID and a document can now learn that a key
speaks for that identity, because the identity's root authorized the document
that lists it. What it cannot always learn is _when_ the key was authorized —
`revoked_at` is an epoch index (RFC-0985 §C8), and a method whose `derivation`
is `None` reports `SignatureValidity::Undecidable` rather than guessing. A verifier
MUST NOT conclude from a document that a signature was valid when it was made
unless `signature_validity()` says so.

**A compromised storage backend.** Stated in §W8 and in the audit. The
dispatcher's admission is conditional on registry integrity, and an
implementation MUST NOT claim otherwise.

**Denial of service by self-bricking.** Closed by §W5: an over-bound write is
refused rather than persisted, so an identity can no longer make itself
unverifiable.

## Adversarial Review

| Threat                                                                     | Impact                                                                   | Mitigation                                                                                                               |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------ |
| A caller with the root **public** key files methods on an identity         | methods it chose are admitted as signers                                 | §W1 and §W4: the write requires a proof from the root **private** key, verified at the storage boundary                  |
| A compromised node authorizes its own successor                            | an attacker extends its own access indefinitely                          | §W1: the operational key cannot authorize a write; only the root can                                                     |
| A stored proof is replayed to un-revoke a retired key                      | a retired key signs again, silently                                      | §W2: no proof is stored. §W7, rule E3: a revoked epoch cannot be re-published as unrevoked even with a fresh proof       |
| A rotation regresses to an earlier epoch                                   | a superseded key becomes current                                         | §W7, rule E2                                                                                                             |
| An identity publishes three methods and bricks itself                      | every signature from that identity is refused, including the current one | §W5: the bound is validated on the write path, not only on decode                                                        |
| A `key-agreement` key is published and used to sign                        | cross-purpose use, which R4 exists to prevent                            | §W8: the admission check refuses a method whose provenance names another purpose                                         |
| Two methods share an id                                                    | per-key revocation cannot tell them apart                                | §W5: id uniqueness is validated on the write path                                                                        |
| A caller writes through the **other** write method                         | the authorization parameter on `register` is bypassed entirely           | §W4: both methods carry the parameter. §W4.1: one enforcement body behind both names                                     |
| A caller with the root **public** key calls `DidRegistry::revoke` directly | the identity becomes revoked without a proof, bypassing `RevokeHandler`  | **Not closed by this RFC.** Recorded as a scoped exclusion (Q7); `revoke` keeps its signature and is not a content write |

## Adversary Analysis

**Decision 1 — the write is authorized by the root key, not by the operational
key.**

1. _Who benefits from breaking it?_ Anyone who compromises a node and obtains
   its operational key, or anyone who learns an identity's root public key.
2. _What does it cost them?_ With an operational-key authorization: nothing
   beyond the compromise. With a root-key authorization: the root private key,
   which is cold.
3. _What do they gain?_ The ability to publish arbitrary methods on the identity
   — including a key they control — which the dispatcher then admits as a
   signer for that identity.
4. _What is the defense, and its cost to legitimate operation?_ A root-key
   proof over the document, verified at the storage boundary. The cost is one
   signature verification per write, on a path that is not hot, and the
   operational cost that the root key must be reachable when a rotation
   happens.
5. _What is the residual?_ A compromised **root** key still authorizes anything.
   That is not a defect of this design; it is what "the root is the whole
   identity" means, and RFC-0979 records it.

**Decision 2 — the authorization is not stored in the document.**

1. _Who benefits from breaking it?_ Anyone who can read a stored document and
   call either write method — the direct local storage path RFC-0979 records as
   the exposure that exists today.
2. _What does it cost them?_ With a stored proof: a read. Without: a root-key
   signature they cannot produce.
3. _What do they gain?_ Re-registering the document as it stands, or — if the
   stored proof excluded `revoked_at`, as it would have to — re-registering it
   with a retired method un-revoked.
4. _What is the defense?_ The proof travels with the write and is not persisted.
   The cost is that a reader cannot independently re-verify a stored document's
   authorization, which §W8 states as a real limitation.
5. _What is the residual?_ The residual is the storage-backend trust recorded in
   the audit. It is not made worse by this decision.

**Decision 3 — the epoch rules are enforced at the storage boundary.**

1. _Who benefits from breaking it?_ A holder who wants to reuse a retired epoch
   — deliberately, to make an old key current again — and an attacker who wants
   a retired key re-admitted.
2. _What does it cost them?_ A root-key signature, which the holder has and the
   attacker does not.
3. _What do they gain?_ A retired key signing as current, which RFC-0979 calls
   silent because the derivation succeeds and produces a key that is no longer
   current.
4. _What is the defense?_ E1, E2 and E3, checked against the stored document.
   The cost is that `register` reads the stored row, which it already does.
5. _What is the residual?_ E4 — an evicted epoch. Unenforceable at this
   boundary, and stated as such rather than written as a MUST the boundary
   cannot check.

## Economic Analysis

None. This RFC specifies no fee, stake, reward or penalty, and no economic
surface. The dual-stake model is not implicated.

## Compatibility

**The tree is pre-production.** No DID has been generated or stored, no
deployment exists, and nothing is owed a compatibility guarantee. This RFC
specifies a clean break and no window:

- `DidRegistry::register` **and** `DidRegistry::register_in_chain` gain an
  `Option<&DocumentWriteAuthorization>` parameter. The old signatures are
  **deleted in the same change**, and every implementation — including the
  in-memory one — moves with it. The shipped storage's two independent bodies
  collapse into one plus a delegation (§W4.1). `DidRegistry::revoke` is unchanged
  and remains outside this RFC's write contract (Q7).
- `VerificationMethod` already carries `derivation`; this RFC constrains what a
  writer MUST populate in it (§W6) and adds no field, so the type's borsh
  encoding does not change here. No code outside test targets inside the
  workspace has ever written a method — the only writers inside the workspace are
  test targets, including integration-test targets that carry no `#[cfg(test)]`
  attribute, and the workspace-external experiment is outside
  `members = ["crates/*"]` and registers into an in-memory registry — so there is
  no stored data to migrate.
- `DidRegistryError` gains three variants (`Authorization`, `InvalidMethodSet`,
  `EpochViolation`) and the `MethodSetViolation` and `EpochRule` enums.
- `SignerBinding` gains the `WrongPurpose` variant for the dispatcher's purpose
  check (§W8).
- **No compatibility window, no dual-write period, no dated retirement and no
  rollback analysis** are specified, because there is no fleet to be compatible
  with.

**Forward-engineering guidance for the production scenario.** When a deployment
exists and the document encoding must change under a fleet, the mechanism is a
**new kind id** for the write message — the kind is the version — and the
rollout is chosen then, by the RFC that introduces it. For the encoding to be
safe under that rollout, two things would have to be true: the two encodings
must be distinguishable at the boundary before either is verified, and a node
must refuse a document whose encoding it does not recognize rather than
defaulting. This RFC does not build either, and does not oblige anyone to.

## Test Vectors

**Pinned by this revision.** The context construction, computed with the
`blake3` Python package — an implementation independent of the tree's — so the
vector pins this RFC's construction rather than pinning an implementation
against itself.

| Vector    | Domain                             | Body                 | Context digest                                                     |
| --------- | ---------------------------------- | -------------------- | ------------------------------------------------------------------ |
| TV-0983-1 | `cipherocto/did-document-write/v1` | `RFC-0983 TV-1 body` | `37615a8e8b9246630ee5f193c6e69717616b8e31f5fea703b2e7ab55a05c016b` |
| TV-0983-2 | `cipherocto/identity-revoke/v1`    | `RFC-0983 TV-1 body` | `13e42a5f251e131dbec450efdf95e6da11a485b20102fc308af8256849ab7867` |
| TV-0983-3 | `cipherocto/did-document-write/v1` | empty                | `bc589aacaefd541457d8aa7378e52260aeaaa570dc329de4099eb0d34e1627b1` |

TV-0983-1 and TV-0983-2 share a body and differ only in domain: the digests
differ, which is the domain separation this RFC relies on. TV-0983-3 pins the
empty body, which is the degenerate case an implementation must not special-case.

**The domain/body collision, pinned because it is load-bearing.** `request_context`
hashes `domain ‖ body` with no length prefix between them:

| Split         | Digest                                                             |
| ------------- | ------------------------------------------------------------------ |
| `("ab", "c")` | `6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85` |
| `("a", "bc")` | `6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85` |

The two are equal. §W3 states why this does not open a replay — the purpose is
in the signed body — and an implementation MUST NOT add a second write purpose
without re-deriving that argument against this vector.

**TV-0983-4 — `document_body` and its write context, pinned.** The document
carries fixed test values (chosen for the vector, not drawn from a deployment):
`public_key` = the 32 bytes `00 01 … 1f`; `revoked = false`; one service
endpoint `{ kind: "homepage", uri: "https://example.org/octo" }`; one
controller `{ did: "did:octo:zcontroller" }`; one verification method
`{ id: 00..0f, algorithm_id: 10..1f, public_key: 0xAA × 32, revoked_at:
Some(2), derivation: Some((purpose = "envelope-sign", key_epoch = 7)),
custody: Software }`; one capability delegation `{ token_hash: 0x11 × 32 }`;
`retention_selection = None`; `retention_high_water = []`.

```text
document_body = 0000000000000020000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f00000001000000010000000002000000000000000000000008686f6d6570616765000000010000001868747470733a2f2f6578616d706c652e6f72672f6f63746f000000030000000000000000000000146469643a6f63746f3a7a636f6e74726f6c6c657200000004000000000000000000000010000102030405060708090a0b0c0d0e0f0000000100000010101112131415161718191a1b1c1d1e1f0000000200000020aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa000000030100000000000000020000000401000000000000000d656e76656c6f70652d7369676e000000010000000000000007000000050200000005000000000000000000000020111111111111111111111111111111111111111111111111111111111111111100000006000000000700000000
document_write_context = BLAKE3("cipherocto/did-document-write/v1" ‖ document_body)
                       = 163dd22fe98cf7684dd859287690f6feea29a1a41c2ffe68a2b548442f13e5c2
```

**TV-0983-5 — the empty document.** The same `public_key` and `revoked = false`,
with every collection empty and both retention fields absent:

```text
document_body = 0000000000000020000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f0000000100000001000000000200000003000000040000000500000006000000000700000000
```

Both vectors were computed with a DCS encoder written from RFC-0126 and this
section, independent of the tree's, and are asserted byte for byte by
`document_body_layout_is_pinned` in `crates/octo-ident/src/derived_identity.rs`;
`document_body_pins_retention_fields` asserts fields 6 and 7 with a present
policy id, a present scope id and a high-water entry.

## Alternatives Considered

| Approach                                                              | Pros                                                                                                                | Cons                                                                                                                                                         |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **A proof-carrying write, verified at the storage boundary** (chosen) | one authority, one effect, one enforcement point; closes the direct-storage exposure; no stored replayable artifact | changes the `DidRegistry` trait signature and every impl; the storage boundary takes on verification                                                         |
| Store the authorization in the document                               | a reader can re-verify a stored document independently                                                              | the proof is replayable forever, and excluding `revoked_at` from the signed body is exactly what makes an un-revocation replayable (§W2)                     |
| Authorize with the operational key                                    | no root-key reachability needed at rotation                                                                         | a compromised node authorizes its own successors; defeats the cold-root posture entirely                                                                     |
| One proof purpose per message kind                                    | matches RFC-0975's per-protocol pattern                                                                             | two discriminators with no differing authority behind them; a parallel abstraction. Becomes necessary only if a second authority appears (§W3)               |
| Put the epoch in `VerificationMethodId`                               | no new field                                                                                                        | the id is a UUIDv5 of a caller-supplied name and is not reversible, so a verifier cannot read the epoch back. Unverifiable (§W6)                             |
| Enforce epochs in the handler rather than in `register`               | `register` stays a thin persistence path                                                                            | a direct storage write bypasses it, which is the exposure that exists today; and E2/E3 need the stored document, which the handler would have to read anyway |
| Enforce on `register` and let `register_in_chain` keep its own body   | only one method's signature changes                                                                                 | the second method is an unverified door into the same table, which is what F7 measures; two bodies also drift, and the drift is the bypass                   |
| Re-verify the authorization in the dispatcher                         | admission no longer trusts the storage backend                                                                      | a signature verification on every envelope, to defend a different threat than the one the check is for (§Performance Targets)                                |

## Implementation Phases

### Phase 1: Core

1. `DocumentWriteAuthorization`, `DOCUMENT_WRITE_DOMAIN`, `document_write_purpose`,
   `document_body` and `document_write_context` in `octo-ident`.
2. The producer that populates the landed `VerificationMethod::derivation`
   field (no type change; `OperationalKeyProvenance` and the field have landed).
3. `register`'s **and** `register_in_chain`'s new `Option<&DocumentWriteAuthorization>`
   signatures, the proof verification with the `document_write_purpose()`
   constant, the single enforcement body §W4.1 requires, and the new
   `DidRegistryError` variants.
4. `validate_methods(public_key, methods)` on the write path, extended with id
   uniqueness and the root-key duplicate refusal.
5. E1, E2 and E3.
6. `check_key_binding`'s purpose check and the new `SignerBinding::WrongPurpose`
   variant.

### Phase 2: Wiring

7. A proof on `RegisterRequest`, and a publication request that builds a
   document carrying methods, carried on the wire by `IDENTITY_PUBLISH_METHOD`
   and dispatched by `IdentityResolverNode::handle_envelope`.
8. The announce builder's separate `signer_did`.
9. A node crate attaching a registry, and registering
   `identity-document-write/v1` at startup.

## Key Files to Modify

| File                                                              | Change                                                                            |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `crates/octo-ident/src/derived_identity.rs`                       | `document_write_context` and `document_body` beside `request_context`             |
| `crates/octo-ident/src/rich_document.rs`                          | no type change; the landed `derivation` field gains its producer elsewhere        |
| `crates/octo-ident/src/registry.rs`                               | both write signatures, `DocumentWriteAuthorization`, the new error variants       |
| `crates/octo-ident/src/in_memory_did_registry.rs`                 | the new signatures                                                                |
| `crates/octo-ident-storage/src/did_registry.rs`                   | one enforcement body behind both write methods; `register` becomes the delegation |
| `crates/octo-protocol/src/dispatch.rs`                            | `check_key_binding`'s purpose check, returning `SignerBinding::WrongPurpose`      |
| `crates/octo-protocol/src/error.rs`                               | the new `SignerBinding::WrongPurpose` variant                                     |
| `crates/octo-identity-resolver-node/src/handlers/registration.rs` | a proof on the register request; a publication request                            |
| `crates/octo-protocol/src/payload_kind.rs`                        | `IDENTITY_PUBLISH_METHOD` and its response kind allocate the publication message  |
| `crates/octo-identity-resolver-node/src/node.rs`                  | `handle_envelope` dispatches `IDENTITY_PUBLISH_METHOD` to the publication handler |
| the announce builder                                              | `signer_did` separate from `from_did`                                             |

## Future Work

None. Every item is closed or settled in this revision:

- **A controller-authorized write.** Settled as outside this RFC's contract: the
  root key is the sole document-write authority (§W1, §W3). A controller
  authority would need a second proof purpose and a re-derivation of §W3's
  single-purpose argument, which is a separate decision and not a pending item
  of this RFC.
- **Service endpoints, controllers and capability delegations.** They are
  covered by W1's whole-document authorization, and `DidRegistry::register` and
  `register_in_chain` already accept a full `DidDocument` through the storage
  boundary; no additional request kind is required by this RFC.
- **Retention beyond the bound.** Settled by RFC-0984's retention seam and
  RFC-0985's configuration carrier, not by this RFC (§W7). §W7 no longer names
  a mission as the carrier.
- **The unit of `revoked_at` and its producer.** Closed: `revoked_at` is an
  epoch index defined by RFC-0985 §C8, `IDENTITY_PUBLISH_METHOD` carries
  `PublishMethodRequest` on the wire, and `IdentityResolverNode::handle_envelope`
  routes it to `RegisterHandler::handle_publication`, which authorizes and
  admits the method with its `revoked_at` and `derivation` fields.

## Rationale

The derivation RFC-0979 specifies is correct and stable: its label, info string
and three vectors have been recomputed independently in every review round and
have never disagreed. What was missing was never the derivation. It was a
**write path with an authority behind it**, and the review rounds recorded in
§Version History corrected prose about a mechanism that had never been specified.

This RFC specifies the mechanism, and it deliberately reuses the
existing proof construction rather than inventing a second one — the substrate
already derives an identity from a key, already binds a proof to a purpose and a
context, and already has a registry of purposes. What the tree lacked was a
caller that applied it to a document write.

Two decisions carry most of the weight. The proof is made by the **root** key
and not the operational key, because an operational key is exactly what a
compromised node yields. And the proof is **not stored**, because a stored proof
is a replayable one, and the one field it would have to exclude to survive a
revocation is the field whose replay is the failure RFC-0979 calls silent.

The third is the one this RFC found rather than inherited: the type has a place
to put an epoch — the landed `derivation: Option<OperationalKeyProvenance>`
field — but no producer populates it and no authorization artifact admits one.
Without those, publishing a method would have made RFC-0979's R3 _look_
satisfiable while leaving it unverifiable — which is the same class of defect as
RFC-0979's Q5 naming a mission that does not carry the work.

## Open Questions

**Q1 — the document-body layout and its vector — resolved.** §Algorithms pins
`document_body`'s byte layout: the DCS struct field ids, the collection
encoding, the six verification-method fields (including the `derivation`
present-or-absent pair) and RFC-0984 §R6's fields 6 and 7. TV-0983-4 and
TV-0983-5 publish the byte-exact body and context digest, computed with an
encoder independent of the tree's and exercised by `document_body_layout_is_pinned`
and `document_body_pins_retention_fields` in
`crates/octo-ident/src/derived_identity.rs`. §Determinism; §RFC-0008
Execution Class Mapping classify the encoding as pinned and Class A.

**Q2 — the provenance vocabulary collides with mission 0010's — resolved.**
Mission `0010-verification-relationships-and-key-rotation` is archived closed
and superseded by RFC-0979, RFC-0983, RFC-0984 and RFC-0985: no accepted RFC
allocates the W3C verification-relationship discriminator, so it is dropped, and
`OperationalPurpose` on `derivation` is the one provenance vocabulary on the
type. `capability_delegations` remains the document-level delegation field.

**Q3 — mission 0010 says the decision belongs in an RFC amendment — resolved.**
Mission `0010-verification-relationships-and-key-rotation` is archived closed as
superseded; the relationship vocabulary it proposed was not adopted, so no
separate amendment is needed. This RFC remains the document that puts an epoch on
the type: `VerificationMethod.derivation` carries `OperationalKeyProvenance`
(RFC-0979), and `VerificationMethod::derived` and `ed25519_derived` populate it.

**Q4 — may a third party publish on a holder's behalf?** §Roles names a
Publisher distinct from the holder, because RFC-0975's Decision 2 records the
same shape for the mint request. This RFC's W1 requires a root-key proof and
does not require the publisher to _be_ the holder. Whether a third-party
publisher is permitted is a policy question this RFC does not answer; RFC-0975
leaves the mint request's version open in the same way. **Settled as outside
this RFC's decision:** W1 admits any publisher that can produce the root-key
proof, so a third party holding the root key is indistinguishable from the
holder; delegating publish authority without the root key would require a second
proof purpose and is not part of this contract.

**Q5 — the resolver boundary's coordinator step — recorded and settled.**
`RegisterHandler::handle` refuses with `CoordinatorUnavailable` when
`write_coordinator` is `None`, and `IdentityResolverNodeConfig::write_coordinator`
defaults to `None` at every construction site. The publication wire route
(`IDENTITY_PUBLISH_METHOD` dispatched by `IdentityResolverNode::handle_envelope`
to `RegisterHandler::handle_publication`) exists, so a deployment must inject a
coordinator for a received publication to reach the registry. RFC-0979 Q10
records the same state. This is deployment configuration rather than an
unresolved question of this RFC.

**Q6 — RFC-0979's R2 and R7 must be amended on acceptance — resolved.**
RFC-0979 v0.20.0 applied this RFC's acceptance: R2 admits the third root-key use
(authorizing a document-content write) and R7 is restored (an operational key is
published and root-authorized before it signs). §W10's amendment is applied.

**Q7 — the identity-level revocation write is unauthenticated at the storage
boundary — settled as a scoped exclusion.** `DidRegistry::revoke(public_key)`
writes the `revoked` flag on the row with no proof parameter. `RevokeHandler`
verifies a `RevokeRequest` proof under `cipherocto/identity-revoke/v1` and binds
the target to the revoker's derived identity (RFC-0975 Rule P3), but a direct
call to `DidRegistry::revoke` bypasses that check. This RFC specifies the
document-content write contract only and does not change `revoke`'s signature;
identity-level revocation is a separate authority surface, and its handler path
is where the proof is enforced. A caller with direct storage access is trusted
local code — the same trust the storage boundary itself rests on — so this is a
stated residual of the identity-level path, not an obligation of this RFC. G1,
W4 and §Future Work therefore scope this RFC's guarantees to document-content
writes and claim nothing for `revoke`.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.10.0  | 2026-12-18 | **Q1 is resolved and the document-body layout is pinned.** §Algorithms states the byte layout of `document_body` over all eight fields (including RFC-0984 §R6's `retention_selection` and `retention_high_water`); §Test Vectors adds TV-0983-4 (byte-exact body and `document_write_context` digest) and TV-0983-5 (the empty document), computed with an encoder independent of the tree's; §Determinism; §RFC-0008 Execution Class Mapping classify the encoding as pinned and Class A. Q2 and Q3 are resolved by the archived closure of mission 0010; Q5 (coordinator state) and Q6 (RFC-0979 R2/R7) are recorded as resolved; Q7 is settled as a stated scoped exclusion. No requirement changed.                                                                                                                                                                                                                                            |
| 0.9.0   | 2026-12-18 | **Future Work is closed and the publication wire route is recorded.** `IDENTITY_PUBLISH_METHOD` and `IDENTITY_PUBLISH_METHOD_RESPONSE` allocate the publication message and `IdentityResolverNode::handle_envelope` dispatches it to `RegisterHandler::handle_publication`; §Implementation Phases Phase 2 and §Key Files name both sites. W7's E4 is settled against RFC-0984's retention seam instead of naming a mission as the carrier. §Future Work records every item as closed or settled: root-key-only authority admits no controller-authorized write, the whole-document write covers service endpoints/controllers/delegations, retention is RFC-0984's surface, and the `revoked_at` producer and authorization now exist.                                                                                                                                                                                                             |
| 0.8.0   | 2026-12-15 | Round-6 review response. §Rationale no longer says a verification method has nowhere to put an epoch and now names the landed `derivation` field; W5 and §Compatibility qualify the test-writer claim to code inside the workspace and name the workspace-external experiment; §RFC-0008 Execution Class Mapping and §Related RFCs state RFC-0957-A2 D8's key-history reclassification as a conditional.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 0.7.0   | 2026-12-15 | Round-5 review response. The Summary, Dependencies, Algorithms, Security Considerations and Related RFCs attribute `IdentityProof`, `ProofPurpose` and `identity_proof_body` to RFC-0976 and `request_context` to the landed helper in `crates/octo-ident/src/derived_identity.rs`; the Error Handling section no longer claims RFC-0975's error handling distinguishes `NoProofSupplied`; W5 and Compatibility name what is outside test targets rather than using prohibited production terminology; and §Rationale replaces the unsupported "ten review rounds" with the review rounds recorded in §Version History.                                                                                                                                                                                                                                                                                                                             |
| 0.6.0   | 2026-12-15 | Round-4 review response. W5 adds the reserved-epoch check the landed validator already performs and makes `validate_methods` return `Result<(), MethodSetViolation>` with the new `ReservedEpoch` variant; §RFC-0008 Execution Class Mapping classifies `document_body` and `document_write_context` as proof-required pending Q1 and the second write method's delegation as stateful, and attributes the key-history reclassification to RFC-0957-A2 D8; §Related RFCs corrects the RFC-0977 description and adds RFC-0957-A2; F2 is qualified as a registration producer, and the test table is described as three tests.                                                                                                                                                                                                                                                                                                                        |
| 0.5.0   | 2026-12-15 | Round-3 review response. Wording and tree-state corrections: F2, W5 and §Compatibility say the only verification-method writers are test targets, including integration-test targets that carry no `#[cfg(test)]` attribute; W3 states the domain-prefix condition for the concatenation collision; and §Determinism states that `register_in_chain` with `DEFAULT_CHAIN` addresses the same row as `register`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.4.0   | 2026-12-15 | Round-2 review response. Six Substantive findings fixed. The Data Structures lead no longer says the authorization carries a purpose, and W1 no longer lists an unregistered purpose as a proof-side failure. The Summary, Roles and Authorities grant are scoped to document-content writes. W10 and Q6 now state that RFC-0979's R2 conditions the change on acceptance while R7 still states the withdrawal and its Q7 says RFC-0983 does not restore it. `validate_methods` now takes the root public key as well as the method list. The RFC-0010 amendment now covers DidRegistry and DidRegistryError and RFC-0862's reproduced DidDocument shape.                                                                                                                                                                                                                                                                                           |
| 0.3.0   | 2026-12-15 | Round-1 review response. Ten Substantive findings fixed. `write_document` now supplies the constant `document_write_purpose()` and `DocumentWriteAuthorization` drops its caller-supplied purpose field. `DidRegistry::revoke` is recorded as a scoped exclusion with Q7 and the G1/W4/Summary/F7 claims narrowed to document-content writes. RFC-0010's differing `DidDocument`/`VerificationMethod` definitions are acknowledged and amended to the landed rich shapes. The stale RFC-0979 R3/R7 claims and Q6 are corrected, the VerificationMethod provenance claim no longer says it gains a field, W7 defines `max` on empty sets, W8 names the new `SignerBinding::WrongPurpose` variant, the write methods take `Option<&DocumentWriteAuthorization>`, the error taxonomy is made coherent (`NoProofSupplied`, wrapped `IdentityError`, named new variants), and the document_body determinism claim is retracted until Q1 pins the layout. |
| 0.2.2   | 2026-12-11 | **The method's field order matches the landed type.** §Data Structures declared `custody` before `derivation` and §Algorithms enumerated the six method fields in that order, while the landed type declares `derivation` at index 4 and `custody` at index 5. §`document_body` assigns each field its id at its declaration index, so an implementation reading this RFC and one reading source assigned different ids to `custody` and `derivation` and produced different signed document bodies. Both sites are reordered to the landed declaration order, and §Algorithms now states that the order is the landed type's because the ids are declaration-index based.                                                                                                                                                                                                                                                                          |
| 0.2.1   | 2026-12-11 | **The claim sweep is completed across the corpus.** §The gap this RFC found while drafting it no longer says `VerificationMethod` has no field that can carry `key_epoch`: the type carries `derivation: Option<OperationalKeyProvenance>` with `key_epoch`, so the gap is restated as a missing producer (RFC-0979's Q5) and a missing authorization artifact (Q7), which this RFC supplies. §W6 no longer says the field is one R3 needs and does not have, and the Compatibility section no longer says `VerificationMethod` gains a field — the shape does not change. The two `revoked_at` sites now state the unit is an epoch index (RFC-0985 §C8) and that a method with `derivation: None` reports `SignatureValidity::Undecidable`.                                                                                                                                                                                                       |
| 0.2.0   | 2026-12-11 | Round-1 fix for the incomplete enforcement point. Names `DidRegistry::register_in_chain` as the second write method (new fact F7), requires the authorization parameter on both, and adds W4.1: one enforcement body reached through both names, with the delegation direction forced by the trait default. E2 and E3 are chain-scoped. G2's metric and three named tests cover the second door                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.1.0   | 2026-12-10 | Initial draft. Specifies the proof-carrying document write, the storage boundary as enforcement point, method-set validation on the write path, derivation provenance on a verification method, the enforceable epoch rules, the dispatcher's purpose check, and the amendment RFC-0979's R2 and R7 require                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

## Related RFCs

| RFC         | Relationship                                                                                                                                       |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0979    | The derivation this RFC makes publishable. Its R2 and R7 require amendment (§W10, Q6); its Q5, Q7 and Q10 are what this RFC closes                 |
| RFC-0975    | The key-holder proof boundary, applied unchanged. Rules P1, P2 and P3; its proof types are RFC-0976's                                              |
| RFC-0976    | The derived-identity rules and the proof's construction and canonical body: B1, B2, B3, G1, G4, G5                                                 |
| RFC-0010    | `DidDocument`, `VerificationMethod`, `DidRegistry` and `DidRegistryError`; this RFC amends them to the landed shapes (§Algorithms)                 |
| RFC-0009    | The algorithm registry a proof's algorithm is dispatched through; `CustodyPosture`                                                                 |
| RFC-0872    | Envelope construction; the `signer_did`/`from_did` separation §W9 requires                                                                         |
| RFC-0862    | The write coordinator whose authority is out of scope here; its reproduced RFC-0010 `DidDocument` shape is covered by this RFC's amendment         |
| RFC-0853    | The overlay-identity rotation shape mission 0010 proposes to reuse                                                                                 |
| RFC-0981    | Its promotion condition 6 requires RFC-0979 to be accepted, or D4b re-specified. This RFC is what makes RFC-0979's output usable                   |
| RFC-0982    | Its promotion condition 8 carries the same requirement on RFC-0979                                                                                 |
| RFC-0977    | The Propagation Model; its §RFC-0008 Execution Class Mapping is the class-mapping reference                                                        |
| RFC-0957-A2 | Revocation authority and convergence; its D8 states that consulting an identity's key history would reclassify the attribution path out of class A |
