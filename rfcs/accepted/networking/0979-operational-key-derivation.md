---
title: "RFC-0979: Operational Key Derivation From a Root Identity Key"
status: Accepted
version: 0.24.0
created: 2026-12-05
updated: 2026-12-18
authors:
  - CipherOcto Core Team
related:
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0010 (Process): Canonical OctoID Identifier Codec
  - RFC-0976 (Networking): Derived Identity and the Gate
  - RFC-0858 (Networking): Onion Relay Routing
---

# RFC-0979: Operational Key Derivation From a Root Identity Key

## Status

Accepted (2026-12-16), v0.24.0.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

Specify the labelled derivation that turns an identity's **root key** into a
rotatable **operational key**, so that a DID can outlive the keys that sign on
its behalf.

The identity substrate already separates the two: a DID document carries one
root key plus a set of verification methods, and the canonical hash covers only
the root, so adding or changing a verification method does not move the DID.
What is missing is the derivation that produces an operational key from the
root, and the rules that keep the root cold.

## Motivation

A root key that signs envelopes is a root key that is exposed. Every signature
is an opportunity to leak it, and a compromise of it is a compromise of the
identity — including the reputation anchored to the DID.

The intended posture is the opposite: the root key is held cold and is used
only to derive operational keys and to sign rotation and revocation linkage.
Operational keys sign envelopes, and are rotated. The DID, and the reputation
anchored to it, does not move when they rotate.

RFC-0853 specifies the rotation shape — signed successor linkage, a revocation
carrying the compromised key and its successor, retroactive validity for
signatures made before the revocation epoch — but for overlay identity, not for
a DID document's verification methods.

## Why this is a new RFC and not an amendment to RFC-0858

This was surveyed rather than assumed. RFC-0858 §4.1 carries the onion family's
labelled derivations, and four properties put it at the wrong home for this
derivation. Q1 records the table's scope, settled in v0.22.0 as RFC-0858's own
labelled derivations; this RFC's label is one of thirteen labels outside it and
no table row is required.

| Criterion            | Finding                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Scope fit            | RFC-0858's family is `ocrypt:onion:v2:*` and every row is an onion-routing purpose. An identity derivation is not one.                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Wire freeze          | RFC-0858's wire format is frozen at `0x0106` since v1.101.0, when F19's per-hop outer header moved it; every revision from v1.4.4 to v1.100.0 was a rule change on `0x0105`. A new derivation would be a rule change on a frozen wire.                                                                                                                                                                                                                                                                                                                             |
| Exhaustiveness scope | **Settled in v0.22.0: the table governs RFC-0858's own labelled derivations.** RFC-0858 §4.1's two sentences and RFC-0853 §10's clause now state one scope — every derivation in RFC-0858 that carries a label uses a label from that table and no other, and no ORR derivation may run through the primitive unless its label is in that table — so the table is not a tree-wide registry. RFC-0979's label is one of thirteen labels outside it (Q1's census) and no row is required for any of them. RFC-0858 v1.113.0 and RFC-0853 v1.7.0 carry the amendment. |
| Primitive reuse      | RFC-0853 §1.1 is the normative definition of the primitive and is already shared. A new RFC cites it rather than restating it, so no parallel construction is introduced.                                                                                                                                                                                                                                                                                                                                                                                          |

The third row is the one this RFC turns on, and **v0.17.0 was wrong to call it
settled**. The earlier revision of this paragraph said RFC-0858 scopes its
obligation to its own labelled derivations while RFC-0853 §10 states the same
obligation globally, and that this RFC "does not choose between them". v0.17.0
withdrew that and concluded the two texts agree, leaving "one missing table row".
**The measurement does not support that conclusion under either reading**, and
Q1 states the census. v0.22.0 resolves the scope: RFC-0858 v1.113.0 and
RFC-0853 v1.7.0 scoped both texts to RFC-0858's own labelled derivations, so
the thirteen labels outside the table are outside its obligation and no row is
required for any of them.

The rest of the argument does not turn on that choice. A derivation smuggled
into RFC-0858's table under an `ocrypt:onion:v2:*` label would satisfy the
letter of RFC-0858's obligation while putting a non-onion purpose inside an
onion family — the kind of scope drift a frozen wire should not absorb.

## Roles and Authorities

### Roles

| Role                   | Identifier                                                      | Base capabilities                                                                                                             | Who can assume it                  | Who can revoke it                                                                    |
| ---------------------- | --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- | ------------------------------------------------------------------------------------ |
| Root-key holder        | The canonical DID derived from the root key (`DerivedIdentity`) | Derive operational keys; sign rotation and revocation linkage; authorize a document-content write (RFC-0983)                  | Whoever holds the root private key | Nothing revokes the root; a compromised root is a compromised identity               |
| Operational-key signer | A `VerificationMethod` in the identity's DID document           | Sign envelopes and responses with `signer_did` naming the operational key and `from_did` naming the identity (RFC-0872 v1.7)  | Whoever holds the derived seed     | The root-key holder, through a root-authorized document write that sets `revoked_at` |
| Verifier (dispatcher)  | `ReferenceDispatcher` with a `key_registry`                     | Read-only admission: refuse the root key, a revoked method, a wrong-purpose method, an unbound signer and an unknown identity | Any node                           | Not a revocable role; its rules are code                                             |

### Authorities

| Action                        | Granting role          | Scope                | Expiry                                                                                              | Audit trail                                          |
| ----------------------------- | ---------------------- | -------------------- | --------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| Derive an operational key     | Root-key holder        | write (key material) | none — the seed exists until its holder discards it                                                 | none — pure derivation, no persisted artifact        |
| Authorize publishing a method | Root-key holder        | write (the document) | the proof is single-request; the row persists until a later write or revocation                     | the stored document row (`revoked_at`, `derivation`) |
| Sign an envelope              | Operational-key signer | write (the envelope) | epoch-bounded: valid while `revoked_at` is `None`, and retained-epoch validity follows RFC-0985 §C8 | the signature and its `signer_did`                   |
| Revoke a published method     | Root-key holder        | write (the document) | permanent for that method record                                                                    | `revoked_at` in the document                         |

### Role transitions

| Transition          | Trigger                                                         | Deterministic? | Side effects                                                                     | Signing requirement                        |
| ------------------- | --------------------------------------------------------------- | -------------- | -------------------------------------------------------------------------------- | ------------------------------------------ |
| Derived → Published | A root-authorized document-content write that adds the method   | yes            | the document lists the method; a registry-equipped dispatcher may admit it       | the root key, over the document (RFC-0983) |
| Published → Revoked | A root-authorized document-content write that sets `revoked_at` | yes            | the method remains for retention and is refused at admission                     | the root key, over the document (RFC-0983) |
| Revoked → Evicted   | A root-authorized write that omits the method                   | yes            | the record leaves the document; retention beyond the bound is RFC-0984's surface | the root key, over the document (RFC-0983) |

No transition restores a revoked epoch: RFC-0983's rule E3 refuses a resurrection and the write is refused as `EpochViolation`.

### Out-of-scope roles

- **Root-key custodian.** How the root key is stored, backed up or kept offline is an operational obligation, not a role this RFC defines (§Security Considerations).
- **Directory or certificate authority.** There is no registry of operational keys beyond the identity's own DID document; publication is a document write, not a directory registration.
- **Third-party publisher.** Whether a party other than the holder may submit a document write is RFC-0983 Q4's decision, not this RFC's.

### Role/Authority Coverage Table

| Role                   | Identifier                           | Authority Scope                          | Lifecycle                                                                              | Source/Ref           |
| ---------------------- | ------------------------------------ | ---------------------------------------- | -------------------------------------------------------------------------------------- | -------------------- |
| Root-key holder        | canonical DID derived from root key  | write: derive, authorize, revoke methods | the root is immutable (rotating it moves the DID, RFC-0009); keys are epoch-indexed    | R1, R2, RFC-0983 §W1 |
| Operational-key signer | `VerificationMethod` in the document | write: sign envelopes                    | stateful: Derived → Published → Revoked → Evicted (§Lifecycle Requirements)            | R3, R7, RFC-0983 §W6 |
| Verifier (dispatcher)  | `ReferenceDispatcher`                | read-only admission                      | stateless with justification: a validating function over the envelope and the registry | R2, R7, RFC-0979 Q10 |

## Specification

### The primitive

This RFC uses the `HKDF-BLAKE3(salt, ikm, info, length)` construction defined
in RFC-0853 §1.1, byte for byte. It is **not** RFC 5869's HKDF, and an
implementation MUST NOT substitute an HMAC-based construction for it: the
substitution changes every derived value.

RFC-0853 §1.1 states the construction's parameters, and RFC-0858 §4.1 states
its byte-level recipe. An implementation of this RFC MUST follow both, because
the parameters alone do not determine the derived key. The recipe is:

```text
salt_key = salt padded with 0x00 to 32 bytes, truncated to 32 if longer
prk      = BLAKE3-keyed(salt_key, ikm)                    -- 32 bytes
T(c)     = BLAKE3-keyed(prk, info ‖ c)                    -- c is one byte
output   = the first `length` bytes of T(1) ‖ T(2) ‖ ...
```

The counter `c` is a single byte, starting at `0x01`. A derivation that numbers
its blocks differently, or that omits the counter, derives a different key from
the same inputs and cannot verify another implementation's signatures. This RFC
states the recipe rather than citing it alone because its own test vectors
cannot be reproduced from the parameters alone.

The salt is truncated to 32 bytes and zero-padded when shorter; the info string
is used exactly as given. The zero-padding rule is RFC-0858 §4.1's, and it is
load-bearing here: this RFC's label is 30 bytes, so it is padded, never
truncated.

### The family

One label, one purpose tag, one output length — per derivation, not per family. The label is
`ocrypt:identity:v1:operational`, which is 30 bytes and therefore **not**
truncated by the salt rule — the truncation footgun that RFC-0858 documents for
its two longer labels does not apply here, and an implementation MUST NOT
introduce a label longer than 32 bytes into this family without stating the
truncation explicitly.

| Purpose         | Label (ASCII)                    | Length | salt  | ikm                     | info                                | Output |
| --------------- | -------------------------------- | ------ | ----- | ----------------------- | ----------------------------------- | ------ |
| Operational key | `ocrypt:identity:v1:operational` | 30     | label | `root_private_key` (32) | label ‖ `key_epoch` ‖ `purpose_tag` | 32     |

- `key_epoch` is 8 bytes big-endian.
- `purpose_tag` is the length-prefixed ASCII purpose, defined below.
- The output is 32 bytes, and exactly one expand block is consumed. It is a
  **seed**, and each allocated purpose names the algorithm that consumes it:
  `envelope-sign` seeds an Ed25519 signing key, and `key-agreement` seeds an
  X25519 static secret, clamped as RFC 7748 requires. A caller MUST NOT feed
  one purpose's seed to the other purpose's algorithm.
- **The seed is the key material directly.** An implementation MUST use the
  32 bytes as the algorithm's key input with no further hash, wrap or
  derivation step — `SigningKey::from_bytes` for Ed25519, and the X25519
  static-secret constructor for `key-agreement`, whose clamping is the
  algorithm's own and not a step this RFC adds. A hash-then-use implementation
  and a use-directly implementation would derive the same seed and publish
  different verification-method bytes. RFC-0983's `document_body` signs the
  published method bytes and `check_key_binding` compares the signing key
  against the published method's `public_key`, so two implementations that
  differ after derivation produce different document bodies and disagree at
  admission.

#### The purpose tag

`purpose_tag` is **one byte of big-endian length, followed by the purpose's
ASCII bytes**:

```text
purpose_tag = u8_be(len(purpose)) ‖ purpose
```

So the info string is `30 + 8 + 1 + len(purpose)` bytes — 52 for both
allocated purposes, since `envelope-sign` and `key-agreement` are each 13
ASCII bytes. The length prefix is a `u8`, which is sufficient because an
allocated purpose is a short ASCII identifier; a longer one is a specification
error rather than something the derivation truncates.

The prefix is **not** what makes the concatenation unambiguous today — the
purpose is the last field, so it already is. It is there so that a future
revision can append a field after the purpose without changing the meaning of
every existing derivation's info string.

An implementation MUST NOT substitute a wider length prefix. The info string is
part of what the derivation hashes, so a `u32` prefix derives a different key
from the same inputs and the two implementations cannot verify each other's
signatures.

### Requirements

**R1 — the input is the root private key.** `ikm` MUST be the identity's root
**private** key. An implementation MUST NOT derive an operational key from the
root **public** key: a public input makes the derivation public, and every peer
could then derive the operational key. The root private key MUST be
high-entropy — a uniformly random 32-byte value. A low-entropy root, such as a
short seed or a password-derived value, makes every derived operational key
offline-searchable from any one leaked key, and nothing in this construction
prevents that.

**The input's byte form is pinned, as the output's is.** `ikm` MUST be the
32-byte **Ed25519 seed** — what `SigningKey::to_bytes` yields — and MUST NOT be
the clamped scalar or any expanded form of it. The tree passes the seed
consistently, and the two forms are both 32 bytes and both "the private key" in
casual reading, so an implementation that chose the scalar would derive a
different operational key from the same identity and could not verify another's
signatures. The vectors in §Test Vectors are computed over a seed.

The width of the input is carried by the type; the private-versus-public
distinction is **not**. A root public key is also 32 bytes, so R1 is a caller
obligation with no enforcement point at the derivation's boundary.

**R2 — the root key does not sign envelopes.** A root private key MUST NOT be
used to sign an envelope, a response, or any per-message or per-session
artifact. Its uses are limited to **three**: deriving operational keys, signing
rotation and revocation linkage, and authorizing a document-content write under
RFC-0983, which admits publishing an operational key as a verification method.
The root signs state transitions, never traffic. This is the requirement that
keeps the root cold, and it is a prohibition rather than a recommendation.

A third use — authorizing the publication of an operational key as a
verification method — was withdrawn in an earlier revision because no artifact
could carry such an authorization. **RFC-0983 is now Accepted and specifies
that artifact**, and its implementation has landed: `validate_document_write`
verifies a root-key proof under the mandated document-write purpose, and
`register` and `register_in_chain` enforce it together with the method-set and
epoch rules at the storage boundary. Its §W10 required this amendment on
acceptance, and R7 is restored for the same reason. `IDENTITY_PUBLISH_METHOD`
carries the publication route; no non-test caller constructs a derived method
and the resolver node's write coordinator defaults to `None`, as §Open Questions
Q5 and Q7 record.

**R3 — epochs are monotonic and never repeat.** For a given identity and
purpose, `key_epoch` MUST be strictly increasing across rotations, and an
implementation MUST NOT reuse a retired epoch.

A retired epoch is retained as a record rather than discarded, **up to the
identity's verification-method bound**. The record's home is the identity's DID
document, where a retired epoch is a verification method carrying `revoked_at`.
Retention beyond that bound is out of this RFC's scope.

**What the bound costs, stated rather than left for a reader to derive.** The
identity's root key is a separate field, so the whole bound is available to
operational methods, and the bound counts **every method the document holds** —
not the purposes this RFC allocates.

**The bound caps retention depth, not rotation count.** This distinction is the
one an implementer must get right, and three earlier revisions of this paragraph
got it wrong by counting rotations. `StoolapDidRegistry::register` (and its
in-memory counterpart) enforces `validate_document_write`, `validate_methods`
and the epoch rules at the storage boundary, and a document holding
`{current, most-recent-retired}` is within the bound on **every** rotation,
indefinitely: the new key is admitted as an unrevoked method, the retired key
is refused as `RevokedMethod`, the DID does not move, and `M` never exceeds the
bound. Rotation is therefore **unbounded at the current bound**. An earlier
revision said `register` never called `validate_methods`; that was false before
RFC-0983's implementation landed and is not the tree's state.

What the bound costs is the **record**, not the rotation. Writing `N` for the
number of methods the document holds whose `revoked_at` is `None` — current
signing keys plus any published non-signing method — the document can retain at
most `2 - N` retired epochs. The answer therefore depends on the shape, and no
single case is the general one:

| Document shape                                 | `N` | Retired epochs retainable |
| ---------------------------------------------- | --- | ------------------------- |
| one current signing key, nothing else          | 1   | 1 — the most recent only  |
| one current signing key plus a non-signing key | 2   | 0 — none at all           |
| two current signing keys                       | 2   | 0 — none at all           |
| two non-signing keys                           | 2   | 0 — none at all           |
| no current key, two retired records            | 0   | 2                         |

**An earlier revision said the rule was "checkable against the epochs still
retained", and that is wrong.** A `VerificationMethod` carries six fields —
`id`, `algorithm_id`, `public_key`, `revoked_at`, `derivation` and `custody` —
and `derivation: Option<OperationalKeyProvenance>` carries `key_epoch: u64`, so
the field RFC-0983 §W6 specifies has landed. `VerificationMethodId` is a 16-byte
UUIDv5 of a caller-supplied name and the derivation is not reversible, so an
epoch encoded in the id cannot be read back; the provenance field is the only
carrier. **The derived constructors populate it** — `VerificationMethod::derived`
and `ed25519_derived` set `derivation` — but no non-test caller invokes them.
`IDENTITY_PUBLISH_METHOD` carries `PublishMethodRequest` to
`RegisterHandler::handle_publication`, so the publication route exists (Q5).
So a
verifier holding `{current, retired}` still cannot order the two, and cannot
tell whether the current key is epoch 3 or epoch 9. **The rule is unverifiable
for retained epochs too**, not only for evicted ones, until a non-test producer
publishes a method that carries its provenance. RFC-0983 specifies that field,
its implementation has landed, and the write boundary now enforces the
proof-carrying write; see its §W6.

R3's retention clause still places retention beyond the bound out of this RFC's
scope rather than calling eviction a failure, and that part is unchanged.

Two facts an earlier revision conflated, and separating them is what makes the
accounting right:

- **A signing key must be published to be admitted _when a registry is
  attached_.** `check_key_binding` runs only inside `if let Some(registry)`, so a
  registry-less dispatcher admits by key equality and never consults the document.
  Three of the four node crates are registry-less today; the identity-resolver
  node attaches its registry at both receiver-path sites (§Where the derivation
  is called), and Q10 states the scoped version.
- **A non-signing key is never checked, but may still occupy a slot.** Nothing
  obliges publishing a `key-agreement` key and nothing forbids it. Each published
  method spends a slot the admission check never inspects; the write boundary
  refuses an over-bound set as `InvalidMethodSet` before anything is persisted
  (Q6), so a slot is spent only by a set within the bound.

So an identity publishing one signing key and nothing else rotates freely and
retains one retired epoch. An identity that also publishes a non-signing method
retains **no** retired record, so it can still rotate, but "MUST NOT reuse a
retired epoch" becomes unverifiable immediately rather than eventually.

**The tree now carries the write path and the derived-method constructors, but no
non-test path drives them.** The document is the home, `register` persists
methods into it through the root-authorized storage boundary, and
`validate_document_write` enforces the method set and epoch rules.
`VerificationMethod::derived` and `ed25519_derived` populate the provenance,
`IDENTITY_PUBLISH_METHOD` carries `PublishMethodRequest` on the wire, and
`IdentityResolverNode::handle_envelope` routes it to
`RegisterHandler::handle_publication`. The tree still constructs no derived
method outside tests, and `IdentityResolverNodeConfig::write_coordinator`
defaults to `None` at every construction site, so a received publication is
refused at the coordinator step until an operator injects one. §Summary's
promise that a DID outlives the keys that sign on its behalf is therefore a
deployment configuration plus a caller-supplied request away, not a missing
surface; raising the bound is neither necessary for rotation nor sufficient for
the promise, and mission `0010-verification-relationships-and-key-rotation` is
archived closed with its method-bound item superseded.

**R3 is now satisfiable through the RFC-0983 write path, and no non-test path
realizes it.** Both halves turn on a published method record: the write boundary
admits a root-authorized method carrying `revoked_at` and `derivation`, and the
derived constructors populate provenance, and `IDENTITY_PUBLISH_METHOD`
carries a publication request to the handler, but no non-test caller constructs
a derived method. So no identity in a running node holds a published
current method or retired record through the tree's own paths; where a caller
does not construct the record, "MUST NOT reuse a retired epoch" has nothing to
check against — a re-derivation under a retired epoch is silent, which §Security
Considerations names as the failure. The retention home is not the missing piece:
the DID document is the home and the write boundary persists methods into it. Q6
records the bound and corrects an earlier revision's claim that it was already
saturated.

**The unit of `revoked_at` is defined by RFC-0985 §C8, and is an epoch index.**
An earlier revision said the unit was undefined in this RFC and in the tree,
and withdrew the claim that a verifier can decide whether a signature was valid
when it was made. RFC-0985 supplies the unit: `revoked_at` is an epoch, a
signature by a since-revoked key is valid **iff** the key's epoch is strictly
less than `revoked_at`, and revocation is not retroactive. The capability this
revision withdrew is therefore specified, and the remaining work is
implementation: the type already carries the epoch index — `VerificationMethod.revoked_at`
is an epoch index and `revoke_at_epoch` refuses `RESERVED_EPOCH` — and the write
boundary now admits a root-authorized method carrying it, but no non-test caller
constructs a derived method with provenance and `revoked_at` set (Q5).

**R4 — the purpose tag is allocated, not free-form.** `purpose_tag` MUST be a
purpose from the allocated set below. A derivation MUST NOT be run with an
unallocated purpose, because two callers choosing different spellings for one
purpose would derive two different keys for one intent.

| Purpose tag     | Meaning                                               |
| --------------- | ----------------------------------------------------- |
| `envelope-sign` | signing node envelopes and responses                  |
| `key-agreement` | static key agreement where a long-lived key is needed |

The set is extended by an RFC amendment, not by a caller. This is a deliberate
departure from the tree's usual extension-over-enumeration pattern, which
prefers a typed discriminator with a raw escape hatch over a central enum. A
free-form purpose would defeat R4 outright — two callers choosing different
spellings for one purpose would derive two different keys for one intent — so
the purpose set is closed and allocated. It is small, and a new purpose is a
specification change rather than a local decision.

**R5 — one derivation, one implementation, and the primitive has its own
home.** The RFC-0853 §1.1 primitive MUST have exactly one implementation in the
tree, in the Layer A crate that hosts it, and this RFC's derivation MUST have
exactly one implementation, in the identity substrate. The two are separate
homes and neither is the other: the primitive is shared by every labelled
derivation in the tree, and a derivation that reaches it through a crate above
itself cannot exist, because the dependency arrow points the other way. A
byte-exact test vector MUST pin the derived **seed** — the derivation's actual
output — so that a second implementation cannot silently disagree. The seed is
what R5 governs; the seed-to-key step belongs to §The family, and a vector over a
key would pin an algorithm this RFC does not own.

**What the seed vector does not catch, stated so it is not mistaken for
coverage.** An implementation that hashed the output before use would derive the
same seed and publish different verification-method bytes, so agreement on the
seed is not agreement on the published key. A vector over the key would catch
that divergence and the seed vector will not — which is why §The family states
the step normatively, and why a future publication requirement would have to
compare keys rather than seeds.

A function that **delegates** to the primitive's implementation, keeping its own
signature for its existing callers, is not a second implementation. What R5
forbids is a second copy of the construction — a second extract step, a second
expand step, or a second salt rule — because two copies disagree silently, and
the tree has already paid for that once: `octo-sync` wrote its own derivation
rather than reach one that sat above it, and the two produced different keys
for the same inputs.

An implementation of this RFC MUST NOT carry its own copy of the construction
in the same crate as the derivation.

**R6 — non-recoverability is stated, not assumed.** The root private key MUST
NOT be recoverable from an operational key, from a set of operational keys, or
from any artifact an operational key produces.

The property this rests on is **not** the pseudorandom-function security of
keyed BLAKE3. In the extract step the key is the fixed, public label and the
secret is the message — the root key — so PRF security _in the key_ says
nothing here. Non-recoverability rests on the one-wayness of the compression
function under a fixed public key, together with R1's requirement that the root
key be high-entropy. A low-entropy root makes the whole derivation
offline-searchable from any leaked operational key, and no property of this
construction prevents that.

This RFC does **not** claim the RFC 5869 security argument. RFC-0853 §1.1
states that the HMAC-BLAKE3 construction does not provide it, and this RFC
forbids that construction outright; the argument is not available for the
construction this RFC does use either, and nothing here may be read as claiming
it.

**R7 — an operational key is published before it signs.** An identity MUST
publish an operational key as a verification method in its DID document before
that key is used to sign, and the root key MUST authorize the publication. This
is the only way a verifier learns that an operational key speaks for an
identity: the operational key's public bytes are what a peer sees on the wire,
while the root key's public bytes are what the DID derives from, so the two are
bound by the document and not by the derivation. A key that is not published
MUST NOT be used to sign.

**R7 was withdrawn in an earlier revision and is restored by RFC-0983's
acceptance.** The withdrawal rested on three measured facts: `RegisterRequest`
carried no key-holder proof while `RevokeRequest` in the same module carried
`revoker_public_key` and `revoker_proof: IdentityProof`; `DidDocument` had no
authorization field; and `RegisterRequest::document()` built its document with
`..Default::default()`, so `verification_methods` was always empty. The ground
was that no artifact could carry the root's authorization. RFC-0983 is now
**Accepted** and specifies that artifact — a proof-carrying document write
authorized by the root key and discharged at the storage boundary — so the
ground is gone and its §W10 and Q6 require R7 to be restored. The requirement is
satisfied only through RFC-0983's write path: the storage boundary's write
contract (RFC-0983 §W4 and §W5) is the enforcement point, and an implementation
MUST NOT treat a local `register` call that bypasses it as authorized. That
write contract has landed: `DocumentWriteAuthorization` carries the root-key
proof, `validate_document_write` verifies it under `document_write_purpose()`,
and both `register` and `register_in_chain` enforce it together with the
method-set and epoch rules. The handler-level `PublishMethodRequest` and
`RegisterHandler::handle_publication` build and submit the proof-carrying write,
and `IDENTITY_PUBLISH_METHOD` is the wire kind that routes it through
`IdentityResolverNode::handle_envelope`. The tree still constructs no derived
method outside tests, and the resolver node's `write_coordinator` defaults to
`None` at every construction site, so an operator must inject a coordinator for
a received publication to reach the storage boundary; Q5 and Q7 record that
state.

### Lifecycle Requirements

The stateful actor is an identity's **verification method** — the published form
of an operational key — whose states are the document's record of the key.

```mermaid
stateDiagram-v2
    [*] --> Derived
    Derived --> Published: root-authorized write
    Published --> Revoked: root-authorized write sets revoked_at
    Revoked --> Evicted: root-authorized write omits the method
```

| From      | To        | Trigger                                                           | Deterministic? | Side Effects                                                                     | Signing Requirement            |
| --------- | --------- | ----------------------------------------------------------------- | -------------- | -------------------------------------------------------------------------------- | ------------------------------ |
| Derived   | Published | RFC-0983 document-content write adding the method                 | yes            | the document lists the method; a registry-equipped dispatcher may admit it       | root key, over `document_body` |
| Published | Revoked   | RFC-0983 write setting `revoked_at` at or above the current epoch | yes            | the method stays in `verification_methods` and is refused as `RevokedMethod`     | root key, over `document_body` |
| Revoked   | Evicted   | RFC-0983 write dropping the method                                | yes            | the record leaves the document; epoch reuse after eviction is RFC-0984's surface | root key, over `document_body` |

There is no transition from Revoked back to Published: rule E3 refuses
resurrection, and an over-bound set is refused as `InvalidMethodSet`.

- **Liveness check:** none. There is no heartbeat or lease; an operational key is
  valid until revoked, and admission reads the document on each verification.
- **Recovery semantics:** a compromised root key is not recovered by rotating
  operational keys; a lost root key cannot revoke or republish its methods. A
  compromised operational key is retired by a root-authorized write, with the
  retained record bounded by `MAX_VERIFICATION_METHODS`.
- **Time bounds:** epoch-indexed, not wall-clock. `revoked_at` is an epoch index
  (RFC-0985 §C8); a signature by a since-revoked key is valid iff the method's
  published epoch is strictly less than `revoked_at`.

### Determinism Requirements

1. The derivation is a pure function of `(root_private_key, key_epoch,
purpose_tag, label)` with no clock, I/O or storage; TV-0979-1 to TV-0979-3
   pin the output.
2. `document_body` is deterministic and its byte layout is pinned by RFC-0983
   §Algorithms and TV-0983-4/TV-0983-5.
3. The write path's epoch rules read the stored document; a write's outcome is a
   function of the incoming document and the stored row for its chain namespace,
   and MUST NOT be cached.
4. Admission reads the registry's document for the identity; two verifiers
   holding the same document and the same envelope reach the same decision.
5. `revoked_at` is an epoch index; no adjudication reads a wall clock
   (RFC-0985 §C8).

### RFC-0008 Execution Class Mapping

| Operation                                            | Class                            | Rationale                                                                                               |
| ---------------------------------------------------- | -------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `derive_operational_key`, `OperationalPurpose::info` | A                                | pure, I/O-free, pinned by TV-0979-1 to TV-0979-3                                                        |
| `VerificationMethod::derived`, `ed25519_derived`     | A                                | pure constructors over the provenance fields                                                            |
| `check_key_binding`                                  | B                                | reads the identity's document from the registry (state)                                                 |
| `validate_document_write`                            | A for the checks, B for the read | the proof and method-set checks are pure; the write path reads the stored row for E1–E3 and persists it |
| RFC-0984/0985 retention admission                    | B                                | reads the stored document's `retention_high_water` and the chain's policy                               |

### Error Handling

| Condition                                                           | Refusal                                                                                                                | Fail-closed? |
| ------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------ |
| purpose ASCII form exceeds the one-byte length prefix               | `OperationalKeyError::PurposeTooLong { len }`                                                                          | yes          |
| key-holder proof absent                                             | `IdentityError::NoProofSupplied`, wrapped as `DidRegistryError::Authorization` on a document write                     | yes          |
| proof invalid or for another purpose                                | `IdentityError::ProofInvalid` / `IdentityError::PurposeNotRegistered(_)`, wrapped as `DidRegistryError::Authorization` | yes          |
| method set over bound or malformed                                  | `DidRegistryError::InvalidMethodSet { public_key, violation }`                                                         | yes          |
| epoch rule violated                                                 | `DidRegistryError::EpochViolation { public_key, rule }`                                                                | yes          |
| signing key is the root key                                         | `ProtocolError::SignerNotBound { binding: SignerBinding::RootKey }`                                                    | yes          |
| signing key is a revoked method                                     | `ProtocolError::SignerNotBound { binding: SignerBinding::RevokedMethod }`                                              | yes          |
| signing key is a method with another purpose                        | `ProtocolError::SignerNotBound { binding: SignerBinding::WrongPurpose }`                                               | yes          |
| signing key is not in the document, or the identity has no document | `ProtocolError::SignerNotBound { binding: SignerBinding::Unbound }` / `SignerBinding::UnknownIdentity`                 | yes          |

## Performance Targets

| Metric                      | Target                                                                                                    | Notes                                                                            |
| --------------------------- | --------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| Operational-key derivation  | O(1): one keyed-BLAKE3 extract and one expand block over a 32-byte output; < 1 ms per key (design target) | no I/O, clock or storage; no benchmark suite pins the latency                    |
| Seed-to-signing-key         | O(1): one `SigningKey::from_bytes` or one X25519 clamp                                                    | once per key                                                                     |
| Admission key binding       | O(M) over the identity's methods, with `M ≤ MAX_VERIFICATION_METHODS` (2)                                 | one registry read per signature verification; no proof verification per envelope |
| Document write verification | one proof verification and `M` method checks per write                                                    | the stored-row read for E1–E3 is per write, not per envelope                     |

## Implicit Assumptions Audit

| Assumption                                                                           | Where Relied Upon | Blast Radius if False                                                                                             | Mitigation / Status                                                                                           |
| ------------------------------------------------------------------------------------ | ----------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| The root private key is high-entropy and secret                                      | R1                | Every operational key and the identity are offline-searchable from one leaked key; unrecoverable                  | Stated caller obligation; no type or runtime enforcement; ACCEPTED RISK per §Security Considerations          |
| The input is the 32-byte Ed25519 seed, not the clamped scalar or an expanded form    | R1                | A second implementation derives different keys and cannot verify signatures                                       | Stated and pinned by the vectors; the 32-byte type cannot distinguish the forms                               |
| The value passed to `derive_operational_key` is private, not the public key          | R1                | Operational keys become publicly derivable                                                                        | No enforcement point; caller obligation                                                                       |
| The epoch discipline is maintained by the caller of the derivation                   | R3                | A reused epoch silently re-derives a retired key                                                                  | Enforced at the document write boundary (E1–E3) for published records; the pure derivation holds no state     |
| The document's `key_epoch` provenance is present on a retained method                | R3, RFC-0985 §C8  | A method without provenance is undecidable and refused                                                            | No non-test caller constructs a derived method today; the write boundary accepts the provenance when supplied |
| The dispatcher has a DID registry attached                                           | R2, R7            | Without one, the root key is admitted when it signs as itself and an operational key is not bound to its identity | The identity-resolver node attaches its registry; the other three node crates are registry-less (Q10)         |
| The storage backend returns the document that was written                            | R7                | A rewriting backend can inject or revoke methods                                                                  | Stated residual; RFC-0983 §W8 records the same assumption                                                     |
| The root key's holder controls custody                                               | R2                | A stolen root key authorizes arbitrary document writes and derivations                                            | Operational obligation, not enforceable here; ACCEPTED RISK                                                   |
| A deployment injects a write coordinator and a caller supplies a publication request | R3, R7            | A received publication refuses at the coordinator step or never arrives                                           | Stated deployment configuration (Q5, Q7); no non-test caller constructs a derived method                      |

## Security Considerations

**The root is the whole identity.** A root key compromise is an identity
compromise, and the reputation anchored to the DID is anchored to the root.
Rotation of operational keys does not recover a compromised root.

**A derived key is only as private as its epoch discipline.** Reusing a
retired epoch re-derives a retired key. R3 exists because that failure is
silent: the derivation succeeds and produces a key that is no longer current.

**Purpose separation is what stops cross-use.** Without R4, a key derived for
one purpose could be presented for another. The purpose tag is in the info
string precisely so that the separation is carried by the derivation rather
than by a caller's discipline.

**An unpublished key is an unattributable one, and this RFC does not close
that by itself.** A verifier holding only an operational public key and a DID
has no way to connect them, and the connection cannot be made by the
derivation — it would have to be made by the identity's document. R7 is
restored and states that requirement; RFC-0983, now Accepted, specifies the
authorization artifact and the publication surface, and its write boundary is
implemented: a document write requires the root key's proof. The publication
request is carried on the wire by `IDENTITY_PUBLISH_METHOD` and dispatched to
`RegisterHandler::handle_publication`, but no non-test caller constructs a
derived method and the resolver node's `write_coordinator` defaults to `None`,
so a deployment must inject a coordinator and a caller must supply the request
for a peer to attribute an operational key to an identity. An implementation of
this RFC MUST NOT claim attribution for a key that has not been published.

**Entropy is the whole margin.** R1 requires a uniformly random root because
nothing downstream adds any. The salt is a fixed public constant, so the
extract step contributes no whitening: a low-entropy root makes every derived
operational key offline-searchable from any one leaked key, and no property of
this construction prevents that. The requirement is on the input, not on the
construction.

**Cold storage is an operational obligation.** This RFC specifies what the root
key may and may not do. It does not specify how it is stored, and an
implementation that keeps the root key in the same store as its operational
keys has satisfied this RFC and lost the benefit of it.

## Adversary Analysis

| Threat                       | Who benefits                         | Cost to attacker                        | Gain if successful                                  | Defence                                                                                                                                          | Residual                                                                                    |
| ---------------------------- | ------------------------------------ | --------------------------------------- | --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| Steal the root key           | Anyone with access to the root       | Theft or coercion                       | Full identity takeover, including reputation        | Cold storage and the R2 prohibition limit the key's exposure; the root signs document writes, never envelopes                                    | A compromised root is unrecoverable by design; no revocation of the root exists             |
| Leak one operational key     | A node or network attacker           | Read access to one operating key        | Sign as the identity for that epoch until revoked   | Each epoch derives a different key; revocation refuses the key and the epoch                                                                     | A reader cannot recover the root or other epochs; rotation requires a root-authorized write |
| Reuse a retired epoch        | The holder or a buggy implementation | Knowledge of the retired epoch and root | A key the verifier believes current                 | R3 and RFC-0983 rules E1–E3 refuse duplicate, regressed and resurrected epochs at the write boundary                                             | Retention is bounded at 2; eviction beyond the bound is RFC-0984's surface                  |
| Cross-purpose key use        | A protocol confused about purposes   | None beyond a leaked seed               | Reuse of a key derived for another purpose          | R4's allocated purpose tag is in the info string and the signed document's provenance; `check_key_binding` refuses a non-`envelope-sign` purpose | An implementation that ignores the purpose tag can still misuse a key it holds              |
| Sign with an unpublished key | Any key holder claiming an identity  | A signature                             | Attribution the document does not support           | R7 requires publication; a registry-equipped dispatcher refuses `Unbound` / `UnknownIdentity`                                                    | A registry-less dispatcher admits by key equality and cannot make this check                |
| Root key signs traffic       | An operator taking a shortcut        | None                                    | Operationally valid signatures that expose the root | R2 and `check_key_binding` refuse `RootKey` when a registry is attached                                                                          | No enforcement on a registry-less dispatcher                                                |
| Exhaust the epoch record     | A holder with the root key           | One root-authorized write per attempt   | Blocking rotation by occupying the method bound     | `MAX_VERIFICATION_METHODS = 2` is the bound; a write beyond it is refused as `InvalidMethodSet`                                                  | The bound also caps retention depth at 2 (R3)                                               |

## Test Vectors

A byte-exact vector is required before this RFC leaves Draft. It MUST pin, for
a fixed root private key, a fixed `key_epoch` and a fixed `purpose_tag`, the
32-byte derived **seed**. Two further vectors MUST pin that a different
`key_epoch` derives a different seed, and that a different `purpose_tag` derives
a different seed.

All three use `root_private_key = 0x42` repeated 32 times. That value is a
fixed test input, **not** a conforming root key: R1 requires a uniformly random
32-byte value, and `0x42` repeated is the opposite. A vector exists to pin the
construction, and no implementation may treat it as an example of a valid root.

The published values are seeds, not keys. TV-0979-3 is the **unclamped** seed
for `key-agreement`; an implementer MUST apply RFC 7748's clamping before using
it as an X25519 static secret, and MUST NOT feed it to Ed25519.

| Vector    | `key_epoch` | `purpose_tag`   | Derived seed                                                       |
| --------- | ----------- | --------------- | ------------------------------------------------------------------ |
| TV-0979-1 | 1           | `envelope-sign` | `047dc4809cae09cab25817fa829be9e67ae51703bdf082e1c68384fdbabacd45` |
| TV-0979-2 | 2           | `envelope-sign` | `27bf8768de98c0d44092491cec3470b2a1261ff24d91f380d059bf9baf9dd31f` |
| TV-0979-3 | 1           | `key-agreement` | `b25a5023bc7fd4ac8fa221eb6548624542c066e0131d1bdbd43fe42c4d293bd7` |

TV-0979-1's info string is 52 bytes: the 30-byte label, the 8-byte
big-endian epoch, the `0x0d` length prefix and the 13 ASCII bytes of
`envelope-sign`.

The expected values were computed with an implementation **independent** of the
tree's — the `blake3` Python package — so that the vectors pin this
construction rather than pinning the tree's implementation against itself. A
derivation whose only evidence is a determinism test passes while disagreeing
with the spec, which is what RFC-0858's own history records for its first
revision and what the tree's `octo-sync` key ring did for its mission keys.

## Where the derivation is called

**The substitution is caller-side and costs no wire change, but the announce
builder must change.** Envelope construction takes an injected signer rather
than a key — `build_announce_envelope` takes a `sign` closure — and the
transport's `EnvelopeSigner` trait owns no key and takes one from its caller.
So an implementation replaces the key a node passes in, and no field is added
to or removed from the wire.

The builder change was real and has landed. `build_announce_envelope` now takes
`signer_did` separately from `from_did` (RFC-0983 §W9), verifying the signature
against the key recovered from `signer_did` while `from_did` names the identity.
An operational-key signer is therefore expressible through the builder without
rewriting the identity the envelope claims. That was an API change, not a wire
change.

**The two public values.** `EnvelopeSigner::public_key` is written into
`source_peer`, overriding whatever the caller's send context named, and is bound
into the envelope id. So the operational key's public bytes are what a peer
sees, while the root key's public bytes are what the DID derives from. **Nothing
in this RFC binds the two by itself.** R7 is restored and binds them through the
identity's document; RFC-0983, now Accepted, specifies the publication surface
and its write boundary is implemented, with a publication request
(`PublishMethodRequest`) routed on the wire by `IDENTITY_PUBLISH_METHOD` to
`RegisterHandler::handle_publication`; no non-test caller constructs a derived
method, and the resolver node has no write coordinator by default. Q5 and Q7
record that state. An implementation MUST NOT claim that an
operational key's public bytes are attributable to an identity on the strength
of this RFC alone.

**R2's enforcement point.** `check_key_binding` refuses a root signer, a
revoked method, a wrong-purpose method, an unbound signer and an unknown
identity. It runs only when a DID registry is attached to the dispatcher.
Attaching one is the caller's obligation: the identity-resolver node attaches
its registry in `dispatcher_for` and re-attaches it in `with_dispatcher`, while
the other three node crates build dispatchers at two sites each and pass none,
and the resolver node's deprecated `default_dispatcher` test-only helper passes
none. The resolver node's dispatcher is therefore the one node path with the
registry check installed; Q10 states what that changes for an operational key.

**Call sites.** The eight dispatcher construction sites, in
`octo-identity-resolver-node`, `octo-reputation-anchor-node`,
`octo-capability-issuer-node` and `octo-wallet-node`; and `octo-cli`'s
`resolve_active_identity_key`, where a root key enters a running flow. The
resolver node now attaches its registry at both receiver-path sites; the other
three node crates and the resolver's deprecated test-only helper do not.

**What carries the wiring.** Mission `0979-operational-key-derivation` carries
the derivation and the vectors. The DID-document write path and publication
surface are carried by mission `0983-authorized-writes-to-a-did-document`, whose
implementation has landed: the root-authorized storage boundary, the method-set
and epoch rules, the provenance constructors, the publication request and the
resolver registry wiring. An earlier revision's claim that the surface "lands on
`0010-verification-relationships-and-key-rotation`" was withdrawn — that
mission's scope is the document _shape_ (a verification relationship, key epoch
and successor linkage, raising the method bound, keeping the DID stable), it
contains no producer, no proof-carrying request, no authorization check and no
writer-to-identity binding — and that mission is archived closed as superseded
by RFC-0979, RFC-0983, RFC-0984 and RFC-0985. `IDENTITY_PUBLISH_METHOD`
allocates the publication message and `IdentityResolverNode::handle_envelope`
routes `PublishMethodRequest` to `RegisterHandler::handle_publication`; what the
tree does not contain is a non-test caller that constructs a derived method, and
the resolver node's write coordinator defaults to `None` (Q5, Q7). The two open
revocation missions — `0009-cg-key-revocation-is-never-checked-at-verify-time`
and `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
— are separate capability and identity revocation surfaces and are not
conditions on this RFC's derivation.

## Dependencies and Related RFCs

| RFC                | Relationship                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0853           | The primitive, and the §10 clause whose scope Q1 settles. As amended in v1.7.0, it scopes the RFC-0858 §4.1 table to RFC-0858's own labelled derivations and not the tree's every labelled derivation. See Q1.                                                                                                                                                                                                                                                                                            |
| RFC-0858           | §4.1 owns the family table, the salt rule and the byte-level recipe this RFC's vectors depend on. As amended in v1.113.0, both of its scope sentences state one scope: RFC-0858's own labelled derivations. See Q1.                                                                                                                                                                                                                                                                                       |
| RFC-0871           | Node lifecycle; specifies the network-key derivation.                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0872           | Envelope construction and the `signer_did` rules. Its field-to-form table and Rule G1.2 conflict with this RFC's `from_did` — see Q8.                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0875, RFC-0876 | The dispatcher admission check set that contains the key-binding check.                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0010           | The DID codec and the `VerificationMethod` shape RFC-0983 publishes through.                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0009           | Root-key rotation, which moves the DID. The other half of the rotation story.                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0976           | Derived identity and the gate; an operational key signing with a `signer_did` different from `from_did` trips its rules.                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0977           | The Propagation Model; its §RFC-0008 Execution Class Mapping is the class-mapping reference.                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0957-a2        | Reasons from this RFC's R3; A2.43 retracts the premise, and the D8 decision row is still flagged for correction. See §Open Questions.                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0981           | Accepted. Depends on this RFC: its dependency row is marked required because D4b gates D4, and its promotion condition is satisfied by this RFC's acceptance. See Q10.                                                                                                                                                                                                                                                                                                                                    |
| RFC-0982           | Accepted. Carries the same dependency and promotion condition on this RFC, satisfied by its acceptance. See Q10.                                                                                                                                                                                                                                                                                                                                                                                          |
| RFC-0983           | Accepted. Implements the write path this RFC's output needs (mission `0983-authorized-writes-to-a-did-document`): a proof-carrying document write authorized by the root key at the storage boundary, the publication request and the resolver registry wiring. Its §W10 requires this RFC's R2 to admit the third use and R7 to be restored; closes Q5's producer and Q7's authorization at the handler boundary, and `IDENTITY_PUBLISH_METHOD` supplies the publication wire route. See Q5, Q7 and Q10. |
| RFC-0985           | Defines the unit of `revoked_at` as an epoch index and the rule that makes a verifier's decision decidable, closing Q2. See Q2 and Q4.                                                                                                                                                                                                                                                                                                                                                                    |

## Open Questions

**Q1 — the scope is settled in v0.22.0: RFC-0858's family table governs
RFC-0858's own labelled derivations.** An earlier revision said RFC-0858 scopes
its obligation to its own labelled derivations while RFC-0853 §10 states it
globally. v0.17.0 withdrew that as a false premise and concluded the two Accepted
texts agree, leaving a single obligation whose table does not carry this RFC's
label — "one missing table row". **The withdrawal was right and the conclusion
was wrong.** The two texts did not state the same scope, and the census below
shows the conclusion does not survive either reading. v0.22.0 settles the scope
and records the answer below.

**The three sentences as they stood before the amendment.**

| Source        | Sentence                                                                                                                                                                 | Scope it stated                                      |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------- |
| RFC-0858 §4.1 | "**every derivation in this RFC** uses a label from this table and no other"                                                                                             | RFC-0858's own derivations                           |
| RFC-0858 §4.1 | "**every derivation that carries a label** uses a label from this table and no other — the table is exhaustive over the _labelled_ derivations" (the v1.12.0 correction) | every labelled derivation, if read as a global       |
| RFC-0853 §10  | "no derivation may be run through the extract-and-expand primitive unless its label is in that table"                                                                    | the primitive's every call site, if read as a global |

The first and the second were in the same section and not the same claim: the
v1.12.0 correction narrowed "every derivation" to "every derivation that carries
a label" — it removed the five **unlabelled** BLAKE3 constructions from the
obligation — and did not widen "in this RFC" to the tree. RFC-0853 §10's clause
sits in a paragraph whose subject is `dest_key` and the destination's AAD, inside
a section titled Onion Relay Extension, and stated no scope of its own.

**The settled scope.** RFC-0858 v1.113.0 states one scope for §4.1: the table is
exhaustive over RFC-0858's own labelled derivations — every derivation in
RFC-0858 that carries a label uses a label from this table and no other — and it
is **not** a tree-wide registry of every label passed to the RFC-0853 §1.1
primitive. RFC-0853 v1.7.0 scopes §10's clause the same way: no ORR derivation
may be run through the extract-and-expand primitive unless its label is in that
table, and labelled derivations in other modules are outside it. Under the
settled narrow reading the thirteen labels below are outside the table and no row
is required for any of them; this RFC's label is admissible without a row.

**The measured census.** Non-test code passes **20** resolved labels as the
`salt` to the primitive: **13 absent** from RFC-0858 §4.1's table (listed
below) and **7 present** (the `ocrypt:onion:v2:*` family reached through
`orr::session::derive`). The primitive is
`cipherocto_hkdf_blake3::hkdf_blake3(salt, ikm, info, output)`,
`crates/cipherocto-hkdf-blake3/src/lib.rs:68`.

The labels **absent** from RFC-0858 §4.1's table:

| Label (verbatim)                 | Call site                                         | In RFC-0858 §4.1?      |
| -------------------------------- | ------------------------------------------------- | ---------------------- |
| `ocrypt:identity:v1:operational` | `crates/octo-ident/src/operational_key.rs:197`    | no                     |
| `sync:v1`                        | `octo-sync/src/keyring.rs:108`                    | no                     |
| `ocrypt:session:v1`              | `crates/octo-network/src/ocrypt/session.rs:48`    | no                     |
| `ocrypt:nonce:v1`                | `crates/octo-network/src/ocrypt/session.rs:66`    | no — **and see below** |
| `ocrypt:envelope:v1`             | `crates/octo-network/src/ocrypt/session.rs:84`    | no                     |
| `ocrypt:mission:root:v1`         | `crates/octo-network/src/ocrypt/mission.rs:39,75` | no                     |
| `ocrypt:mission:transport:v1`    | `crates/octo-network/src/ocrypt/mission.rs:42,75` | no                     |
| `ocrypt:mission:relay:v1`        | `crates/octo-network/src/ocrypt/mission.rs:44,75` | no                     |
| `ocrypt:mission:execution:v1`    | `crates/octo-network/src/ocrypt/mission.rs:47,75` | no                     |
| `ocrypt:mission:seed:v1`         | `crates/octo-network/src/ocrypt/mission.rs:64,75` | no                     |
| `transport`                      | `crates/octo-network/src/mon/keys.rs:48`          | no                     |
| `relay`                          | `crates/octo-network/src/mon/keys.rs:56`          | no                     |
| `execution`                      | `crates/octo-network/src/mon/keys.rs:64`          | no                     |

**Thirteen absent**, of which this RFC's label is one. Three further non-test
call sites pass a caller-supplied salt that is not a literal label and cannot be
resolved to fixed bytes — `mission_hash` at `crates/octo-network/src/mon/keys.rs:26,41`
(two calls) and `context` at `crates/octo-network/src/ocrypt/randomness.rs:18`
(one call) — and are **not** counted above, because a salt that is not a fixed
label is not a table row under any reading. The census is re-run after the
amendment and unchanged: 20 resolved labels, 13 outside RFC-0858's table, 7
inside it.

**Why "one missing row" is false under every reading.**

| Reading                                                               | Consequence for this RFC's label                    | Rows missing                             |
| --------------------------------------------------------------------- | --------------------------------------------------- | ---------------------------------------- |
| RFC-0858's "every derivation **in this RFC**"                         | not an ORR derivation; the table does not govern it | **zero** — no amendment is needed at all |
| RFC-0858's "every derivation **that carries a label**", read globally | outside the table                                   | **thirteen**                             |
| RFC-0853 §10's clause, read globally                                  | outside the table                                   | **thirteen**                             |

There is no reading on which the answer is one. v0.22.0 adopts the first
reading, matching the table's own `ocrypt:onion:v2:*` family: the obligation
governs RFC-0858's derivations and no row is missing. **What v0.17.0 got wrong
was treating the scope question as already settled and therefore counting only
its own label.**

**The `ocrypt:nonce:v1` tension is resolved the same way.** `ocrypt:nonce:v1` is
listed in `crates/octo-network/src/orr/session.rs`'s `FORBIDDEN_DOMAINS`, whose
doc comment reads "Domains RFC-0858 §4.1 forbids an ORR implementation from
using", while `crates/octo-network/src/ocrypt/session.rs:12` defines
`NONCE_DOMAIN = "ocrypt:nonce:v1"` and uses it as the salt in non-test
`derive_nonce`. RFC-0858 v1.113.0 states the prohibition in its v1.9.0 sentence
and §4.1 both as binding ORR only, matching the v1.2.0 sentence "MUST NOT be used
by ORR". The call site is in `octo_network::ocrypt`, not `octo_network::orr`, so
it is outside the prohibition; the label's test-only appearance at
`crates/octo-network/tests/orr_onion.rs` is not a derivation. The code's
`FORBIDDEN_DOMAINS` doc comment already names ORR as the bound party and stays.

**What v0.22.0 does.** It records the settlement carried by RFC-0858 v1.113.0 and
RFC-0853 v1.7.0, amends no family table row because none is required, and closes
Q1. Mission `0979-the-family-table-scope-question` is archived as completed with
the re-run census.

**Q2 — the unit of `revoked_at`. Answered by RFC-0985 §C8.** An earlier
revision recorded that R3's record home was defined and its unit was not, and
that until an RFC defined it a verifier could not decide whether a signature was
valid when it was made.

**The unit is an epoch index**, not a wall-clock instant. `RESERVED_EPOCH` is
refused as a value: it is the tree's reserved zero, not "never revoked", and an
absent revocation is `None`. A timestamp was rejected because a single stamp
cannot bound the interval in which a key was valid, and because RFC-0984's
determinism rule forbids a retention decision from reading a clock.

**The validity rule reads the epoch from published state.** A signature made by a
method that has since been revoked is valid **iff** the method's **published**
epoch is strictly less than `revoked_at`.

An earlier revision of this answer claimed the rule is decidable from the key
alone, because this RFC's derivation binds `key_epoch` into the operational key
and a signature by the key of epoch _e_ is therefore identifiable as epoch _e_.
**That is false, and this RFC's own R3 says so.** `key_epoch` is an HKDF input
alongside the root **private** key, and the expand destroys it: neither the
32-byte seed nor the public key derived from it carries an epoch, and a verifier
cannot test candidate epochs without the root private key. The verifier
consequently learns the epoch from `VerificationMethod::derivation.key_epoch`,
which RFC-0983 §W6 requires a derived method to publish, and both values in the
comparison come from the signed document.

**A method without provenance is undecidable, not valid.** `derivation: None`
means no epoch exists to compare, and a rule that defaulted the unknown case to
valid would let a revoked key's holder omit the provenance. The rule returns
three values — valid-when-made, revoked, undecidable — and never a boolean over
an unknown epoch. The caller does not supply the epoch either: an API taking it
as an argument is an unauthenticated claim the holder chooses.

**Revocation is not retroactive.** A signature valid when it was made stays
valid. RFC-0985 §C8.4 states this normatively, and it is what makes RFC-0984's
`METHOD_SET_ONLY` a complete policy rather than a weaker compromise — absence
from the latest document is the universal revocation mechanism, and the retained
record exists to answer the earlier question, not to undo it.

**This is landed.** `VerificationMethod` carries `revoked_at` as an epoch
index and `derivation: Option<OperationalKeyProvenance>` as RFC-0983 §W6
requires; `revoke_at_epoch` refuses `RESERVED_EPOCH`, `validate_epochs` checks
both epoch-bearing fields at decode, and `signature_validity` returns the
three-valued outcome. An earlier revision of this answer said the remaining work
was implementation and that the field did not yet carry an epoch index — that is
no longer true.

**Q3 — sections this RFC did not carry — resolved.** §Roles and Authorities,
§Lifecycle Requirements, §Determinism Requirements, §RFC-0008 Execution Class
Mapping, §Error Handling, §Performance Targets, §Implicit Assumptions Audit and
§Adversary Analysis are present in this revision. They state the roles,
transitions, classes, refusals, bounds and residuals the rest of this RFC relies
on.

**Q4 — resolved: the D8 row was corrected.** RFC-0957-a2's A2.44 row corrects
the D8 decision row: the publication route now exists (`IDENTITY_PUBLISH_METHOD`
carrying `PublishMethodRequest` to `RegisterHandler::handle_publication`), no
non-test caller constructs a derived method, and `write_coordinator` defaults to
`None` at every construction site, so the D8 row no longer asserts the retracted
retention premise; mission `0957-a2-d8-row-still-asserts-the-retention-a2-43-retracts`
is archived closed. The earlier framing of this question — a process asymmetry —
was withdrawn: the defect was the Accepted RFC's premise, and A2.44 corrects it
without changing D8's structural conclusion.

**Q5 — the publication surface and its wire kind exist; no non-test constructor
builds a derived method.** There are now two non-test **write-side** `DidDocument`
producers in the workspace: `RegisterRequest::document()` builds its document
with `..Default::default()`, so `verification_methods` is always empty, and
`PublishMethodRequest::document()` builds a document carrying the one
caller-supplied verification method. The storage read paths `resolve`, `list` and
`resolve_in_chain` in `StoolapDidRegistry` also construct documents, but write
none. Two producers exist outside the workspace —
`experiments/octo-auth-spike/src/bin/ext_wallet.rs` builds a document that does
set `verification_methods`, and `experiments/octo-auth-spike/src/lib.rs`
constructs one without methods — but both register into an in-memory registry and
are outside `members = ["crates/*"]`. `IDENTITY_PUBLISH_METHOD` allocates the
publication message and `IdentityResolverNode::handle_envelope` decodes
`PublishMethodRequest` and calls `RegisterHandler::handle_publication`, so the
network path exists. No non-test caller constructs a derived method, and the
resolver node's `write_coordinator` defaults to `None` at every construction
site, so a received publication refuses at the coordinator step until an
operator injects one.

**An earlier revision ended this question with "Mission
`0010-verification-relationships-and-key-rotation` is the natural carrier."
That claim was never checked against the mission's scope and is withdrawn.**
Mission 0010's four scope items are the document _shape_: a verification
relationship on `VerificationMethod`, key epoch and successor linkage, raising
`MAX_VERIFICATION_METHODS`, and keeping the DID stable. It contains no producer
that publishes a method, no proof-carrying registration request, no
authorization check and no writer-to-identity binding, and its §Why this is
filed rather than attempted says the relationship vocabulary "should be made
once, in an RFC amendment". A deferral to it reads like a plan and is not one.

**RFC-0983 specifies and now implements the publication surface**, and this RFC
does not restate it. Two of its decisions bear on Q5 directly: a published
derived method carries its `(purpose, key_epoch)` provenance in
`derivation: Option<OperationalKeyProvenance>`, which is the field R3 needs and
which **has landed on the type** together with its constructors
`VerificationMethod::derived` and `ed25519_derived` — but no non-test caller
invokes either constructor, so no non-test producer populates the field; and a
write is authorized by the identity's **root** key at the storage boundary, not
by the operational key it publishes. An earlier revision of this paragraph said
the provenance is "the field R3 needs and which no existing field can carry",
which was true before RFC-0983 landed the field and is no longer the tree's
state.

**Q6 — `MAX_VERIFICATION_METHODS` is 2, and it is not measured as saturated.**
An earlier revision of this question recorded the bound as "already saturated,
with no headroom", taking the constant's own doc comment as the fact: the
dual-format design is "exactly one identity carrying two keys, under Ed25519 and
the STARK curve". That is a design rationale, not a tree state, and it
contradicts Q5 — no non-test caller drives either write-side producer, so an
identity registered through the node path uses none of the bound and has two
free slots. The publication request can carry one caller-supplied method over
`IDENTITY_PUBLISH_METHOD`, but no non-test caller constructs one. R3's bounding
therefore rests on an
intent no running path realizes, and the retention R3 requires is bounded at 2
and has no non-test producer that publishes a record.

An earlier revision of this question said `validate_methods` was called only
from the decode and migration paths, and that a document carrying three methods
was **written successfully** and then bricked the identity on the next `resolve`.
That is no longer the tree's state: `validate_document_write` calls
`validate_methods` and both `register` and `register_in_chain` enforce it at the
write boundary, so an over-bound set is now refused as `InvalidMethodSet` before
anything is persisted. The earlier failure mode described a real pre-RFC-0983
write path; the write boundary now refuses the write.

**Q7 — the tree now authorizes a publication, and R7 is restored by RFC-0983's
acceptance.** `RegisterRequest` used to carry no key-holder proof while
`RevokeRequest` in the same module carried `revoker_public_key` and
`revoker_proof: IdentityProof`; `DidDocument` has no authorization field; and
`register` overwrites `verification_methods` wholesale. Closing this needed a
proof-carrying registration request, an authorization field on the document, and
a check that binds the writer to the identity — none of which this RFC may
specify on the tree's behalf.

**RFC-0983 specifies two of those three and rejects the third, with a reason.**
It specifies a proof-carrying write and a check that binds the writer to the
identity, both discharged at the storage boundary, and its implementation has
landed: `DocumentWriteAuthorization`, `validate_document_write` (verifies the
root proof under `document_write_purpose()` and validates the method set),
`enforce_epoch_rules`, and the storage boundary's shared enforcement body behind
`register` and `register_in_chain`. `RegisterRequest` carries `document_proof`,
`PublishMethodRequest` carries the proof over the method-carrying document, and
`RegisterHandler` verifies the proof at the resolver boundary before submitting
through the coordinator and calling the registry with the authorization. It does
**not** put an authorization field on the document, and this question's
prescription of one is withdrawn: a stored proof is replayable forever, and
because the proof would have to exclude `revoked_at` to survive a revocation,
replaying it would un-revoke a retired key — the silent failure R3 exists to
prevent. RFC-0983 §W2 records the argument. The remaining gap in this question
is therefore narrower than an earlier revision stated: it is reach — the
publication message kind `IDENTITY_PUBLISH_METHOD` allocates the request and the
resolver node dispatches it, but no non-test caller constructs a derived method,
and the node construction sites pass `write_coordinator` through from config
whose default is `None`.

**The exposure is narrower than an earlier revision stated, and the correction
is about the tree's reach rather than about R7.** That revision said a caller who
learns an identity's root public key "can file a document under that identity's
DID". On the network path with the default configuration, `RegisterHandler::handle`
refuses at its coordinator step with `CoordinatorUnavailable`, because
`IdentityResolverNodeConfig::write_coordinator` defaults to `None`; every
construction site passes the config field through rather than wiring a
coordinator. An operator who injects a coordinator reaches the registry, and the
storage boundary now refuses a write without a valid root-key proof
(`NoProofSupplied`) as well as an over-bound method set and an epoch-rule
violation. A direct local `StoolapDidRegistry::register` call is subject to the
same proof check — the earlier statement that it checks nothing beyond the DID
derivation is no longer true. `RaftLikeDidWriteCoordinator` checks `chain_id` and
the elected writer for the shard, then WAL-appends the document, and adds no
authorization; the root-key proof is the authorization, enforced at the storage
boundary. R7 is restored on RFC-0983's acceptance and the write contract is
implemented; a publication can now arrive over `IDENTITY_PUBLISH_METHOD`, but no
non-test caller constructs a derived method and the resolver node's coordinator
is `None` by default.

**Q8 — resolved: RFC-0872 v1.7 adds the operational-key exception.** RFC-0872's
field→form table and Rule G1.2 now state that when `signer_did` names an
unrevoked verification method of the identity named by `from_did`, `from_did`
names the identity (its canonical DID or the signature-form spelling of the same
root key) and `signer_did` carries the operational key's signature-form DID; the
signature is verified against the key recovered from `signer_did` and the
dispatcher binds it to the identity's document. `check_key_binding` resolves both
spellings of `from_did`, matching the amended rule. No wire change.

**Q9 — `ocrypt:identity:v1` is already an allocated domain, but the example this
question gave was wrong.** An earlier revision said "RFC-0853 §3 uses it for
overlay identity" and concluded that "the tree already carries a labelled
derivation outside RFC-0858's table". **Two corrections.**

**The section is wrong.** RFC-0853 §3 declares the `OverlayIdentity` struct and
carries no derivation. The construction appears in RFC-0853's **§Test Vectors,
Test Vector 1: Identity Derivation**: `peer_id = BLAKE3-256(public_key ||
identity_epoch || "ocrypt:identity:v1")`. The tree's implementation is
`OverlayIdentity::derive_peer_id`, `crates/octo-network/src/ocrypt/identity.rs:33-39`,
with `IDENTITY_DOMAIN = "ocrypt:identity:v1"` at `:28`.

**The example is the wrong kind of construction.** `peer_id` is a **plain
BLAKE3-256 digest** with the domain as a **suffix** — it is not run through the
extract-and-expand primitive at all. RFC-0853 §10's clause constrains
derivations run through that primitive, and a single digest is not one. So
`ocrypt:identity:v1` is **not** a labelled derivation outside RFC-0858's table
in the sense Q1's clause governs, and the earlier revision's inference from it
was unfounded.

**The namespace observation survives.** RFC-0853 §3 does give `OverlayIdentity`
its own `identity_epoch`, and this RFC's label
`ocrypt:identity:v1:operational` is a member of that family by prefix, carrying a
second epoch notion inside the same namespace with no stated relationship. No
cryptographic collision exists — the constructions differ, and one is not even a
primitive call — but the prefix relationship is a naming decision that the
survey this RFC's "why a new RFC" argument rests on did not mention.

**The conclusion survives for a better reason.** Q1's census now measures
**thirteen** extract-and-expand labels outside RFC-0858 §4.1's table, of which
this RFC's is one. The tree plainly carries labelled derivations outside that
table; it simply does not carry the one this question named. Q9's inference was
right and its evidence was wrong, which is the failure mode this RFC's own review
history names.

**Q10 — a key this RFC derives is admitted through a root-authorized published
method, and the tree supplies the whole route.** `check_key_binding` admits a
signing key only when it is an unrevoked verification method of `from_did`'s
document with an absent or `envelope-sign` derivation provenance. The
identity-resolver node attaches its registry to its dispatcher, so a derived key
presented to that node without a matching document method is refused as
`SignerNotBound` (`Unbound` when the identity has a document but the key is not
listed, `UnknownIdentity` when it has none), while the three registry-less node
crates return `SenderSignerMismatch`. The derivation is correct and specified.

**RFC-0983, now Accepted, is that publication path, and both its write contract
and its wire kind have landed.** It supplies the storage-boundary authorization,
the purpose-aware key binding, the publication request, the provenance
constructors and the resolver node's registry wiring; `IDENTITY_PUBLISH_METHOD`
allocates the publication message and `IdentityResolverNode::handle_envelope`
decodes `PublishMethodRequest` and dispatches it to
`RegisterHandler::handle_publication`. A root-authorized, unrevoked
`envelope-sign` method published through that route is therefore admitted by the
dispatcher. What no non-test code in the tree does is construct a derived method
and send the request, and the resolver node's `write_coordinator` defaults to
`None` at every construction site, so admission is a deployment configuration
and a caller action rather than a missing specification surface. No RFC-0979
requirement remains unsatisfied.

**The refusal is scoped to this RFC's shape, which is the point.** Without a
registry the dispatcher admits a key whose own canonical DID equals `from_did`,
because the comparison is by key. That is not an operational key signing for an
identity — it is the operational key signing as itself, which moves the sender
and is not what R2 is for. Q10's claim is about `from_did` naming the identity
and `signer_did` naming the operational key, which is the shape §Where the
derivation is called describes.

**RFC-0981 and RFC-0982 depend on this RFC, and both are now Accepted.** Their
dependency rows name RFC-0979 as required, and their promotion conditions were
satisfied when RFC-0979 was Accepted. Neither appeared in §Dependencies and
Related RFCs before v0.7.0; the dependency is recorded here because the amendment scoped by Q1's census was
this RFC's own table-scope question, now settled in v0.22.0 and not a condition
on these two RFCs' promotion.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.24.0  | 2026-12-18 | **The missing sections are added, Q3/Q4/Q8 are resolved and the stale derived claims are swept.** §Roles and Authorities, §Lifecycle Requirements, §Determinism Requirements, §RFC-0008 Execution Class Mapping, §Error Handling, §Performance Targets, §Implicit Assumptions Audit and §Adversary Analysis are added, closing Q3. Q4 records RFC-0957-a2 A2.44's correction of the D8 row and the archived mission; Q8 points at RFC-0872 v1.7's operational-key exception for `from_did`. The seed-to-key paragraph, R2's remainder, the retention-depth paragraph, the non-signing-slot bullet, the bound item and the wiring paragraph are swept to the landed state (`IDENTITY_PUBLISH_METHOD`, the write-boundary method/epoch checks, archived mission 0010). No requirement changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.23.0  | 2026-12-18 | **The publication wire route is recorded, and Q5/Q7/Q10 are restated to it.** `IDENTITY_PUBLISH_METHOD` allocates the publication message and `IdentityResolverNode::handle_envelope` decodes `PublishMethodRequest` and dispatches it to `RegisterHandler::handle_publication`; RFC-0983 v0.9.0 records the same route and closes its Future Work. Q5, Q6, Q7, Q10, R3, R5, R7, §Security Considerations, §Where the derivation is called and the dependency table now state that the route exists, that no non-test caller constructs a derived method, and that the resolver node's `write_coordinator` defaults to `None` until an operator injects one. Q10 records that the admission route is complete and no RFC-0979 requirement remains unsatisfied.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.22.0  | 2026-12-18 | **Q1 is resolved: RFC-0858 §4.1's family table governs RFC-0858's own labelled derivations.** RFC-0858 v1.113.0 and RFC-0853 v1.7.0 now state one scope: every derivation in RFC-0858 that carries a label uses a label from that table and no other, and no ORR derivation may run through the extract-and-expand primitive unless its label is in that table; the table is not a tree-wide registry. Under the settled narrow reading the thirteen labels outside the table in Q1's re-run census require no row and this RFC's label is admissible. The `ocrypt:nonce:v1` tension is resolved the same way: the prohibition binds ORR only, so `octo-network::ocrypt`'s non-test use is outside it. The `Why this is a new RFC` section scope row, the paragraph after the table, the dependency rows, Q1 and Q10's closing sentence are updated. No derivation, label or vector changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.21.0  | 2026-12-18 | **The post-implementation tree state is applied, and the Q1 call site is re-anchored.** RFC-0983's implementation has landed: `validate_document_write` verifies the root-key proof at the storage boundary, `register` and `register_in_chain` enforce the proof together with `validate_methods` and the epoch rules, `VerificationMethod::derived` and `ed25519_derived` populate provenance while no non-test caller invokes them, `PublishMethodRequest` and `RegisterHandler::handle_publication` form a handler-level publication path with no allocated payload kind or non-test caller, `build_announce_envelope` takes `signer_did` separately, and the identity-resolver node attaches its registry at both receiver-path sites. RFC-0984 and RFC-0985 are Accepted and their implementations landed. R2, R3, R7, §Security Considerations, §Where the derivation is called, Q4, Q5, Q6, Q7, Q10, the dependency table and the Q1 promotion sentence are restated to that state; Q1's `ocrypt:identity:v1:operational` call-site row is moved from the output-buffer declaration to the `hkdf_blake3` call.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.20.0  | 2026-12-15 | **RFC-0983's acceptance applied to R2 and R7, and the Q1 census scope corrected.** RFC-0983 is Accepted, so R2 now admits the third root-key use — authorizing a document-content write — and R7 is restored: an operational key MUST be published and root-authorized before it signs, through RFC-0983's storage-boundary write contract, which the tree has not yet implemented. Q1's table is captioned as the labels absent from RFC-0858 §4.1's table, states the total of 20 resolved labels (13 absent, 7 present), and cites call sites rather than constant declarations. Q5 qualifies the registration producer as the only write-side producer in the workspace and names the storage read-path constructors. Q4, Q5, Q7, Q10, §Security Considerations, §Where the derivation is called and the dependency table are swept for the accepted status and the restored R7. The RFC-0977 determinism row is attributed to RFC-0957-A2 D8. The Status line is brought to v0.20.0.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 0.19.2  | 2026-12-11 | **The R3 carrier claim is restated as current status.** An earlier revision of R3 asserted in the present tense that a `VerificationMethod` has no field that can carry `key_epoch` and enumerated five fields. The landed type carries six, including `derivation: Option<OperationalKeyProvenance>` with `key_epoch: u64`, which RFC-0983 §W6 specifies — so the claim was false and contradicted this RFC's own Q2 four hundred lines later. R3 now names the six fields, states that the provenance field is the only carrier because a `VerificationMethodId` is a UUIDv5 of a caller-supplied name and the derivation is not reversible, and records that no path in the tree populates it (Q5). The conclusion is unchanged: the rule remains unverifiable for retained epochs until a producer publishes a method carrying its provenance.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.19.1  | 2026-12-11 | **The claim sweep is completed across the corpus.** R3's closing sentence no longer says `VerificationMethod.revoked_at` does not yet carry an epoch index: the type carries the epoch index and `revoke_at_epoch` refuses `RESERVED_EPOCH`. What remains is the producer that populates it (Q5) and the authorization artifact that admits it (Q7).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 0.19.0  | 2026-12-11 | **Q1's conclusion is withdrawn against a measured census, and the v0.17.0 sweep was incomplete.** v0.17.0 concluded the two Accepted texts agree and left "one missing table row". Both halves are wrong. The texts do not state the same scope: RFC-0858 §4.1 says "every derivation in this RFC" and separately "every derivation that carries a label", and RFC-0853 §10's clause sits in a paragraph about `dest_key` and the destination's AAD inside a section titled Onion Relay Extension. Q1 now carries a census of every resolved label passed as the `salt` to the primitive by non-test code: **thirteen** are absent from RFC-0858 §4.1's table, of which this RFC's is one, so the answer is zero rows under the narrow reading and thirteen under either broad reading and never one. Two further non-test call sites pass a caller-supplied salt that is not a fixed label and are not counted. A second finding is recorded independently of the scope question: `ocrypt:nonce:v1` is in the same crate's own `FORBIDDEN_DOMAINS` while `ocrypt/session.rs` uses it as a salt in non-test code, and it appears test-only in an ORR test target. Q9's example is corrected twice — the `peer_id` construction is in RFC-0853's §Test Vectors and not §3, and it is a plain BLAKE3-256 digest rather than a primitive call, so it was never a labelled derivation in the sense Q1's clause governs; Q9's conclusion survives on the census instead. The v0.17.0 sweep is completed: the paragraph after the Exhaustiveness scope row, which still stated the withdrawn premise verbatim, is rewritten, and Q9 — which the v0.17.0 revision claimed was swept and was not — is rewritten. The §Why this is a new RFC lead, the Exhaustiveness scope row, the RFC-0853 dependency row and Q10's closing sentence are corrected. No derivation, label, vector or requirement changed. |
| 0.18.0  | 2026-12-11 | **Q2 is answered, and R3's unit is no longer undefined.** RFC-0985 §C8 defines `revoked_at` as an epoch index, refuses `RESERVED_EPOCH` as a value, and states that a signature by a since-revoked key is valid iff the key's epoch is strictly less than `revoked_at`. An earlier version of this row claimed the rule is decidable from the key alone; that is false, because `key_epoch` is an HKDF input beside the root private key and the expand destroys it, so the epoch is read from the published `derivation.key_epoch` that RFC-0983 §W6 requires. Revocation is not retroactive. R3's paragraph that said the unit is undefined in this RFC and in the tree is corrected, and Q4 records that R3's satisfiability is now specified end to end across RFC-0983, RFC-0984 and RFC-0985, so what remains is landing three Drafts rather than deciding an open question.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.17.0  | 2026-12-11 | **Q1's premise is withdrawn as false.** Q1 said RFC-0858 scopes its obligation to its own labelled derivations while RFC-0853 §10 states it globally, and that choosing between them is a maintainer decision because each option amends an Accepted RFC. RFC-0853 §10's exhaustiveness sentence was itself corrected to scope the obligation to the labelled derivations, and RFC-0858 §4.1's corrected sentence states the same scope, so there is no conflict between the two Accepted texts. What remains is one obligation whose table does not carry this RFC's label: the label appears nowhere in RFC-0858, and RFC-0853 §10 is unambiguous that no derivation may run through the extract-and-expand primitive unless its label is in that table. The path is an amendment adding the row, which is a separate RFC. RFC-0858's own tension between "every derivation in this RFC" and "every derivation that carries a label" is recorded for that amendment to settle. The four derived sites that repeated the stale premise are swept: the §Why this is a new RFC and not an amendment to RFC-0858 lead, its Exhaustiveness scope row, the RFC-0853 dependency row, Q9's reading and Q10's closing sentence.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.16.0  | 2026-12-10 | Withdraws the false carrier claim in Q5 and in §Where the derivation is called: mission 0010's scope is the document shape and carries no producer, no proof-carrying request and no authorization check. Corrects R3's checkability sentence, which claimed the no-reuse rule is checkable against retained epochs — a `VerificationMethod` has no field that can carry `key_epoch`, and `VerificationMethodId` is a non-reversible UUIDv5, so the rule is unverifiable for retained epochs too. Withdraws Q7's prescription of an authorization field on the document, with RFC-0983's replay argument. Records that RFC-0983 specifies the artifact R2's withdrawn third use was withdrawn for, so the withdrawal's ground is contested rather than settled, and R2 is not amended here.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.15.0  | 2026-12-10 | **Round-10 review response.** The enumeration confirmed that v0.14.0's central claim survives — the bound caps retention depth, not rotation count, and a current-plus-most-recent-retired document is a valid write on every rotation indefinitely. Both Substantive findings were in the retention-budget sentence. Its unconditional clause gave one answer for every shape and contradicted R3's own later paragraph for any shape whose non-retired method count is not 1, and its symbol was undefined while the document's only definition of M read as the total method count, which makes the arithmetic wrong. The budget is now stated per shape in a table, over N defined as the number of methods whose revoked_at is None. Q4 no longer says retention has no carrier, which read as the formulation R3 withdrew.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 0.14.0  | 2026-12-10 | **Round-9 review response, and the root cause of four wrong revisions of one paragraph.** An exhaustive enumeration of reachable document shapes found that the bound caps **retention depth, not rotation count**. register rewrites verification_methods wholesale and never calls validate_methods, so a document holding current plus most-recent-retired is a valid write on every rotation indefinitely: rotation is unbounded at the current bound, and what the bound costs is the record of older retired epochs. Three earlier revisions counted rotations and were wrong for that one reason. The paragraph now states the distinction, drops the false dichotomy that called eviction a failure, and scopes the publication precondition to a registry being attached. R3's not-satisfiable paragraph no longer says there is nowhere to retain a retired epoch, which contradicted R3's own sentence naming the document as the home: the home exists and register persists into it, and what is missing is a producer and an authorization artifact. Raising the bound is neither necessary for rotation nor sufficient for the Summary promise.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.13.0  | 2026-12-10 | **Round-8's second lens, and v0.12.0 overshot in the opposite direction.** R3 said the Summary promise holds for one rotation at the current bound, while R3's own next paragraph says no path publishes a verification method, so the tree permits zero rotations. The paragraph now separates the two claims: the bound permits one rotation and the tree permits none, so the promise is not delivered at the current bound, nor at any bound until a publication path lands. Raising the bound is necessary but not sufficient. The family section named R3's record as the detector of the hash-then-use divergence, when R3 says that record has no carrier; it now attributes detection to a future publication requirement, as R5 already did. R7's bullet asserted the un-narrowed exposure that Q7 says overstates it; the bullet now carries Q7's narrowing, and records that the narrowing does not weaken the withdrawal because the missing authorization artifact is the ground.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.12.0  | 2026-12-10 | **Round-8 review response, and the third consecutive wrong version of one paragraph.** R3's accounting conditioned on nothing obliging a key-agreement key to be published, which establishes non-obligation, not non-publication — and mission 0010's first scope item allocates a key-agreement verification relationship on VerificationMethod, so an identity that publishes one spends a slot the admission check never inspects. The paragraph now counts **every method the document holds**, separates the two facts an earlier revision conflated, and states the budget as 2 - M with M published methods rather than as a function of R4's allocated set. It records that v0.10.0 and v0.11.0 counted the wrong thing in opposite directions and were wrong for the same reason.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 0.11.0  | 2026-12-10 | **Round-7's second lens, and v0.10.0's per-purpose arithmetic was itself wrong.** The second lens independently confirmed the three findings the first one returned against v0.9.0, and found a fourth against v0.10.0. R3 counted a key-agreement current key against the verification-method bound, but check_key_binding is reached only from the Authorization::Signature arm, so a key-agreement key is never checked against the document and this RFC obliges nothing to publish one. The accounting is over signing purposes in use, not over R4's allocated set: P is at most 1 today, such an identity can rotate once, and a second signing purpose would leave no retired slot at all. The paragraph no longer says the Summary promise holds only while the bound is raised, which overstated the single-purpose case. The integration-test target is now described precisely: compiled with cfg(test) enabled, source carrying no attribute. The dependency rows drop status words, per the house rule that a reference carries only the number.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.10.0  | 2026-12-10 | **Round-7 review response, and two of v0.9.0's own corrections were wrong.** Round 7 returned FAIL on three Substantive findings, and two of them are errors v0.9.0 introduced while fixing round 6. R5's justification for pinning the seed was inverted: a hash-then-use implementation derives the same seed and publishes different verification-method bytes, so a vector over the **key** would catch that divergence and the seed vector will not. R5 now pins the seed because the seed is what R5 governs, and states plainly what the seed vector does not catch, which is what §The family already said. R3's bound arithmetic ignored the purpose dimension: R4 allocates two purposes and admission requires each signing key to be an unrevoked verification method, so the accounting is per purpose in use — a single-purpose identity gets one current plus one retired, and an identity using both gets two current and no retired slot at all, so it cannot rotate even once while retaining the record. §Where the derivation is called said both registry-attaching callers are under cfg(test); one is an integration-test target that carries no cfg(test). The 0.9.0 revision's claim that all four of its corrections were verified is withdrawn.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 0.9.0   | 2026-12-10 | **Round-6 review response.** Round 6 returned FAIL: one lens passed with zero Substantive findings, the other returned four, and each of the four would have decided it alone. All four are verified against source and all four are real. Q4 and the RFC-0957-a2 dependency row claimed this RFC had not amended RFC-0957-a2, when v0.8.0 added A2.43 in the same commit — the stale sentence is withdrawn and Q4 now records the amendment and what it left uncorrected. R5 required a vector pinning the derived key while §Test Vectors publishes seeds; R5 now pins the seed, with the reason the distinction is load-bearing rather than a wording preference. R3 now states what its bound costs: the root key is a separate field, so the whole bound holds one current plus one retired epoch, a third epoch has nowhere to go, and §Summary's promise is bounded at two epochs until mission 0010 raises the method bound. §Where the derivation is called said one caller attaches a registry when there are two, both under cfg(test). The three Drift findings this round produced are flagged as a mission rather than edited.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 0.8.0   | 2026-12-10 | **Round-5 review response.** Two lenses returned FAIL. The first verified every substantive v0.7.0 claim against source and all seven hold; the defects were one misattributed quotation, unswept derived text, and a version pin this revision had not advanced. Q10's quotation is corrected: in RFC-0981 the phrase "Required, not Optional" is attached to this RFC's dependency row, not to D4b, and the reason it gives is that D4b gates D4. Q10 also states the scope of its own refusal — without a registry the dispatcher admits a key whose own canonical DID equals from_did, which is the operational key signing as itself rather than for an identity. The unswept sites are corrected in the same change: the revocation-growth mission no longer says R3's retention has a home; mission 0010's frontmatter no longer calls the method bound saturated; RFC-0957-a2 gains A2.43 retracting A2.42's retention premise, because an Accepted RFC stating a false tree fact is worse than a Draft citing one; and the saturation wording in rich_document.rs and did_registry.rs now separates the design's intent from the tree's state, which is the distinction Q6 was corrected to make. The implementation module's doc carries R1's seed pin, and the key-ring mission's Status points at the section that supersedes it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 0.7.0   | 2026-12-10 | **Round-4 review response.** Round 4 returned one HIGH and nine MEDIUM across two lenses, and every one was a consequence of v0.6.0's own text or of derived text v0.6.0 did not sweep. R1 now pins the input's byte form to the Ed25519 seed, as the output's form was already pinned. R3 states that it is not satisfiable in the tree: no path publishes a verification method, so retention has nowhere to live and epoch monotonicity has no record to consult — stated rather than presented as resolved by the bounding. Q4 is corrected from a process asymmetry to a false premise: RFC-0957-a2's A2.42 argument that a retired key ceasing to be honoured is not a mechanism this tree lacks rests on a retention that has no carrier. Q5 records the second DidDocument producer outside the workspace. Q6 is corrected again: the saturation an earlier revision recorded is the constant's doc-comment rationale, not a measured state, and it contradicts Q5 — no non-test code writes any verification method, so an identity today uses none of the bound. Q7's exposure is narrowed: the network path refuses at the coordinator step with CoordinatorUnavailable and every construction site passes None, so the exposure is a direct local storage write, not a remote filing. R7 stays withdrawn, and the ground is restated — the authorization artifact does not exist anywhere, which is not the same claim. Q10 is new: a key this RFC derives is refused as Unbound by every dispatcher in the tree, and RFC-0981's D4b and RFC-0982's promotion condition both wait on that. The mission, the dispatcher's doc comments and the end-to-end vector were swept in the same change. The v0.6.0 sweep was incomplete and this row does not claim otherwise.                                                                                                                  |
| 0.6.0   | 2026-12-10 | **Round-3 review response, and R7 is withdrawn.** Round 3 returned two HIGH findings, both consequences of R7, which v0.4.0 added. R7 is withdrawn rather than reworded: `RegisterRequest` carries no key-holder proof while `RevokeRequest` in the same module carries `revoker_public_key` and `revoker_proof`, `DidDocument` has no authorization field, and `register` overwrites `verification_methods` wholesale, so a caller who learns an identity's public root key can file a document under its DID. A requirement whose enforcement point does not exist, and whose absence is exploitable, is not a requirement this RFC may state. R2 returns to two permitted uses, and the third is recorded as withdrawn. R3's retention is bounded by the verification-method limit instead of left as an unbounded MUST. Q6 is corrected twice: the bound is already saturated by the dual-format identity, so an operational key has no slot at all, and the failure mode is not a refused write — `validate_methods` is never called from `register`, so an over-bound document is written and every subsequent resolve fails, making the identity unverifiable. Q7 records the missing authorization, Q8 the unamended `from_did` conflict with RFC-0872 Rule G1.2, and Q9 that `ocrypt:identity:v1` is already RFC-0853's overlay-identity domain. The seed-to-key step is now specified: the 32 bytes are the algorithm's key material directly, with no further hash or wrap. The v0.5.0 sweep was incomplete and this row does not repeat its claim.                                                                                                                                                                                                                                                                                                                                     |
| 0.5.0   | 2026-12-10 | **Round-2 review response.** R2's list of permitted root-key uses now names authorizing publication, which v0.4.0's R7 required without listing it. The claim that substitution needs no builder change is corrected: `build_announce_envelope` binds `signer_did` to `from_did`, so an operational-key signer cannot be expressed until the builder takes `signer_did` separately — an API change, not a wire change. §Test Vectors is swept to seeds: the column is renamed, the prose says seed, TV-0979-3 is marked as the unclamped `key-agreement` seed, and the `0x42` root is stated as a fixed test input that does not satisfy R1. §Security Considerations gains entries for R7 and for R1's entropy requirement. The lead sentence no longer calls RFC-0858's table the tree's family while Q1 is open, and the registry claim is narrowed to node crates. Q5 records that the registration surface cannot carry a verification method, and Q6 that `MAX_VERIFICATION_METHODS` is 2, which R3 and R7 share. The derived sites are swept: the implementation module, the end-to-end vector and the mission no longer state the withdrawn R3 capability, the module no longer calls the output unconditionally an Ed25519 seed, and the mission's frontmatter no longer states the exhaustiveness reading as settled.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.4.0   | 2026-12-10 | **Round-1 review response.** The primitive is now specified byte for byte, including the one-byte counter, so this RFC's own vectors are reproducible from it; RFC-0858 §4.1 is cited for the zero-padding rule it actually owns. R6's rationale is corrected: non-recoverability rests on one-wayness under a fixed public key plus R1's high-entropy requirement, not on PRF security in the key, and the RFC 5869 mis-citation is removed. The purpose set's output is stated as a seed per purpose, with `key-agreement` seeding an X25519 secret clamped as RFC 7748 requires. R3 names the DID document as the record's home and withdraws the claim that a verifier can decide whether a signature was valid when it was made, because the unit of `revoked_at` is undefined. **R7 is added**: an operational key MUST be published as a verification method before it signs. §Where the derivation is called states that substitution is caller-side with no wire change, names the enforcement point and the eight call sites, and records that nothing attaches a registry today. §Dependencies and Related RFCs and §Open Questions are added; Q1 records the RFC-0853 §10 versus RFC-0858 §4.1 conflict as blocking and a maintainer decision. The stale wire-freeze row is corrected to `0x0106`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 0.3.0   | 2026-12-05 | **R5 names both homes.** v0.2.0 required "exactly one implementation in the tree, in the identity substrate", which read as one home for both the primitive and the derivation. The RFC-0853 §1.1 primitive is shared by every labelled derivation and therefore cannot live in the identity substrate, which sits above it; it is in the Layer A crate that hosts it, and `octo-ident` reaches it. R5 now names the two homes separately, states that a delegating function keeping its signature is not a second implementation, and forbids a second copy of the construction.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.2.0   | 2026-12-05 | **The purpose tag's encoding is pinned, and the vectors land.** v0.1.0 said `purpose_tag` is "the length-prefixed ASCII purpose, defined below" and then listed only the purposes, not the length encoding — so two implementations could each be correct and derive different keys. It is now `u8_be(len(purpose)) ‖ purpose`, with the info string's total length stated and a wider prefix forbidden. TV-0979-1 to TV-0979-3 are added, computed with an implementation independent of the tree's.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 0.1.0   | 2026-12-05 | Initial draft. Specifies the `ocrypt:identity:v1:operational` derivation, the epoch and purpose binding, the root-key prohibition, and the reason this is not an RFC-0858 amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
