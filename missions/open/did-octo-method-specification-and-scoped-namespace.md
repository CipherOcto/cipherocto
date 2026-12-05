---
name: did-octo-method-specification-and-scoped-namespace
description: "The tree has no DID method specification: the accepted RFCs define a codec and a wire form, not create, read, update and deactivate with resolution rules. A second namespace lives inside DID syntax — scoped forms such as did:octo:peer and did:octo:subgroup — which are not key-derived, are refused where an identity is required, and are branched on by prefix in production governance code. The blast radius is now measured: a scoped DID can enter the TEXT DID columns but not the BLOB(32) ones, because those are guarded by a validated write path — the Stoolap fork accepts CHECK clauses and does not enforce them, so the constraint is documentation and not the protection. One CLI validator also states a canonical form that contradicts the accepted codec."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-05T00:00:00.000Z
  v: "1.2"
  depends_on:
    - RFC-0010
    - RFC-0872
    - RFC-0873
    - RFC-0855p-d
---

# Mission `did-octo-method-specification-and-scoped-namespace` v1.2

## Status

Open. The blast radius this mission previously named as unmeasured **is now
measured**, and the measurement changed the shape of the problem: the exposure
is not "scoped DIDs are used widely", it is "the tree stores DIDs two ways and
only one of them is structurally safe".

## The finding

### There is no method specification

RFC-0010 is a codec: it defines a byte form and a wire form and the translation
between them. RFC-0009 defines the wire-form string. Neither is a DID method
specification in the sense the DID Core specification requires — there are no
create, read, update and deactivate operations, no resolution rules, no
`versionId`, no `created` or `updated`, no `alsoKnownAs`.

The document type is closer than the method is. It carries service endpoints, a
bounded controller list with cycle detection, a multi-key verification method
set typed by algorithm, and capability delegation hashes. The gap is the method
around it, not the document inside it.

### A second namespace lives inside DID syntax

Scoped forms exist that are not key-derived and are not identity forms. The
enforcement point is `parse_identity_did`, which refuses them with an
unrecognized-shape diagnostic, and `canonical_voter_did` in
`crates/octo-governance/src/vote.rs`, which routes a voter DID through it. That
is the right shape: one boundary decides, and callers do not each invent a rule.

| Form                 | Refused where an identity is required      | Otherwise                                                  |
| -------------------- | ------------------------------------------ | ---------------------------------------------------------- |
| `did:octo:peer:`     | yes — a scoped DID is not an identity form | an attestation subject and a capability issuer             |
| `did:octo:subgroup:` | yes                                        | gated fail-closed in governance voting and attestation     |
| `did:octo:operator:` | not surveyed                               | a signer in CLI fixtures                                   |
| `did:octo:router:`   | not surveyed                               | accepted by a CLI validator                                |
| `did:octo:test:`     | not surveyed                               | used in vault cache-subscriber fixtures                    |
| `did:octo:attest:`   | not applicable                             | carries an attestation **kind reference**, not an identity |

### Three production sites branch on the scoped prefix

| Site                                      | Behaviour                                                            |
| ----------------------------------------- | -------------------------------------------------------------------- |
| `crates/octo-governance/src/vote.rs`      | a subgroup-prefixed voter fails closed until RFC-0855p-d is accepted |
| `crates/octo-governance/src/attest.rs`    | a subgroup-prefixed subject fails closed on the same condition       |
| `crates/octo-cli/src/commands/network.rs` | a coarse validator accepts any `did:` string with two or more colons |

The third is a **contradiction with the accepted codec**, not just a loose
check. Its comment stated that the canonical DID wire form is
`did:octo:<scope>:<id>` — but the canonical form is a multibase payload behind a
single `z` marker, with no scope segment. The validator consequently accepts
`did:octo:router:abc` and `did:octo:a` as valid DIDs. Its own comment said it
rejects obvious garbage only, so the intent was honest; the stated model was
wrong.

**The false model is corrected; the acceptance set is not.** The comment now
states the canonical form the codec actually defines and says plainly that
`did:octo:router:abc` and `did:octo:a` are not identity forms the gate vouches
for — the gate counts colons and nothing more, which is what "rejects obvious
garbage only" means. The test that pins those two accepts now says they are
recorded behaviour rather than endorsements.

Tightening the acceptance set to exactly the canonical form is **not** done
here, and deliberately: a scoped form is a second namespace whose fate is this
mission's scope item 2, and a CLI gate should not decide that question
independently. That is the remaining part of scope item 3.

## Blast radius, measured

The tree stores a DID in **two representations**, and they have opposite
exposure.

| Representation            | Columns                                                                                                       | Can hold a scoped DID?                |
| ------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------- |
| `BLOB(32)` + length CHECK | `ledger_chain_registry.operator_did`, `registrant_did`, `policy_registry.registered_by_did`, `revoked_by_did` | **no** — a scoped DID is not 32 bytes |
| `TEXT`                    | `holder_registry.holder_did`, `audience_did`, `revocation_events.revoked_by_did`, `vaults.owner_did`          | **yes** — an unconstrained string     |

The `BLOB(32)` columns are safe, but **not for the reason this mission
previously gave**, and the reason matters because scope item 4 tells future work
to converge on it.

The earlier text said they are "safe by construction: the `CHECK
(length(...) = 32)` constraint makes a scoped DID unrepresentable, so no boundary
check is needed". The Stoolap fork does not fire CHECK. Its own migration
records the fact:

```text
3. CHECK clauses are accepted-but-not-enforced at runtime
   (per v017/v019 substrate recon); the BLOB length invariants
   (`length(kind_uuid) = 16`, `length(registered_by_did) = 32`)
   are application-layer load-bearing via the registry's INSERT
   path (column-by-column writes, no fork-side CHECK firing).
```

`v019` says the same for the bridge table, and adds that a composite `PRIMARY
KEY` on BLOB columns is also accepted-but-not-enforced. So the CHECK is
documentation, and a `BLOB(32)` column that nothing validates can hold a blob of
any length — which is exactly what a scoped DID would be.

What actually keeps those columns safe is the Rust path on both sides: writes go
through typed values, and reads decode with an explicit length refusal, e.g.
`slash_store.rs` returning an error on `v.len() != 32`, and
`settlement_event_repo.rs` mapping a `try_into` failure to
`settlement_hash length != 32`. The columns are safe **because a boundary
validates**, not because a constraint does.

The correction is therefore to the conclusion, not the recommendation. The
`BLOB(32)` representation is still the right one — a fixed-width key cannot have
two spellings — but scope item 4 must ask for the application-layer length
validation at each write path, and must not treat the DDL as the enforcement. A
reviewer who writes the column and assumes the constraint protects them gets no
protection at all.

The `TEXT` columns are the exposure, and they differ in how bad it gets:

- **`holder_registry`** writes `holder_did` verbatim, with no canonicalization on
  the write path. It is not a key, so a scoped value cannot split a row. It does
  break revocation: the authority check compares through
  `identity_dids_equal_checked`, and a scoped DID makes that comparison
  impossible, so the revocation is **refused** with an authority error. That
  fails closed, which is the right direction.
- **`vaults`** is the serious one, and it has its own mission:
  `0960-vault-owner-did-is-a-primary-key-over-a-raw-string`.

### The attestation path records a scoped DID deliberately

`AttestationReceipt.subject_did` is recorded **exactly as supplied** when the
subject is not an identity form, and its doc comment states the reasoning: the
attestation boundary holds only the string, so it treats such a value as
unverified rather than guessing a canonical form for it. That is a defensible
choice for an attestation subject, and it is the one place where a scoped DID is
persisted on purpose. It should survive the namespace decision, whatever it is,
or be replaced by an explicitly non-DID subject type.

## Scope

1. Decide whether `did:octo` gets a real DID method specification — create,
   read, update, deactivate, resolution rules, and the document metadata the
   DID Core specification expects.
2. Decide the fate of the scoped namespace: promote each scope to a proper
   method, move the scoped forms out of DID syntax, or keep them and specify
   precisely what a scoped form is. This mission should choose one and say why.
3. Fix the CLI validator's stated model and its acceptance set. The stated model
   is corrected; the acceptance set is still owed, because tightening it to the
   canonical form only is the same decision as scope item 2.
4. Converge DID storage on the `BLOB(32)`-plus-CHECK discipline for any column
   that is a key or an index, and record which `TEXT` columns are deliberately
   opaque and why. Per §Blast radius, the CHECK is documentation: converging
   means an application-layer length validation at each write path, and the
   acceptance criteria should say so.
5. Keep or replace the attestation subject's deliberate verbatim recording.

## Acceptance criteria

- A method specification exists, or a recorded decision says why none is needed.
- The scoped namespace has one decided fate, and no call site decides
  independently whether a string is an identity.
- The CLI validator's comment matches the accepted codec, and its acceptance set
  matches the decision.
- Every DID column is classified as canonical-by-construction or
  deliberately-opaque, and no key or index is keyed by an opaque one. "By
  construction" means a validated write path, not a CHECK clause.
- The two fail-closed subgroup gates are either resolved by RFC-0855p-d reaching
  acceptance or retained with their condition still stated.

## Why this is filed rather than attempted

The namespace decision changes what a DID _is_ in this tree, and it is not
reversible by a refactor once producers and stored rows depend on it. The
measurement above narrows it considerably — the safe storage form already exists
and the deliberate verbatim case is a single receipt field — but the decision
itself is still a specification choice, not an implementation detail.
