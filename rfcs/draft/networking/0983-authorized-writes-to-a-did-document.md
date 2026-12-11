---
title: "RFC-0983: Authorized Writes to a DID Document"
status: Draft
version: 0.2.2
created: 2026-12-10
updated: 2026-12-11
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

Draft (2026-12-11), v0.2.1.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

Specify the authorization every write to a DID document carries, so that an
identity's **root key** decides what its document may contain, and so that a
**derived operational key** can be published as a verification method and
subsequently admitted by a dispatcher.

RFC-0979 specifies a derivation whose output no dispatcher can admit: no path
publishes a verification method, nothing authorizes one to be added, and the
document carries no artifact that could carry an authorization. This RFC
specifies the missing surface. It adds a key-holder proof to the write path,
makes the **storage boundary** the enforcement point, gives a verification
method the provenance that RFC-0979's epoch discipline needs in order to be
checkable at all, and closes the two ways an unauthorized write currently
succeeds.

The proof reuses RFC-0975's existing construction — `IdentityProof`,
`ProofPurpose`, `request_context`, `resolve_actor` — with **no new
cryptography and no parallel abstraction**. What is new is the write contract
and the checks that contract obliges.

## Dependencies

**Requires:**

- RFC-0975 — the key-holder proof construction this RFC applies unchanged.
- RFC-0976 — the derived-identity rules the proof is verified under.
- RFC-0010 — `DidDocument` and `VerificationMethod`, both of which this RFC
  extends.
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

| Goal | Target                                                                                | Metric                                                                                                                     |
| ---- | ------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| G1   | No document write succeeds without the identity's root key                            | Zero successful unauthorized writes in a test that forges one                                                              |
| G2   | The enforcement point is the boundary that stores, not only the handler above it      | A direct `DidRegistry::register` call without a proof is refused, and so is a direct `DidRegistry::register_in_chain` call |
| G3   | RFC-0979's epoch monotonicity is checkable from the document for every retained epoch | A write that regresses or resurrects an epoch is refused                                                                   |
| G4   | No write can persist a document that cannot subsequently be read                      | An over-bound write is refused rather than persisted                                                                       |
| G5   | No new cryptographic construction                                                     | Zero new primitives; `IdentityProof` and `request_context` reused                                                          |

## Motivation

### What is missing, measured

Four facts, each read from source rather than from RFC-0979's account of them.

| #   | Fact                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Where                                                                                                                                              |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| F1  | `RegisterRequest` carries `canonical_did`, `public_key` and `revoked`, and **no key-holder proof**. `RevokeRequest` in the same module carries `revoker_public_key` and `revoker_proof: IdentityProof`                                                                                                                                                                                                                                                                                   | `crates/octo-identity-resolver-node/src/handlers/registration.rs` §Request payload for `IDENTITY_REGISTER`, §Request payload for `IDENTITY_REVOKE` |
| F2  | `RegisterRequest::document()` builds its document with `..Default::default()`, so `verification_methods` is **always empty**. It is the only `DidDocument` producer inside the workspace                                                                                                                                                                                                                                                                                                 | same module, §Construct the `DidDocument`                                                                                                          |
| F3  | `DidDocument` carries `public_key`, `revoked`, `service_endpoints`, `controllers`, `verification_methods` and `capability_delegations`. It has **no authorization, signature or proof field**                                                                                                                                                                                                                                                                                            | `crates/octo-ident/src/registry.rs` §DID document                                                                                                  |
| F4  | `StoolapDidRegistry::register` checks only that `doc.public_key` equals the key passed, then rewrites all four rich columns **wholesale**. It calls no method-set validation                                                                                                                                                                                                                                                                                                             | `crates/octo-ident-storage/src/did_registry.rs` §`impl DidRegistry for StoolapDidRegistry`                                                         |
| F5  | `check_key_binding` admits a signing key only when it is an **unrevoked verification method** of `from_did`'s document, and it runs only inside `if let Some(registry)`                                                                                                                                                                                                                                                                                                                  | `crates/octo-protocol/src/dispatch.rs` §`check_key_binding`, §`verify_all`                                                                         |
| F6  | **No node crate attaches a registry.** The only two callers of `with_key_registry` are an integration-test target and the dispatcher's own test module                                                                                                                                                                                                                                                                                                                                   | `crates/octo-protocol/src/dispatch.rs`, `crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs`                                           |
| F7  | **`DidRegistry` has two write methods, and the shipped storage overrides both independently.** `register` and `register_in_chain` are separate trait items with separate bodies in `StoolapDidRegistry`: each re-derives the hash, re-encodes all four rich columns, re-runs the `SELECT` and re-checks `revoked`. The trait's **default** `register_in_chain` forwards to `register`, so an implementation that overrides only `register` has one write path — the shipped one does not | `crates/octo-ident/src/registry.rs` §`DidRegistry`, `crates/octo-ident-storage/src/did_registry.rs` §`impl DidRegistry for StoolapDidRegistry`     |

F7 is the fact this RFC's first revision missed, and it changes the shape of the
fix. A specification that names `register` as _the_ enforcement point leaves
`register_in_chain` as an unverified second door into the same table: a caller
that invokes it directly bypasses W1, W4, W5 and W7 entirely, because the
authorization parameter would be attached to the other method. **§W4.1 closes it
by requiring one enforcement body rather than two.**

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

The consequence is sharper than RFC-0979 records. RFC-0979's R3 says a retired
epoch is retained as a verification method carrying `revoked_at`, and says
"MUST NOT reuse a retired epoch" is "checkable against the epochs still
retained and unverifiable for the ones evicted". That understates it. **A method
whose `derivation` is `None` leaves the rule unverifiable even for retained
epochs**, because nothing in the document says which epoch that method belongs
to: a verifier holding `{current, retired}` cannot order the two, and cannot
tell whether the current key is epoch 3 or epoch 9. That is exactly the state
`VerificationMethod::signature_validity()` reports as
`SignatureValidity::Undecidable` rather than guessing.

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
   only actor that may authorize a write to that identity's document. Stable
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
   point. `DidRegistry` exposes **two** write methods (F7), and §W4.1 requires
   them to share **one** enforcement body: it re-verifies the proof, validates the
   method set, enforces the epoch rules and persists.
5. **Dispatcher** — `check_key_binding`. Reads a stored document and decides
   admission. Does **not** re-verify authorization; §W8 states why, and what it
   costs.
6. **Write coordinator** — mediates cross-instance writes. Its own authority is
   RFC-0862's and is out of scope here; §Out-of-scope roles.

### Authorities

| Action                                      | Granting role     | Scope               | Expiry               | Audit trail                                         |
| ------------------------------------------- | ----------------- | ------------------- | -------------------- | --------------------------------------------------- |
| Authorize a write to an identity's document | Identity holder   | write, own document | permanent, key-bound | the proof itself, plus the persisted document       |
| Verify a write's authorization              | Storage boundary  | none — it verifies  | stateless            | the refusal, which names the identity and the check |
| Admit a signer                              | Dispatcher        | none — it reads     | stateless            | the `SignerBinding` variant returned                |
| Mediate a write across instances            | Write coordinator | write, one shard    | election-bounded     | the WAL append                                      |

### Role transitions

| Transition                | Trigger                           | Deterministic? | Side effects                        | Signing requirement         |
| ------------------------- | --------------------------------- | -------------- | ----------------------------------- | --------------------------- |
| Holder authorizes a write | a document state is chosen        | yes            | none until the write lands          | root key, over the document |
| Document is persisted     | either write method accepts       | yes            | the four rich columns are rewritten | already discharged          |
| Method is retired         | a write marks `revoked_at`        | yes            | the method stops being admitted     | root key, over the document |
| Epoch is retired          | a write omits or revokes a method | yes            | the epoch leaves the document       | root key, over the document |

There is no transition that grants a second party authority over an identity's
document, and no role that may write one without the root key's proof.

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

### Role/Authority Coverage Table

| Role              | Identifier                                      | Authority Scope     | Lifecycle                                           | Source/Ref           |
| ----------------- | ----------------------------------------------- | ------------------- | --------------------------------------------------- | -------------------- |
| Identity holder   | canonical DID from the root key                 | write, own document | key-bound; a rotated root is a different identity   | RFC-0976 B1, Rule G1 |
| Publisher         | the request's carried root key                  | submit only         | stateless — it holds no authority of its own        | RFC-0975 Rule P1     |
| Resolver boundary | `RegisterHandler`                               | none — it verifies  | stateless with justification: a validating function | this RFC §W4         |
| Storage boundary  | `DidRegistry::register` and `register_in_chain` | none — it verifies  | stateless with justification: a validating function | this RFC §W4, §W4.1  |
| Dispatcher        | `check_key_binding`                             | none — it reads     | stateless with justification: a lookup              | this RFC §W8         |
| Write coordinator | RFC-0862's elected writer                       | write, one shard    | election-bounded                                    | RFC-0862             |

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

**The write authorization.** A new type in `octo-ident`, carrying the purpose
and the proof. It is not stored in the document (§W2 explains why it cannot be).

```rust
/// The authorization a write to a DID document carries.
pub struct DocumentWriteAuthorization {
    /// The registered purpose this write is made under.
    pub purpose: ProofPurpose,
    /// The root key's proof over the document being written.
    pub proof: IdentityProof,
}
```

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

**The method's provenance.** `VerificationMethod` gains one field. It is a
single `Option` rather than two independent ones so that a purpose without an
epoch, or an epoch without a purpose, is unrepresentable:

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
encoding inside a signed body would invert the layering. `request_context` is
RFC-0975's, unchanged.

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
])
```

Each element of `verification_methods` is itself a DCS struct over the method's
six fields — `id` as its raw 16 bytes, `algorithm_id` as its raw 16 bytes,
`public_key`, `revoked_at` as a present-or-absent encoding, `derivation` as a
present-or-absent pair, and `custody` as its discriminant byte. The order is the
landed type's declared order, because §`document_body` assigns each field its id
at its declaration index.

> **The exact byte layout of `document_body` is not pinned by this revision.**
> §Test Vectors states what is pinned and what is outstanding, and this RFC
> does not claim a document-level vector it has not computed.

**Verification.** The storage boundary recomputes the context from the document
it was handed and calls RFC-0975's `resolve_actor`. There is **one** such body,
reached through both write methods (§W4.1):

```text
write_document(chain_id, public_key, doc, authorization):
    if doc.public_key != public_key:            refuse HashMismatch
    context = document_write_context(doc)
    resolve_actor(doc.public_key, &authorization.purpose, &context, &authorization.proof)?
                                                refuse on any error
    validate_methods(doc.verification_methods)? refuse on any error
    enforce_epoch_rules(stored(chain_id), doc)? refuse on any error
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

**W1 — every document write carries the root key's proof.** A write to an
identity's DID document MUST carry a key-holder proof made by that identity's
**root** key, over the document being written. An implementation MUST NOT
accept a write whose proof is absent, invalid, made under an unregistered
purpose, or made by a key other than the document's root key.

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
MUST be taken under `cipherocto/did-document-write/v1`. An implementation MUST
refuse a proof made under any other purpose.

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
for both. With two fixed domains of different lengths, a crafted body could
therefore make one concatenation equal another. **The purpose is in the signed
body** — `identity_proof_body` binds the purpose, the context and the identity
— so a proof made for one protocol's domain does not verify under another's
purpose. That is the property, and it is why W3's single purpose must be
registered rather than assumed: an unregistered purpose is the only way to
reach a default, and a default would be a second spelling of the same write.

**W4 — the storage boundary is the enforcement point.** Every method on
`DidRegistry` that **writes a document** MUST verify the authorization itself.
An implementation MUST NOT rely on a handler above it having verified, because a
direct call to the registry is a path that bypasses every handler, and RFC-0979
records that this is the exposure that actually exists today.

`DidRegistry` has two such methods (F7): `register` and `register_in_chain`.
**Both** MUST carry the `&DocumentWriteAuthorization` parameter and **both**
MUST enforce W1, W3, W5 and W7. An implementation that enforces on one and not
the other has not implemented this RFC — it has implemented a door and a wall.

This changes the trait's signature. Both methods gain the parameter, and every
implementation of `DidRegistry` — including the in-memory one — MUST verify. The
tree is pre-production, so the old signatures are deleted in the same change.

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
so G2's metric names the check, and it is two tests rather than one:

| Test                                      | What it does                                                            | Refuses if                                                           |
| ----------------------------------------- | ----------------------------------------------------------------------- | -------------------------------------------------------------------- |
| `register_refuses_without_proof`          | calls `register` directly, with no authorization                        | W1 — no proof at all                                                 |
| `register_in_chain_refuses_without_proof` | calls `register_in_chain` directly, with no authorization               | W4 — the second door is closed                                       |
| `both_write_methods_refuse_identically`   | feeds one document through both methods against equivalent stored state | W4.1 — the two methods disagree, which is the drift the rule forbids |

The third is the one that catches a partial implementation. The first two can
both pass on an implementation that still carries two bodies, as long as both
bodies happen to verify; the third fails when one body is later edited and the
other is not.

**W5 — the method set is validated before it is persisted.** The write path
MUST refuse a document whose `verification_methods` fails validation, rather than
persisting it. Validation MUST cover:

| Check                                            | Why                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| count ≤ `MAX_VERIFICATION_METHODS`               | `validate_methods` is called only from the decode and migration paths today, never from the write path. An over-bound write therefore **succeeds**, and every subsequent `resolve` fails — which `check_key_binding` maps to `AuthorizationFailed`, refusing **every** signature from that identity including the current epoch. An identity that exceeds the bound does not get a refusal; it becomes unverifiable |
| each key non-empty and ≤ `MAX_PUBLIC_KEY_LEN`    | the same validator already checks this on decode; a write path that skips it lets an unbounded blob be persisted                                                                                                                                                                                                                                                                                                    |
| `id` unique within the document                  | two methods sharing an `id` produce an identical signable prefix, so per-key revocation cannot tell them apart. `VerificationMethod::new` documents uniqueness as the writer's obligation and enforces nothing                                                                                                                                                                                                      |
| no method carries the document's root public key | `check_key_binding` tests `doc.public_key == signer_key` **first** and maps it to `RootKey`, which is refused. A method duplicating the root key is dead on arrival, and persisting one is a footgun the writer cannot see                                                                                                                                                                                          |

Publication is what makes all four reachable: no code outside `#[cfg(test)]`
writes any verification method today, so none of these can fire. This RFC is
what makes them reachable, so this RFC is what must close them.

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

**E4 — reuse of an evicted epoch is not detectable, and this RFC does not
claim otherwise.** If the stored document no longer holds a method for `(P, e)`
at all — because a previous write omitted it, and the bound evicted it — then a
later write presenting `(P, e)` cannot be distinguished from a first
publication. Detection requires retention, and retention is bounded at
`MAX_VERIFICATION_METHODS = 2`. Closing E4 is a retention decision, which is
mission `0010-verification-relationships-and-key-rotation`'s third scope item
and not this RFC's.

Stating E4 as unenforceable is the point. A rule the boundary cannot check
MUST NOT be written as a MUST on the boundary.

**W8 — the dispatcher admits a published method, and refuses a cross-purpose
one.** `check_key_binding` MUST admit an unrevoked verification method of
`from_did`'s document as the signer for `Authorization::Signature`, and MUST
refuse an unrevoked method whose `derivation` names a purpose other than
`envelope-sign`.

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
for the same reason. **This RFC is that artifact.** The third use returns, and
RFC-0979's R2 and R7 must be amended to say so rather than left asserting a
withdrawal whose ground has been removed.

The use is consistent with the cold-root posture, and the distinction is worth
stating: the root signs **state transitions**, never traffic. A document write
is a rare, deliberate act of the same category as rotation linkage. A root that
signs a rotation and a root that signs a document write are both cold; a root
that signs envelopes is not, and remains forbidden.

### Lifecycle Requirements

The stateful actor is the **document**, and its states are:

| State                  | Entered by                                     | Exited by                                            | Deterministic? | Signing requirement         |
| ---------------------- | ---------------------------------------------- | ---------------------------------------------------- | -------------- | --------------------------- |
| Unregistered           | —                                              | a first write                                        | yes            | root key, over the document |
| Registered, no methods | a first write                                  | a write that adds a method                           | yes            | root key, over the document |
| Holding methods        | a write that adds, rotates or revokes a method | a write that omits every method                      | yes            | root key, over the document |
| Revoked                | `DidRegistry::revoke`                          | nothing — both write methods return `AlreadyRevoked` | yes            | RFC-0010's path, unchanged  |

There is no state in which a document's method set changes without a root-key
proof, and no state from which a revoked identity returns.

### Determinism Requirements

`document_body` is a total function of the document's fields, and DCS's struct
encoding uses declaration order, so two implementations given one document
produce one byte string. `request_context` is BLAKE3 over a fixed concatenation
and is deterministic.

The write path's epoch rules read the **stored** document, so the outcome of a
write depends on the stored state and not only on the request. That is intended —
E2 and E3 are meaningless otherwise — and it means a write is not idempotent
across a changed document. An implementation MUST NOT cache a write's outcome.

**A write's outcome is a function of `(chain_id, public_key, doc,
authorization)` and the stored row for that namespace.** `register` and
`register_in_chain` differ only in the namespace argument, so a document written
through one is not thereby written through the other, and E2's monotonicity is
checked per namespace. An implementation MUST NOT consult another namespace's
row to decide a write.

### RFC-0008 Execution Class Mapping

| Path                                         | Class                               | Reason                                                                                                  |
| -------------------------------------------- | ----------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `document_body`, `document_write_context`    | A — pure                            | no I/O, no clock, no storage; a total function of the document's fields                                 |
| the write path's verification and validation | A for the checks, B for the read    | the checks are pure; E2 and E3 read the stored document, which is state                                 |
| the write path's persist                     | B — stateful, single-writer         | it rewrites four columns under the existing row lock                                                    |
| the second write method's delegation         | A — pure                            | it forwards one argument and returns; §W4.1 requires it to carry no body of its own                     |
| `check_key_binding`                          | B — reads an identity's key history | it consults a registry; RFC-0977 records that consulting key history reclassifies a path out of class A |

### Error Handling

| Condition                                  | Refusal                                    | Fail-closed? |
| ------------------------------------------ | ------------------------------------------ | ------------ |
| proof absent or invalid                    | `IdentityError::ProofInvalid`              | yes          |
| proof names an algorithm the process lacks | `IdentityError::UnknownAlgorithm`          | yes          |
| purpose not registered                     | `IdentityError::PurposeNotRegistered`      | yes          |
| document's key is not the key passed       | `DidRegistryError::HashMismatch`           | yes          |
| method set fails validation                | a new `DidRegistryError::InvalidMethodSet` | yes          |
| epoch rule violated                        | a new `DidRegistryError::EpochViolation`   | yes          |
| stored record is revoked                   | `DidRegistryError::AlreadyRevoked`         | yes          |

The two new variants are additions to `DidRegistryError`, which already requires
that implementations return only its variants. A refusal MUST name the identity
and the check that failed — RFC-0975's pattern, because an operator reading it
has to see which identity was claimed and which was proved.

**Every row above applies to both write methods.** A refusal that one method
returns and the other does not is a W4.1 violation, not a difference in policy:
the two methods are one enforcement body behind two names.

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

**Proof forgery.** The proof is an Ed25519 signature over RFC-0975's
`identity_proof_body`, verified through `resolve_actor`. Forging it requires the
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

| Threat                                                             | Impact                                                                   | Mitigation                                                                                                         |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------ |
| A caller with the root **public** key files methods on an identity | methods it chose are admitted as signers                                 | §W1 and §W4: the write requires a proof from the root **private** key, verified at the storage boundary            |
| A compromised node authorizes its own successor                    | an attacker extends its own access indefinitely                          | §W1: the operational key cannot authorize a write; only the root can                                               |
| A stored proof is replayed to un-revoke a retired key              | a retired key signs again, silently                                      | §W2: no proof is stored. §W7, rule E3: a revoked epoch cannot be re-published as unrevoked even with a fresh proof |
| A rotation regresses to an earlier epoch                           | a superseded key becomes current                                         | §W7, rule E2                                                                                                       |
| An identity publishes three methods and bricks itself              | every signature from that identity is refused, including the current one | §W5: the bound is validated on the write path, not only on decode                                                  |
| A `key-agreement` key is published and used to sign                | cross-purpose use, which R4 exists to prevent                            | §W8: the admission check refuses a method whose provenance names another purpose                                   |
| Two methods share an id                                            | per-key revocation cannot tell them apart                                | §W5: id uniqueness is validated on the write path                                                                  |
| A caller writes through the **other** write method                 | the authorization parameter on `register` is bypassed entirely           | §W4: both methods carry the parameter. §W4.1: one enforcement body behind both names                               |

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

- `DidRegistry::register` **and** `DidRegistry::register_in_chain` gain a
  parameter. The old signatures are **deleted in the same change**, and every
  implementation — including the in-memory one — moves with it. The shipped
  storage's two independent bodies collapse into one plus a delegation (§W4.1).
- `VerificationMethod` already carries `derivation`; this RFC constrains what a
  writer MUST populate in it (§W6) and adds no field, so the type's borsh
  encoding does not change here. No method has ever been written outside
  `#[cfg(test)]`, so there is no stored data to migrate.
- `DidRegistryError` gains two variants.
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

**Outstanding, and required before this RFC leaves Draft.** A byte-exact vector
over `document_body` for a document carrying one method, pinning the DCS layout
of all six document fields and all six method fields. This revision does **not**
publish one, and does not claim one: the exact DCS encoding of a
present-or-absent field and of a nested collection has not been computed
independently, and a vector that pins an encoding nobody has checked is worse
than no vector.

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
2. `OperationalKeyProvenance` and `VerificationMethod::derivation`.
3. `register`'s **and** `register_in_chain`'s new signatures, the proof
   verification, the single enforcement body §W4.1 requires, and the two new
   `DidRegistryError` variants.
4. `validate_methods` on the write path, extended with id uniqueness and the
   root-key duplicate refusal.
5. E1, E2 and E3.
6. `check_key_binding`'s purpose check.

### Phase 2: Wiring

7. A proof on `RegisterRequest`, and a publication request that builds a
   document carrying methods.
8. The announce builder's separate `signer_did`.
9. A node crate attaching a registry, and registering
   `identity-document-write/v1` at startup.

## Key Files to Modify

| File                                                              | Change                                                                            |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `crates/octo-ident/src/derived_identity.rs`                       | `document_write_context` and `document_body` beside `request_context`             |
| `crates/octo-ident/src/rich_document.rs`                          | `OperationalKeyProvenance`, `VerificationMethod::derivation`                      |
| `crates/octo-ident/src/registry.rs`                               | both write signatures, `DocumentWriteAuthorization`, two error variants           |
| `crates/octo-ident/src/in_memory_did_registry.rs`                 | the new signatures                                                                |
| `crates/octo-ident-storage/src/did_registry.rs`                   | one enforcement body behind both write methods; `register` becomes the delegation |
| `crates/octo-protocol/src/dispatch.rs`                            | `check_key_binding`'s purpose check                                               |
| `crates/octo-identity-resolver-node/src/handlers/registration.rs` | a proof on the register request; a publication request                            |
| the announce builder                                              | `signer_did` separate from `from_did`                                             |

## Future Work

- **A controller-authorized write.** `DidDocument` carries `controllers`, and a
  controller writing a method on a controlled identity is a second authority.
  It would need a second proof purpose, and §W3's single-purpose argument would
  have to be re-derived.
- **Service endpoints, controllers and capability delegations.** They are
  covered by W1's write authorization today — the whole document is signed —
  but no request kind publishes them. The shape is the same.
- **Retention beyond the bound.** Closing §W7's rule E4 requires keeping evicted
  epochs somewhere, which is mission
  `0010-verification-relationships-and-key-rotation`'s third scope item.
- **The unit of `revoked_at`.** Settled: it is an epoch index, defined by
  RFC-0985 §C8 and carried by the landed type. What remains is the producer that
  populates it (RFC-0979's Q5) and the authorization artifact that admits it
  (RFC-0979's Q7).

## Rationale

The derivation RFC-0979 specifies is correct and stable: its label, info string
and three vectors have been recomputed independently in every review round and
have never disagreed. What was missing was never the derivation. It was a
**write path with an authority behind it**, and ten review rounds corrected
prose about a mechanism that had never been specified.

This RFC specifies the mechanism, and it deliberately reuses RFC-0975's
existing proof construction rather than inventing a second one — the substrate
already derives an identity from a key, already binds a proof to a purpose and a
context, and already has a registry of purposes. What the tree lacked was a
caller that applied it to a document write.

Two decisions carry most of the weight. The proof is made by the **root** key
and not the operational key, because an operational key is exactly what a
compromised node yields. And the proof is **not stored**, because a stored proof
is a replayable one, and the one field it would have to exclude to survive a
revocation is the field whose replay is the failure RFC-0979 calls silent.

The third is the one this RFC found rather than inherited: a verification
method has nowhere to put an epoch, and an id is not a place to put one. Without
that field, publishing a method would have made RFC-0979's R3 _look_ satisfiable
while leaving it unverifiable — which is the same class of defect as RFC-0979's
Q5 naming a mission that does not carry the work.

## Open Questions

**Q1 — the document-body vector.** §Test Vectors publishes the context
construction and records the document-level vector as outstanding. It must be
computed by an implementation independent of the tree's before this RFC leaves
Draft.

**Q2 — the provenance vocabulary collides with mission 0010's.** Mission
`0010-verification-relationships-and-key-rotation`'s second scope item proposes
a **key epoch and successor linkage** on `VerificationMethod`, reusing RFC-0853's
overlay-identity rotation shape, and its first proposes a W3C **verification
relationship** — authentication, assertion, key agreement, capability
invocation. This RFC's `derivation` field carries a `(purpose, epoch)` pair
using RFC-0979's allocated `OperationalPurpose`. **These are three vocabularies
on one type, and only two of them are the same axis.** The relationship says what
a key is _for_ in the W3C sense; the purpose says what RFC-0979 derived it
_for_; "key agreement" appears in both. This RFC reuses `OperationalPurpose`
because RFC-0979's R4 requires one allocated spelling, and does **not** decide
the reconciliation. Mission 0010 is open and unclaimed, and this RFC does not
edit it; the overlap is recorded here so the maintainer decides it once.

**Q3 — mission 0010 says the decision belongs in an RFC amendment.** Its own
text: the relationship vocabulary "should be made once, in an RFC amendment,
rather than discovered by whichever consumer needs it first". This RFC is not
that amendment — it specifies the write path, not the relationship vocabulary —
but it is the first document to put an epoch on the type, which is the decision
mission 0010 was waiting for. **This RFC does not claim to close mission 0010's
question.**

**Q4 — may a third party publish on a holder's behalf?** §Roles names a
Publisher distinct from the holder, because RFC-0975's Decision 2 records the
same shape for the mint request. This RFC's W1 requires a root-key proof and
does not require the publisher to _be_ the holder. Whether a third-party
publisher is permitted is a policy question this RFC does not answer; RFC-0975
leaves the mint request's version open in the same way.

**Q5 — the resolver boundary's coordinator step.** `RegisterHandler::handle`
refuses with `CoordinatorUnavailable` because every construction site passes
`write_coordinator: None`. This RFC does not change that, and a publication path
that cannot reach the registry is not a publication path. Wiring a coordinator is
RFC-0862's business; the interaction is recorded because a reader will otherwise
assume W1 makes publication reachable today.

**Q6 — RFC-0979's R2 and R7 must be amended.** §W10. RFC-0979 currently asserts
a two-use limit and a withdrawn R7, both on the ground that no artifact could
carry the authorization. This RFC is that artifact. Until RFC-0979 is amended,
the two documents contradict each other, and the contradiction is a Draft
asserting a withdrawal whose ground is gone.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.2.2   | 2026-12-11 | **The method's field order matches the landed type.** §Data Structures declared `custody` before `derivation` and §Algorithms enumerated the six method fields in that order, while the landed type declares `derivation` at index 4 and `custody` at index 5. §`document_body` assigns each field its id at its declaration index, so an implementation reading this RFC and one reading source assigned different ids to `custody` and `derivation` and produced different signed document bodies. Both sites are reordered to the landed declaration order, and §Algorithms now states that the order is the landed type's because the ids are declaration-index based.                                                                    |
| 0.2.1   | 2026-12-11 | **The claim sweep is completed across the corpus.** §The gap this RFC found while drafting it no longer says `VerificationMethod` has no field that can carry `key_epoch`: the type carries `derivation: Option<OperationalKeyProvenance>` with `key_epoch`, so the gap is restated as a missing producer (RFC-0979's Q5) and a missing authorization artifact (Q7), which this RFC supplies. §W6 no longer says the field is one R3 needs and does not have, and the Compatibility section no longer says `VerificationMethod` gains a field — the shape does not change. The two `revoked_at` sites now state the unit is an epoch index (RFC-0985 §C8) and that a method with `derivation: None` reports `SignatureValidity::Undecidable`. |
| 0.2.0   | 2026-12-11 | Round-1 fix for the incomplete enforcement point. Names `DidRegistry::register_in_chain` as the second write method (new fact F7), requires the authorization parameter on both, and adds W4.1: one enforcement body reached through both names, with the delegation direction forced by the trait default. E2 and E3 are chain-scoped. G2's metric and three named tests cover the second door                                                                                                                                                                                                                                                                                                                                               |
| 0.1.0   | 2026-12-10 | Initial draft. Specifies the proof-carrying document write, the storage boundary as enforcement point, method-set validation on the write path, derivation provenance on a verification method, the enforceable epoch rules, the dispatcher's purpose check, and the amendment RFC-0979's R2 and R7 require                                                                                                                                                                                                                                                                                                                                                                                                                                   |

## Related RFCs

| RFC      | Relationship                                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0979 | The derivation this RFC makes publishable. Its R2 and R7 require amendment (§W10, Q6); its Q5, Q7 and Q10 are what this RFC closes |
| RFC-0975 | The key-holder proof construction, applied unchanged. Rules P1, P2 and P3                                                          |
| RFC-0976 | The derived-identity rules the proof is verified under: B1, B3, G1, G4, G5                                                         |
| RFC-0010 | `DidDocument` and `VerificationMethod`, both extended here                                                                         |
| RFC-0009 | The algorithm registry a proof's algorithm is dispatched through; `CustodyPosture`                                                 |
| RFC-0872 | Envelope construction; the `signer_did`/`from_did` separation §W9 requires                                                         |
| RFC-0862 | The write coordinator whose authority is out of scope here                                                                         |
| RFC-0853 | The overlay-identity rotation shape mission 0010 proposes to reuse                                                                 |
| RFC-0981 | Its promotion condition 6 requires RFC-0979 to be accepted, or D4b re-specified. This RFC is what makes RFC-0979's output usable   |
| RFC-0982 | Its promotion condition 8 carries the same requirement on RFC-0979                                                                 |
| RFC-0977 | Determinism classes; §RFC-0008 Execution Class Mapping records that reading key history reclassifies a path                        |
