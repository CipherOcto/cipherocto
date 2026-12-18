---
name: 0979-operational-key-derivation
description: "A root key that outlives its derived operational keys needs a labelled derivation, and the tree had none. RFC-0858 carries the onion family's labelled derivations but is the wrong home: its family is onion-routing purposes, its wire is frozen at 0x0106, and whether its exhaustiveness obligation is scoped to its own derivations or is global was Q1's question until RFC-0979 v0.22.0 settled it — the table governs RFC-0858's own labelled derivations and this RFC's label needs no row. RFC-0979 specifies the derivation at its own home. This mission carries the implementation and the byte-exact test vector."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.2"
  depends_on:
    - RFC-0979
    - RFC-0853
    - RFC-0010
    - mission:0010-verification-relationships-and-key-rotation
---

# Mission `0979-operational-key-derivation` v1.2

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-18 by @mmacedoeu. Implemented 2026-12-18. This mission was
filed as an RFC-0858 amendment and **restated** when the survey showed RFC-0858
to be the wrong home. The derivation now has its own
RFC, RFC-0979 (now Accepted), and this mission carries the code and the vectors.

**R5 is satisfiable, and it has been amended.** RFC-0979's R5 requires the
derivation to have exactly one implementation, "in the identity substrate".
The RFC-0853 §1.1 primitive it must use used to live in `octo-network`, which
depends on `octo-ident`, so `octo-ident` could not reach it and `octo-sync`
could not either. It now lives in `crates/cipherocto-hkdf-blake3`, a Layer A
crate below all three. R5 as written then named one home for two things, so
RFC-0979 v0.3.0 names them separately: the primitive has one implementation in
the Layer A crate, the derivation has one in the identity substrate, and a
function that delegates to the primitive while keeping its own signature is not
a second implementation. Mission
`the-mission-key-ring-is-not-the-kdf-its-own-spec-names` records the divergence
that the original gap caused and the fix that closed it.

## Why the home changed

The first version of this mission proposed adding a row to RFC-0858 §4.1's
family table. Four measured properties argued against it.

| Criterion            | Finding                                                                                                                                                                                                                         |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Scope fit            | RFC-0858's family is `ocrypt:onion:v2:*` and every row is an onion-routing purpose. An identity derivation is not one.                                                                                                          |
| Wire freeze          | RFC-0858's wire is frozen at `0x0106` since v1.101.0, when F19's per-hop outer header moved it; every revision from v1.4.4 to v1.100.0 was a rule change on `0x0105`.                                                           |
| Exhaustiveness scope | RFC-0979 Q1 settles the scope in v0.22.0: RFC-0858 v1.113.0's table is exhaustive over RFC-0858's own labelled derivations, RFC-0853 v1.7.0 scopes §10's clause the same way, and this RFC's label is admissible without a row. |
| Primitive reuse      | RFC-0853 §1.1 is the normative primitive and is already shared, so a new RFC cites it rather than restating it — no parallel construction.                                                                                      |

The third row is **settled in RFC-0979 v0.22.0**. RFC-0858 scopes its
obligation to its own labelled derivations and RFC-0853 section 10 scopes its
clause the same way, so under the settled narrow reading the thirteen labels
outside the table require no row and this RFC's label is admissible without one.

The rest of the argument does not turn on that scope. A row smuggled into the
onion table under an `ocrypt:onion:v2:*` label would satisfy the letter of
RFC-0858's obligation while putting a non-onion purpose inside an onion family.

## The sender-binding gap this exposed

RFC-0976 Rule G5 makes `from_did` an asserted echo: the receiver derives the
identity from the signer's key and MUST refuse a value that does not name that
key, the refusal being **by key** — the canonical and signature forms are two
spellings of one key and both are accepted for it. Rule G6 adds that the
comparison is never string equality. Neither was implemented anywhere.

The dispatcher verified each `Authorization::Signature` under the key embedded
in `signer_did` and never compared that key with `from_did`. The signature
preimage covers `from_did`, so a signature was bound to the claimed sender — but
only in the sense that the signer chose to sign that string. Any key could sign
an envelope claiming any sender, and the receiver would accept it.

The gap was invisible because every signing site in the tree sets
`signer_did: from_did.clone()`, and RFC-0872 records the resulting invariant as
"a de-facto convention, enforced nowhere". It is now enforced at check 10, with
`ProtocolError::SenderSignerMismatch` for the case where the signature is good
and the claim about who sent it is not.

That check is also the gate RFC-0979 has to pass through. An operational key
signs with `signer_did != from_did` by design, so the dispatcher refuses it
until something ties the operational key to the identity. What the dispatcher
consults is the identity's document, not a string comparison — see below. That
is a **lookup, while the write authorization lives at the storage boundary**:
RFC-0983's root-key proof is enforced where a document is written, and RFC-0979's
R7 is restored.

## What R2 actually needs

R2 was previously recorded as blocked on rollout order — every envelope in the
tree is root-signed, so refusing a root signer breaks all current traffic. That
framing was incomplete, and the follow-up measurement corrected it twice: first
to "a missing mechanism", then to "the mechanism is already here". **The second
correction was itself wrong and is withdrawn here.** The dispatcher can read a
method list, and RFC-0983's proof-carrying write now authorizes an entry at the
storage boundary. The wire route exists — `IDENTITY_PUBLISH_METHOD` carries
`PublishMethodRequest` and `IdentityResolverNode::handle_envelope` dispatches it
to `RegisterHandler::handle_publication` — but no non-test caller constructs a
derived method, and the resolver node's `write_coordinator` defaults to `None`
at every construction site.

| Question                                              | What the tree has                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Is there a type saying "identity X authorizes key K"? | `DidDocument` carries the identity's root `public_key` plus typed `verification_methods`, each with its own `revoked_at` and custody posture — it still carries **no authorization, signature or proof field**. RFC-0983's `DocumentWriteAuthorization` carries the root-key proof to the storage boundary, which verifies it before a write. An earlier revision of this mission answered "yes" and that answer was wrong. |
| Does adding a key move the DID?                       | No, by design: the canonical hash covers only `(public_key, revoked)`, so a verification method is a document update and not a DID regeneration. That is exactly RFC-0979's premise.                                                                                                                                                                                                                                        |
| Is there a source of documents?                       | Yes. `DidRegistry` is an object-safe trait in `octo-ident`, implemented over storage in `octo-ident-storage` and already injected as `Arc<dyn DidRegistry>` by the resolver node.                                                                                                                                                                                                                                           |
| Is there a root-key rotation record?                  | Yes, and only locally: `octo-wallet`'s `IdentityRotationEvent` in the wallet index, for **root** rotation.                                                                                                                                                                                                                                                                                                                  |

So the linkage does not travel in the envelope. It would live in the identity's
document, and the dispatcher is given the registry trait rather than any store,
which keeps storage out of the protocol. The write authorization has landed at
the storage boundary; what is missing is not the place, the authorization or
the wire route but a caller: no non-test caller constructs a derived method, and
the resolver node's `write_coordinator` defaults to `None` at every construction
site.

### What landed

`ReferenceDispatcher::with_key_registry` wires an `Arc<dyn DidRegistry>` into
check 10. With one, `from_did` names an **identity** and the signing key must
appear as an unrevoked verification method of that identity's document:

| The signing key is…              | Outcome                                                                                                                                                                                                                                                                    |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the identity's own root key      | refused — RFC-0979 R2                                                                                                                                                                                                                                                      |
| an unrevoked verification method | admitted — `PublishMethodRequest` travels over `IDENTITY_PUBLISH_METHOD` to `RegisterHandler::handle_publication`, but no non-test caller constructs a derived method and the resolver node's `write_coordinator` defaults to `None`, so no node-path key reaches it today |
| a revoked verification method    | refused                                                                                                                                                                                                                                                                    |
| not in the document              | refused                                                                                                                                                                                                                                                                    |
| and the identity has no document | refused                                                                                                                                                                                                                                                                    |

Without a registry the dispatcher keeps the RFC-0976 Rule G5/G6 rule, because it
cannot tell an operational key from a stranger's. The two are not alternatives:
the stronger rule replaces the weaker one, and the weaker one is what a node
without a document source can honestly enforce.

### R3's home is the DID document, and the write boundary now persists it

R3 was recorded as having no home: nothing held operational-key epoch history,
so a free-standing type would have had no consumer. The document is that home:
the DID document is the retention home and `register` persists methods into it
through the root-authorized storage boundary. The end-to-end vector in
`crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs` exercises it.

**The home has a write boundary, and no non-test producer.** RFC-0983's
implementation landed the root-key authorization (`validate_document_write`),
the method-set validation and the epoch rules at the write boundary, and the
derived constructors `VerificationMethod::derived` / `ed25519_derived` populate
the provenance. What the tree still lacks is a non-test caller: no non-test code
constructs a derived method, so the rows below are exercised by that vector and
by nothing else. The wire route exists — `IDENTITY_PUBLISH_METHOD` carries
`PublishMethodRequest` to `RegisterHandler::handle_publication` — but the
resolver node's `write_coordinator` defaults to `None` at every construction
site. With no record constructed by a running path, "MUST NOT reuse a retired
epoch" has nothing to check against.

| R3's requirement                                  | How the document carries it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Epochs are monotonic and never repeat             | The derivation's `key_epoch` is an input, and the method's id names it. The id is the only place the epoch is recorded, and only the vector writes one.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| A retired epoch is retained as a record           | The retired method stays in `verification_methods` with a `revoked_at`; it is not dropped. The bound is `MAX_VERIFICATION_METHODS = 2`; the root key is a separate field, so both slots are available to operational methods. The bound counts **every method the document holds**, and it caps retention depth, not rotation count: `register` rewrites `verification_methods` wholesale, and the write boundary calls `validate_methods` through `validate_document_write` and enforces the epoch rules, so `{current, most-recent-retired}` is within the bound and is a valid write on every rotation indefinitely. A signing key must be published to be admitted **when a registry is attached** (a registry-less dispatcher admits by key equality and never consults the document); a non-signing key is never checked but may still occupy a slot. What the bound costs is the record of older retired epochs. |
| A retired epoch is refused, not silently accepted | The record is what makes it refusable — the receiver can see which epoch signed. RFC-0985 §C8 defines the unit of `revoked_at` as an epoch index: a signature by a since-revoked key is valid iff the method's published epoch is strictly less than `revoked_at`. The derived constructors `VerificationMethod::derived` and `ed25519_derived` populate the provenance, but no non-test caller invokes them, so a method without provenance remains undecidable and the receiver refuses a revoked method rather than evaluating it as of a time.                                                                                                                                                                                                                                                                                                                                                                      |

The vector derives epoch 1, publishes it, signs with it, rotates to epoch 2, and
asserts four things: the operational key is admitted, the root key is refused,
the retired epoch is refused **and still present in the document**, and the
canonical DID is the same string before and after. That is the whole RFC-0979
story in one place, and it is the reference for what a node adopting RFC-0979
has to do.

Two limits of the vector are worth stating, because a reader would otherwise
take it as proof that the mechanism is live. Its registry is an in-memory one
that stores whatever document it is handed, so it demonstrates a document
**shape** rather than a reachable publication path; and its rotated document
carries exactly two methods, which is the entire bound. The bound caps retention
depth, not rotation count: the identity retains the most recent retired epoch
and loses the record of any older one, while rotation itself remains unbounded
because `register` rewrites the method list wholesale.

### Decided: no `signed_at` field

RFC-0853 §12 keeps signatures made before the revocation epoch valid, "to avoid
chain reorganization". The obvious way to honour that at the envelope boundary
is a `signed_at` field, and the question was put to a decision. The decision is
**no**, and the reason is not the wire cost.

**The party who would assert the signing time is the key that was revoked.** A
self-asserted timestamp lets a revoked key mint signatures that claim to predate
its own revocation, which is exactly the attack revocation exists to stop.
Nothing else in the envelope bounds the signing time either: the expiry, the
nonce and the envelope id are all chosen by the sender, and the TTL ceiling is
checked against the receiver's clock rather than anything the sender claims.

So "made before the revocation" is knowable only to a verifier that observed the
signature before the revocation. For a first-time arrival under a revoked key,
the honest answer is that the receiver cannot know, and it refuses.

What would actually deliver RFC-0853's intent is an **independent witness** of
when a signature existed: a notary, or a receiver-side first-seen record that
outlives the envelope. The dispatcher already has a seen-set, and it refuses
replays, so the sound subset of retroactive validity has no consumer today.

The cost the decision avoids is real but secondary: the field would have touched
89 envelope construction sites, changed the wire, and required RFC-0871 and
RFC-0875 amendments — to buy a weaker security property.

**The unit ambiguity this exposed, now settled.** When this section was written
`VerificationMethod.revoked_at` had no defined unit; RFC-0985 §C8 now defines it
as an epoch index, `revoke_at_epoch` refuses `RESERVED_EPOCH`, and
`validate_epochs` checks it at decode. `derivation: Option<OperationalKeyProvenance>`
is the other epoch-bearing field. Nothing outside tests writes `revoked_at`
through a non-test node path, and its supported use remains `is_revoked()`.

### What this leaves open

**Post-implementation correction.** RFC-0983's implementation landed the
resolver node's registry wiring: `dispatcher_for` attaches the registry and
`with_dispatcher` re-attaches it to an injected dispatcher, so the earlier
statement that no node passes a registry is no longer true. The other three node
crates still build a dispatcher with no registry, and the resolver node's
deprecated `default_dispatcher` test-only helper passes none. `with_key_registry`
now has those two non-test callers in addition to the RFC-0979 end-to-end test
(`crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs`) and the
dispatcher's own test module.

The document-write boundary has also changed: `validate_document_write` verifies
the root-key proof, `validate_methods` refuses an over-bound or malformed method
set, and `enforce_epoch_rules` enforces the epoch rules, on both `register` and
`register_in_chain`. The earlier measurement that the write path carried no
authorization no longer applies.

**Deriving keys is still separate from publishing them.** RFC-0979's derivation
produces an operational key, and the vector shows what publishing it looks like,
but no node derives one, constructs a derived method, publishes it as a
verification method, and signs with it. The wire route exists —
`IDENTITY_PUBLISH_METHOD` allocates the publication message and
`IdentityResolverNode::handle_envelope` dispatches `PublishMethodRequest` to
`RegisterHandler::handle_publication` — but no non-test caller constructs a
derived method and the resolver node's `write_coordinator` defaults to `None` at
every construction site. Until that producer and an operator-supplied
coordinator land, the admission branch has no node-path producer.

## Scope

1. Implement the `ocrypt:identity:v1:operational` derivation in the identity
   substrate, using the RFC-0853 §1.1 primitive byte for byte. One
   implementation, no second.
2. Add the byte-exact test vectors RFC-0979 requires: the derived **seed** for a
   fixed root key, epoch and purpose; a different epoch deriving a different
   seed; a different purpose deriving a different seed.
3. Enforce the root-key prohibition where envelopes are signed. RFC-0979 makes
   it a requirement rather than a recommendation, so a root key presented as an
   envelope signer must be refused rather than accepted. **Landed as an
   enforcement point:** `ReferenceDispatcher::with_key_registry` refuses a root
   key and admits only an unrevoked verification method of the identity's
   document. What remains is a node that derives a key, publishes it, signs
   with it, and wires the registry — see §What R2 actually needs. Until that
   node exists, a key RFC-0979 derives has no node-path admission: the
   identity-resolver node now attaches its registry, so a derived key absent
   from the document is refused as `SignerBinding::Unbound` (or
   `UnknownIdentity` when the identity has no document), while the other three
   node crates' dispatchers are registry-less and return `SenderSignerMismatch`
   (RFC-0979 Q10). Without a registry the dispatcher admits
   a key whose own canonical DID equals `from_did`, which is the operational
   key signing as itself rather than for an identity.
4. Record retired epochs in the identity's DID document rather than as a
   floor, so a verifier can see which epoch signed. RFC-0985 §C8 defines the
   unit of `revoked_at` as an epoch index, so a signature by a since-revoked
   key is valid iff the method's published epoch is strictly less than
   `revoked_at`. The derived constructors `VerificationMethod::derived` and
   `ed25519_derived` populate the provenance, but no non-test caller invokes
   them, so a retained epoch without provenance is undecidable and the receiver
   refuses a revoked method. The staleness-gate work reached the same conclusion
   for writer epochs, and the two should not diverge.
5. Keep the DID stable. Deriving, rotating and retiring an operational key must
   not move the canonical hash, and a test must pin that.

## Acceptance criteria

- [x] The derivation exists once, in the identity substrate, and matches
      RFC-0979's table. `derive_operational_key` in
      `crates/octo-ident/src/operational_key.rs` delegates to the Layer A
      `cipherocto_hkdf_blake3::hkdf_blake3` primitive and is the only copy.
- [x] The three test vectors pass, and mutating the label, the epoch binding or
      the purpose binding turns at least one of them red. `tv_0979_1_…` through
      `tv_0979_3_…` in `operational_key.rs` pin the three seeds, the different
      epoch and purpose cases assert the seeds differ, and
      `tv_0979_1_a_mutated_label_derives_a_different_seed` asserts a mutated
      label changes TV-0979-1.
- [x] A root key presented as an envelope signer is refused. `check_key_binding`
      returns `SignerBinding::RootKey`; TV-0979-E1 in
      `crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs` asserts
      the refusal and TV-0979-E2 asserts a revoked method is refused.
- [x] Retired epochs are retained in the identity's DID document, and a
      signature made under a retired epoch is refused rather than silently
      accepted. TV-0979-E2 asserts the retired method stays in
      `verification_methods` with `revoked_at` set and its signature is refused
      as `SignerBinding::RevokedMethod`. RFC-0985 §C8 defines `revoked_at` as an
      epoch index; the derived constructors populate the provenance, but no
      non-test caller invokes them, so a method without provenance is undecidable
      and refused.
- [x] The DID does not move across a derivation, a rotation or a retirement, and
      a test pins that. TV-0979-E2 asserts the canonical DID string is identical
      before and after rotation, and `rotating_an_operational_key_does_not_move_the_did`
      pins the pure-function property in `operational_key.rs`.

## Why this is filed rather than attempted

The derivation is specified; the code is not blocked on a decision any more.
What remains is implementation plus the vectors, and the vectors matter more
than they look: a derivation with no byte-exact vector is one that a second
implementation can disagree with silently, which is the failure RFC-0858's own
history records for its first revision.
