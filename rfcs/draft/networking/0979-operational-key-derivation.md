---
title: "RFC-0979: Operational Key Derivation From a Root Identity Key"
status: Draft
version: 0.3.0
created: 2026-12-05
updated: 2026-12-05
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

Draft (2026-12-05), v0.3.0.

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
only to derive operational keys and to sign rotation linkage. Operational keys
sign envelopes, and are rotated. The DID, and the reputation anchored to it,
does not move when they rotate.

RFC-0853 specifies the rotation shape — signed successor linkage, a revocation
carrying the compromised key and its successor, retroactive validity for
signatures made before the revocation epoch — but for overlay identity, not for
a DID document's verification methods.

## Why this is a new RFC and not an amendment to RFC-0858

This was surveyed rather than assumed. RFC-0858 §4.1 carries the tree's
labelled-derivation family, and four properties put it at the wrong home for
this derivation.

| Criterion            | Finding                                                                                                                                                                       |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Scope fit            | RFC-0858's family is `ocrypt:onion:v2:*` and every row is an onion-routing purpose. An identity derivation is not one.                                                        |
| Wire freeze          | RFC-0858's wire format is frozen at `0x0105` and every revision from v1.4.4 onward is a rule change on that version byte, after ninety-eight adversarial review rounds.       |
| Exhaustiveness scope | RFC-0858's obligation, as corrected in its v1.12.0, is that every derivation **that carries a label** uses a label from **its** table. The obligation is per-RFC, not global. |
| Primitive reuse      | RFC-0853 §1.1 is the normative definition of the primitive and is already shared. A new RFC cites it rather than restating it, so no parallel construction is introduced.     |

The third row is the one that makes this safe: an identity derivation with its
own label does **not** violate RFC-0858's exhaustiveness obligation, because
that obligation governs RFC-0858's own derivations. A derivation smuggled into
RFC-0858's table under an `ocrypt:onion:v2:*` label would satisfy the letter of
the obligation while putting a non-onion purpose inside an onion family — the
kind of scope drift that a frozen, ninety-eight-round-reviewed document should
not absorb.

## Specification

### The primitive

This RFC uses the `HKDF-BLAKE3(salt, ikm, info, length)` construction defined
in RFC-0853 §1.1, byte for byte. It is **not** RFC 5869's HKDF, and an
implementation MUST NOT substitute an HMAC-based construction for it: the
substitution changes every derived value. The salt is truncated to 32 bytes and
zero-padded when shorter; the info string is used exactly as given.

### The family

One label, one purpose, one output length. The label is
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
- The output is 32 bytes: an Ed25519 seed. Exactly one expand block is consumed.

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
could then derive the operational key.

**R2 — the root key does not sign envelopes.** A root private key MUST NOT be
used to sign an envelope, a response, or any per-message or per-session
artifact. Its uses are limited to deriving operational keys and signing
rotation and revocation linkage. This is the requirement that keeps the root
cold, and it is a prohibition rather than a recommendation.

**R3 — epochs are monotonic and never repeat.** For a given identity and
purpose, `key_epoch` MUST be strictly increasing across rotations, and an
implementation MUST NOT reuse a retired epoch. A retired epoch is retained as a
record rather than discarded, so a verifier can decide whether a signature was
valid when it was made.

**R4 — the purpose tag is allocated, not free-form.** `purpose_tag` MUST be a
purpose from the allocated set below. A derivation MUST NOT be run with an
unallocated purpose, because two callers choosing different spellings for one
purpose would derive two different keys for one intent.

| Purpose tag     | Meaning                                               |
| --------------- | ----------------------------------------------------- |
| `envelope-sign` | signing node envelopes and responses                  |
| `key-agreement` | static key agreement where a long-lived key is needed |

The set is extended by an RFC amendment, not by a caller. This mirrors the
extension-over-enumeration discipline the tree applies elsewhere: the set is
small and allocated, and a new purpose is a specification change rather than a
local decision.

**R5 — one derivation, one implementation, and the primitive has its own
home.** The RFC-0853 §1.1 primitive MUST have exactly one implementation in the
tree, in the Layer A crate that hosts it, and this RFC's derivation MUST have
exactly one implementation, in the identity substrate. The two are separate
homes and neither is the other: the primitive is shared by every labelled
derivation in the tree, and a derivation that reaches it through a crate above
itself cannot exist, because the dependency arrow points the other way. A
byte-exact test vector MUST pin the derived key so that a second implementation
cannot silently disagree.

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
from any artifact an operational key produces. The construction's extract step
is BLAKE3's keyed mode, which is a pseudorandom function; this RFC does **not**
claim the RFC 5869 security argument, because RFC-0853 §1.1 states that
argument does not apply to this construction.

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

**Cold storage is an operational obligation.** This RFC specifies what the root
key may and may not do. It does not specify how it is stored, and an
implementation that keeps the root key in the same store as its operational
keys has satisfied this RFC and lost the benefit of it.

## Test Vectors

A byte-exact vector is required before this RFC leaves Draft. It MUST pin, for
a fixed root private key, a fixed `key_epoch` and a fixed `purpose_tag`, the
32-byte derived operational key. Two further vectors MUST pin that a different
`key_epoch` derives a different key, and that a different `purpose_tag` derives
a different key.

All three use `root_private_key = 0x42` repeated 32 times.

| Vector    | `key_epoch` | `purpose_tag`   | Derived operational key                                            |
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

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.3.0   | 2026-12-05 | **R5 names both homes.** v0.2.0 required "exactly one implementation in the tree, in the identity substrate", which read as one home for both the primitive and the derivation. The RFC-0853 §1.1 primitive is shared by every labelled derivation and therefore cannot live in the identity substrate, which sits above it; it is in the Layer A crate that hosts it, and `octo-ident` reaches it. R5 now names the two homes separately, states that a delegating function keeping its signature is not a second implementation, and forbids a second copy of the construction. |
| 0.2.0   | 2026-12-05 | **The purpose tag's encoding is pinned, and the vectors land.** v0.1.0 said `purpose_tag` is "the length-prefixed ASCII purpose, defined below" and then listed only the purposes, not the length encoding — so two implementations could each be correct and derive different keys. It is now `u8_be(len(purpose)) ‖ purpose`, with the info string's total length stated and a wider prefix forbidden. TV-0979-1 to TV-0979-3 are added, computed with an implementation independent of the tree's.                                                                             |
| 0.1.0   | 2026-12-05 | Initial draft. Specifies the `ocrypt:identity:v1:operational` derivation, the epoch and purpose binding, the root-key prohibition, and the reason this is not an RFC-0858 amendment.                                                                                                                                                                                                                                                                                                                                                                                              |
