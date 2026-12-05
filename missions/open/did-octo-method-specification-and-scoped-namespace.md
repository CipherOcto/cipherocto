---
name: did-octo-method-specification-and-scoped-namespace
description: "The tree has no DID method specification: the accepted RFCs define a codec and a wire form, not create, read, update and deactivate with resolution rules. Meanwhile a second namespace lives inside DID syntax — scoped forms such as did:octo:peer and did:octo:subgroup — which are not key-derived, are refused where an identity is required, and are branched on by prefix in production governance code. Which DIDs are identities is therefore a per-call-site convention, and one CLI validator states a canonical form that contradicts the accepted codec."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0010
    - RFC-0872
    - RFC-0873
    - RFC-0855p-d
---

# Mission `did-octo-method-specification-and-scoped-namespace` v1.0

## Status

Open, and the least researched of the three identity missions. The survey
established where the scoped forms are refused and which production sites branch
on them; it did **not** establish how much production behaviour depends on those
forms being inside DID syntax. That gap is named here rather than papered over.

## The finding

### There is no method specification

RFC-0010 is a codec: it defines a byte form and a wire form and the translation
between them. RFC-0009 defines the wire-form string. Neither is a DID method
specification in the sense the DID Core specification requires — there are no
create, read, update and deactivate operations, no resolution rules, no
`versionId`, no `created` or `updated`, no `alsoKnownAs`.

The document type is closer than the method is. It carries service endpoints, a
bounded controller list with cycle detection, a multi-key verification method
set typed by algorithm, and capability delegation hashes — which is a
substantial part of the DID Core document shape. The gap is the method around it,
not the document inside it.

### A second namespace lives inside DID syntax

Scoped forms exist that are not key-derived and are not identity forms:

| Form                 | Refused where an identity is required                      | Otherwise                                              |
| -------------------- | ---------------------------------------------------------- | ------------------------------------------------------ |
| `did:octo:peer:`     | yes — a scoped DID is not an identity form                 | used as an attestation subject and a capability issuer |
| `did:octo:subgroup:` | yes                                                        | gated fail-closed in governance voting and attestation |
| `did:octo:operator:` | not surveyed                                               | used as a signer in CLI fixtures                       |
| `did:octo:router:`   | not surveyed                                               | accepted by a CLI validator                            |
| `did:octo:test:`     | not surveyed                                               | used in vault cache-subscriber fixtures                |
| `did:octo:attest:`   | not applicable — carries a kind reference, not an identity | appears as an attestation kind reference               |

The enforcement point is `parse_identity_did`, which refuses them with an
unrecognized-shape diagnostic, and `canonical_voter_did` in
`crates/octo-governance/src/vote.rs`, which routes a voter DID through it. That
is the right shape: one boundary decides, and callers do not each invent a rule.

### Three production sites branch on the scoped prefix

| Site                                      | Behaviour                                                            |
| ----------------------------------------- | -------------------------------------------------------------------- |
| `crates/octo-governance/src/vote.rs`      | a subgroup-prefixed voter fails closed until RFC-0855p-d is accepted |
| `crates/octo-governance/src/attest.rs`    | a subgroup-prefixed subject fails closed on the same condition       |
| `crates/octo-cli/src/commands/network.rs` | a coarse validator accepts any `did:` string with two or more colons |

The third is a **contradiction with the accepted codec**, not just a loose
check. Its comment states that the canonical DID wire form is
`did:octo:<scope>:<id>` — but the canonical form is a multibase payload behind a
single `z` marker, with no scope segment. The validator consequently accepts
`did:octo:router:abc` and `did:octo:a` as valid DIDs. Its own comment says it
rejects obvious garbage only, so the intent is honest; the stated model is wrong.

### Why it matters

If the scoped forms stay inside DID syntax, then "is this string an identity?"
has no syntactic answer. It is decided per call site, by convention, and the
convention is already written down in comments scattered across governance,
role, wallet and CLI code. That is the same class of defect the derived-identity
work was filed against: an identity that a boundary cannot verify from the value
it holds.

## Scope

1. Decide whether `did:octo` gets a real DID method specification — create,
   read, update, deactivate, resolution rules, and the document metadata the
   DID Core specification expects.
2. Decide the fate of the scoped namespace. The options are to promote each
   scope to a proper method, to move the scoped forms out of DID syntax
   entirely, or to keep them and specify precisely what a scoped form is. This
   mission should choose one and say why.
3. Fix the CLI validator's stated model and its acceptance set, whichever way
   the namespace decision goes.
4. Survey — before deciding — every production path that depends on a scoped
   form being DID-shaped, so the blast radius of moving them is measured rather
   than discovered.

## Acceptance criteria

- A method specification exists, or a recorded decision says why none is needed.
- The scoped namespace has one decided fate, and no call site decides
  independently whether a string is an identity.
- The CLI validator's comment matches the accepted codec, and its acceptance set
  matches the decision.
- The production paths that depend on scoped forms are enumerated with their
  blast radius, whether or not they are changed.
- The two fail-closed subgroup gates are either resolved by RFC-0855p-d reaching
  acceptance or retained with their condition still stated.

## Why this is filed rather than attempted

The namespace decision changes what a DID _is_ in this tree, and it is not
reversible by a refactor once producers and stored rows depend on it. The
survey also has a known gap: how many production paths depend on the scoped
forms being DID-shaped is unmeasured, and a decision taken without that
measurement would be a guess dressed as a design.
