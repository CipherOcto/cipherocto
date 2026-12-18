---
name: 0979-operational-key-derivation
description: "A root key that outlives its derived operational keys needs a labelled derivation, and the tree has none. RFC-0858 carries the onion family's labelled derivations but is the wrong home: its family is onion-routing purposes, its wire is frozen at 0x0106, and whether its exhaustiveness obligation is scoped to its own derivations or is global is open and blocking (RFC-0979 Q1). RFC-0979 specifies the derivation at its own home. This mission carries the implementation and the byte-exact test vector."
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

Claimed 2026-12-18 by @mmacedoeu. Implemented 2026-12-18. This mission was
filed as an RFC-0858 amendment and **restated** when the survey showed RFC-0858
to be the wrong home. The derivation now has its own
draft, RFC-0979, and this mission carries the code and the vectors.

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

| Criterion            | Finding                                                                                                                                                                                                                                                  |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Scope fit            | RFC-0858's family is `ocrypt:onion:v2:*` and every row is an onion-routing purpose. An identity derivation is not one.                                                                                                                                   |
| Wire freeze          | RFC-0858's wire is frozen at `0x0106` since v1.101.0, when F19's per-hop outer header moved it; every revision from v1.4.4 to v1.100.0 was a rule change on `0x0105`.                                                                                    |
| Exhaustiveness scope | RFC-0858's obligation covers every derivation **that carries a label** using a label from **its** table, while RFC-0853 section 10 states the same obligation globally. The two Accepted texts conflict and RFC-0979 Q1 records it as open and blocking. |
| Primitive reuse      | RFC-0853 §1.1 is the normative primitive and is already shared, so a new RFC cites it rather than restating it — no parallel construction.                                                                                                               |

The third row is **open, not settled**. RFC-0858 scopes its obligation to its
own labelled derivations; RFC-0853 section 10 states it globally, over every
derivation run through the primitive. Under the first reading an identity
derivation with its own label does not violate the obligation; under the second
it does. RFC-0979 does not choose between them, and Q1 records the decision as
a maintainer one because each option amends an Accepted RFC.

The rest of the argument does not turn on that choice. A row smuggled into the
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
is a **lookup, not an authorization**: nothing in the tree authorizes an entry
in a document's method list, which is why RFC-0979's R7 was withdrawn.

## What R2 actually needs

R2 was previously recorded as blocked on rollout order — every envelope in the
tree is root-signed, so refusing a root signer breaks all current traffic. That
framing was incomplete, and the follow-up measurement corrected it twice: first
to "a missing mechanism", then to "the mechanism is already here". **The second
correction was itself wrong and is withdrawn here.** The dispatcher can read a
method list, but no artifact in the tree can authorize an entry in it, so there
is no mechanism that authorizes a key — only a lookup that would admit one if
some path published it. No path does.

| Question                                              | What the tree has                                                                                                                                                                                                                                                                                                                                        |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Is there a type saying "identity X authorizes key K"? | **No.** `octo-ident`'s `DidDocument` carries the identity's root `public_key` plus typed `verification_methods`, each with its own `revoked_at` and custody posture — but it carries **no authorization, signature or proof field**, so nothing says who may add an entry. An earlier revision of this mission answered "yes" and that answer was wrong. |
| Does adding a key move the DID?                       | No, by design: the canonical hash covers only `(public_key, revoked)`, so a verification method is a document update and not a DID regeneration. That is exactly RFC-0979's premise.                                                                                                                                                                     |
| Is there a source of documents?                       | Yes. `DidRegistry` is an object-safe trait in `octo-ident`, implemented over storage in `octo-ident-storage` and already injected as `Arc<dyn DidRegistry>` by the resolver node.                                                                                                                                                                        |
| Is there a root-key rotation record?                  | Yes, and only locally: `octo-wallet`'s `IdentityRotationEvent` in the wallet index, for **root** rotation.                                                                                                                                                                                                                                               |

So the linkage does not travel in the envelope. It would live in the identity's
document, and the dispatcher is given the registry trait rather than any store,
which keeps storage out of the protocol. What is missing is not the place but
the act: nothing authorizes a method to be there, and nothing publishes one.

### What landed

`ReferenceDispatcher::with_key_registry` wires an `Arc<dyn DidRegistry>` into
check 10. With one, `from_did` names an **identity** and the signing key must
appear as an unrevoked verification method of that identity's document:

| The signing key is…              | Outcome                                                                                                         |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| the identity's own root key      | refused — RFC-0979 R2                                                                                           |
| an unrevoked verification method | admitted — and this branch has no producer: no path publishes a verification method, so no key reaches it today |
| a revoked verification method    | refused                                                                                                         |
| not in the document              | refused                                                                                                         |
| and the identity has no document | refused                                                                                                         |

Without a registry the dispatcher keeps the RFC-0976 Rule G5/G6 rule, because it
cannot tell an operational key from a stranger's. The two are not alternatives:
the stronger rule replaces the weaker one, and the weaker one is what a node
without a document source can honestly enforce.

### R3's home is the DID document, and the home has no writer

R3 was recorded as having no home: nothing held operational-key epoch history,
so a free-standing type would have had no consumer. The document is that home:
the DID document is the retention home and `register` persists methods into it.
The end-to-end vector in
`crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs` exercises it.

**The home has no writer.** No non-test code in the tree publishes a
verification method, so every row below is exercised by that vector and by
nothing else, and RFC-0979 states in R3 that the requirement is not satisfiable
in the tree today. What the tree lacks is a **producer** that publishes a method
and an **authorization artifact** saying who may add one; with no record to
consult, "MUST NOT reuse a retired epoch" has nothing to check against.

| R3's requirement                                  | How the document carries it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Epochs are monotonic and never repeat             | The derivation's `key_epoch` is an input, and the method's id names it. The id is the only place the epoch is recorded, and only the vector writes one.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| A retired epoch is retained as a record           | The retired method stays in `verification_methods` with a `revoked_at`; it is not dropped. The bound is `MAX_VERIFICATION_METHODS = 2`; the root key is a separate field, so both slots are available to operational methods. The bound counts **every method the document holds**, and it caps retention depth, not rotation count: `register` rewrites `verification_methods` wholesale and never calls `validate_methods`, so `{current, most-recent-retired}` is a valid write on every rotation indefinitely. A signing key must be published to be admitted **when a registry is attached** (a registry-less dispatcher admits by key equality and never consults the document); a non-signing key is never checked but may still occupy a slot. What the bound costs is the record of older retired epochs. |
| A retired epoch is refused, not silently accepted | The record is what makes it refusable — the receiver can see which epoch signed. RFC-0985 §C8 defines the unit of `revoked_at` as an epoch index: a signature by a since-revoked key is valid iff the method's published epoch is strictly less than `revoked_at`. No producer populates the provenance yet, so the retained epoch is unverifiable today and the receiver refuses a revoked method rather than evaluating it as of a time.                                                                                                                                                                                                                                                                                                                                                                         |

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
carries exactly two methods, which is the entire bound, so a third epoch would
have nowhere to go.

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

**A unit ambiguity this exposed.** `VerificationMethod.revoked_at` has no
defined unit. Nothing writes it outside tests, the tests use values that read as
unix seconds, and the RFC-0977 revocation record in `octo-protocol` names its
own field `revoked_at_millis_unix`. Any future comparison against a time must not
assume either; the field's doc now says so, and its supported use remains
`is_revoked()`.

### What this leaves open

**Who wires the registry.** No node passes one yet, so R2 is enforceable but not
enforced. That is the same shape as the composition-root gap in mission
`the-staleness-gate-has-no-composition-root`: the rule exists, the deployment
that turns it on does not.

**Measured: the composition root already exists, and wiring it is a reorder.**
`with_key_registry` has two callers: the RFC-0979 end-to-end test
`crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs`, an
integration-test target carrying no `#[cfg(test)]`, and the dispatcher's own
test module, which is under `#[cfg(test)]`. Four node crates build a
`ReferenceDispatcher` and none does:
`octo-identity-resolver-node`, `octo-reputation-anchor-node`,
`octo-capability-issuer-node` and `octo-wallet-node`, two construction sites
each.

The resolver node is the one where the registry is already in scope, and the
ordering is the only thing in the way. In `IdentityResolverNode::new` the
dispatcher is built on the line **before** the registry is materialized:

```rust
let node_id = required_node_id(&config)?;
let dispatcher = dispatcher_for(node_id);          // no registry yet
let registry = Self::materialize_registry(&config);
```

and the receiver rebuilds it the same way, with `node.registry` cloned a few
lines above `dispatcher_for(node.node_id)`. So for this node "who wires the
registry" is not a deployment question at all — it is a two-line reorder, and the
`Arc<dyn DidRegistry>` the dispatcher wants is the field the node already holds.

**Measured: wiring it today would refuse every envelope.** That reorder cannot
land on its own. Every `DidDocument` registered anywhere in the resolver node's
tests and handlers is root-key-only:

```rust
DidDocument {
    public_key: pk,
    revoked: false,
    ..Default::default()
}
```

and `verification_methods` appears nowhere in the crate. R2 refuses a root key as
an envelope signer by design, so a dispatcher carrying this node's registry would
refuse **all** current traffic — every sender in the tree signs with the root key
today. This is the ordering constraint stated precisely: the registry can be
wired the moment identities publish verification methods, and not before.

So the open item is narrower than "no composition root". The composition root
exists and is cheap; the **producer** does not. The derivation-and-publication
step below is the prerequisite, and wiring the resolver node's registry is the
natural first enforcement point once it lands.

**Deriving keys is still separate from publishing them.** RFC-0979's derivation
produces an operational key, and the vector shows what publishing it looks like,
but no node derives one, publishes it as a verification method, signs with it,
and wires the registry. Until a node does all four, the admission case has no
producer — and per the measurement above, until that producer exists the
enforcement point cannot be turned on without refusing everything.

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
   node exists, a key RFC-0979 derives has no admission path: when a registry
   is attached it is refused as `SignerBinding::Unbound`, and without one the
   dispatcher returns `SenderSignerMismatch` — the variant every dispatcher in
   the tree actually returns, because every dispatcher in the tree is
   registry-less today (RFC-0979 Q10). Without a registry the dispatcher admits
   a key whose own canonical DID equals `from_did`, which is the operational
   key signing as itself rather than for an identity.
4. Record retired epochs in the identity's DID document rather than as a
   floor, so a verifier can see which epoch signed. RFC-0985 §C8 defines the
   unit of `revoked_at` as an epoch index, so a signature by a since-revoked
   key is valid iff the method's published epoch is strictly less than
   `revoked_at`. The tree has no producer that populates the provenance, so the
   retained epoch is undecidable today and the receiver refuses a revoked
   method. The staleness-gate work reached the same conclusion for writer
   epochs, and the two should not diverge.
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
      epoch index; no producer populates the provenance yet, so the retained
      epoch is undecidable and refused.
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
