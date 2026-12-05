---
name: 0979-operational-key-derivation
description: "A root key that outlives its derived operational keys needs a labelled derivation, and the tree has none. RFC-0858 carries the labelled-derivation family but is the wrong home: its family is onion-routing purposes, its wire is frozen after ninety-eight review rounds, and its exhaustiveness obligation is scoped to its own derivations. RFC-0979 specifies the derivation at its own home. This mission carries the implementation and the byte-exact test vector."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0979
    - RFC-0853
    - RFC-0010
    - mission:0010-verification-relationships-and-key-rotation
---

# Mission `0979-operational-key-derivation` v1.1

## Status

Open. This mission was filed as an RFC-0858 amendment and **restated** when the
survey showed RFC-0858 to be the wrong home. The derivation now has its own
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

| Criterion            | Finding                                                                                                                                                           |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Scope fit            | RFC-0858's family is `ocrypt:onion:v2:*` and every row is an onion-routing purpose. An identity derivation is not one.                                            |
| Wire freeze          | RFC-0858's wire is frozen at `0x0105`, and every revision from v1.4.4 onward is a rule change on that version byte, after ninety-eight adversarial review rounds. |
| Exhaustiveness scope | RFC-0858's obligation, as corrected in its v1.12.0, covers every derivation **that carries a label** using a label from **its** table. It is per-RFC, not global. |
| Primitive reuse      | RFC-0853 §1.1 is the normative primitive and is already shared, so a new RFC cites it rather than restating it — no parallel construction.                        |

The third row is what makes the new home safe rather than a loophole: an
identity derivation with its own label does not violate RFC-0858's obligation,
because that obligation governs RFC-0858's own derivations. A row smuggled into
the onion table under an `ocrypt:onion:v2:*` label would satisfy the letter of
the obligation while putting a non-onion purpose inside an onion family.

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
until something proves the operational key belongs to the identity — which is
RFC-0853's signed rotation chain, not a string comparison.

## What R2 actually needs

R2 was previously recorded as blocked on rollout order — every envelope in the
tree is root-signed, so refusing a root signer breaks all current traffic. That
framing was incomplete. The measured blocker is a missing mechanism.

| Question                                                                              | What the tree has                                                                                                                                                                        |
| ------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Is there a protocol type saying "identity X authorizes operational key K at epoch E"? | No. Nothing in `octo-protocol` or `octo-ident` carries it.                                                                                                                               |
| Is there a root-key rotation record?                                                  | Yes, and only locally: `octo-wallet`'s `IdentityRotationEvent` in the wallet index, for **root** rotation.                                                                               |
| Does the dispatcher have a source of such records?                                    | No. It holds a cache, a clock, a config and one signer algorithm — no registry, no resolver, no DID document.                                                                            |
| Is the shape specified?                                                               | Yes: RFC-0853 specifies signed successor linkage, a revocation carrying the compromised key and its successor, and retroactive validity for signatures made before the revocation epoch. |

So R2 is not one commit and not a flag. It needs a type that carries the
linkage, a decision about where that type travels, and a source for it at the
verifying node. The dispatcher currently refuses an operational key outright,
which is the correct behaviour while no linkage exists: the alternative is
accepting any key as any identity.

**The decision this needs** is where the linkage travels: carried in the
envelope alongside the authorization, or resolved from a DID document through a
registry the dispatcher is given. The first makes an envelope self-contained
and large; the second makes the verifying node depend on a resolver, which is
the same shape as the composition-root gap in mission
`the-staleness-gate-has-no-composition-root`. Neither is derivable from the
tree, and neither should be guessed, because the choice determines what a
verifier can check offline.

## Scope

1. Implement the `ocrypt:identity:v1:operational` derivation in the identity
   substrate, using the RFC-0853 §1.1 primitive byte for byte. One
   implementation, no second.
2. Add the byte-exact test vectors RFC-0979 requires: the derived key for a
   fixed root key, epoch and purpose; a different epoch deriving a different
   key; a different purpose deriving a different key.
3. Enforce the root-key prohibition where envelopes are signed. RFC-0979 makes
   it a requirement rather than a recommendation, so a root key presented as an
   envelope signer must be refused rather than accepted. **Measured:** the
   dispatcher now refuses an envelope whose `from_did` does not name the signing
   key (RFC-0976 Rule G5/G6, previously unimplemented — see below), and that
   check is what an operational key must pass through. R2 itself is not yet
   enforceable: refusing a root-signed envelope is a fleet-wide break, and a
   derived operational key is refused too until a linkage check proves it
   belongs to the identity.
4. Record retired epochs as a set rather than a floor, so a verifier can decide
   whether a signature was valid when it was made. The staleness-gate work
   already reached the same conclusion for writer epochs, and the two should
   not diverge.
5. Keep the DID stable. Deriving, rotating and retiring an operational key must
   not move the canonical hash, and a test must pin that.

## Acceptance criteria

- The derivation exists once, in the identity substrate, and matches RFC-0979's
  table.
- The three test vectors pass, and mutating the label, the epoch binding or the
  purpose binding turns at least one of them red.
- A root key presented as an envelope signer is refused.
- Retired epochs are retained as a set, and a signature made under a retired
  epoch is still evaluable.
- The DID does not move across a derivation, a rotation or a retirement, and a
  test pins that.

## Why this is filed rather than attempted

The derivation is specified; the code is not blocked on a decision any more.
What remains is implementation plus the vectors, and the vectors matter more
than they look: a derivation with no byte-exact vector is one that a second
implementation can disagree with silently, which is the failure RFC-0858's own
history records for its first revision.
