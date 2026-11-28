# Adversarial review: RFC-0975 — the derived identity (round 1)

**Review date:** 2026-11-27
**Branch:** `next`
**Status:** **CLOSED for three lenses** — 65 findings across three landed lenses and
the parent pass: 5 CRITICAL, 19 HIGH, 27 MEDIUM, 14 LOW. The fourth lens — the
protocols and the migration — did not complete inside this round; its scope is partly
covered by the security lens and by the parent pass, and it is the first scope of round 2. The findings below are fixed in the RFC, fixed in part with the other half recorded
as an open item, or recorded with the disposition they earned.

**Scope.** This repository — the CipherOcto substrate on branch `next`, and the RFC
under review is `rfcs/draft/networking/0975-derived-identity-and-key-holder-proof.md`.
It was promoted to Accepted on 2026-11-28 and now lives at
`rfcs/accepted/networking/0975-derived-identity-and-key-holder-proof.md`; the substrate
half it later split into is RFC-0976.

> **Note, after the fact.** This RFC was later **split in two**, after the
> second-round review: the substrate half (the derived identity, the proof, the marker
> and the gate) is now **RFC-0976**, and this RFC is the protocol half. Every finding
> below stands; the rules, amendments, test vectors and phases it produced live in one
> document or the other. See the round-2 record's §8 for the map.

**Method.** Four independent read-only lenses, each with its own scope and no shared
context, plus a parent pass over the design choices themselves:

| lens                              | scope                                                                                                            | report                                                  |
| --------------------------------- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| the derivation primitive          | the identity type, the proof, the canonical body, the algorithm identifier, the key width                        | `docs/review/2026-11-27-rfc-0975-r1-primitive.md`       |
| the protocols and the migration   | the mint path, the paid-query path, the gate, the compatibility window, the exemptions                           | **did not complete in this round** — carried to round 2 |
| the RFC's conformance and process | BLUEPRINT's template, the amendment sets, the claims about RFC-0873, RFC-0874 and RFC-0862, the dependency graph | `docs/review/2026-11-27-rfc-0975-r1-process.md`         |
| the security and the coverage     | whether the split is actually closed, the proof's security property, the coverage of the gate, the transfers     | `docs/review/2026-11-27-rfc-0975-r1-security.md`        |

Every finding was checked against the RFC and the tree before a fix was written. **Two
lens findings were declined on the evidence**, and one was corrected in the lens's own
favour of the RFC; those are recorded in §5 rather than quietly dropped.

---

## 1. The four CRITICAL findings

### 1.1 The proof body was JSON, and the tree's canonicalization RFC forbids JSON for cryptographic proofs

**Finding.** The proof body was specified as `canonical_json({...})`. RFC-0126
§JSON Allowed Contexts is explicit: JSON serialization is **forbidden** in
cryptographic proofs — "use canonical binary" — and the substrate's canonicalizer for
signed bytes is RFC-0126 Part 3 (DCS), which `crates/octo-ident/src/signable_prefix.rs`
already calls by path, for exactly the reason the RFC does not give. `canonical_json`
was also **not a symbol in this tree**, so the RFC pinned an encoding by naming a
function that does not exist, and its example key order was not even sorted.

**Why it matters.** The signed bytes _are_ the security object. An encoding that the
tree's own canonicalization RFC forbids, and that no implementation provides, is not a
specification — two conforming implementations would produce two different byte strings
for one logical body, and the proof would verify in one and fail in the other.

**Fixed.** The body is now DCS: `dcs_serialize_struct` over the DCS primitives, with
the field indices in declaration order, the algorithm **in the signed bytes** (the
macaroon's own `holder_msg` does this, and mission `0009-e10` exists because not doing
so left the algorithm unauthenticated), and RFC-0126 added to the dependencies. A
byte-exact test vector (TV-0975-8) now pins the encoding rather than its properties.

### 1.2 The primitive proved consistency, not authenticity

**Finding.** `CanonicalIdentity::from_public_key` derives a valid DID from **any** 32
bytes — and public keys are public. An attacker who holds a victim's public key can
therefore construct an object the RFC calls "the identity" of a party who never
consented. Nothing in the type, in `B2 identity_from_request` (which took no proof at
all), or in Rule G1 prevented a boundary from writing a balance under a victim's
identity. The §Summary's claim that "there is no third state in which a boundary
stores an identity it cannot verify" was false as written: the RFC's "cannot verify"
meant "the DID contradicts the key", not "the presenter holds the key".

**Fixed.** The two notions are now separate types: `DerivedIdentity` (the DID is
consistent with the key) and `AuthenticatedIdentity` (the holder proved possession, in
one context). Only the second is what a boundary stores or acts on, Rule G1 makes the
proof a **precondition**, and `B2` returns the authenticated identity or an error.

### 1.3 The amendment set was stated three different ways, and excluded the RFC it amends

**Finding.** §Status said "No other RFC is amended" while the phases amended
**RFC-0957** — the mint request — which §Dependencies declared _Optional_. RFC-0874
set the house rule for itself when it amended RFC-0873: the amendment set is stated in
§Status, in §Compatibility **and** in §Version History, and every amendment carries its
replacement text. RFC-0975 stated it once, in three inconsistent forms, with no
replacement text for any of them.

**Fixed.** The amendment set is now a single table in §Status, with the replacement text
for each of the nine amendments, and it is restated consistently in §Compatibility and
§Version History. RFC-0957 is a **required** dependency, and RFC-0874 is explicitly
**not** amended — it governs how forms are read, and this document changes what a
boundary is given.

### 1.4 A rule was changed without being in the amendment set

**Finding.** B5 — the migration of an unverifiable identity — replaces RFC-0873
§Data Migration Mechanism item 5 ("abort the whole migration on any row it cannot
canonicalize") with mark-and-continue. That is a **rule change to an accepted RFC**,
and §Lifecycle said the mechanism "is governed by RFC-0873 §Data Migration Mechanism,
which this document does not change". The mechanism was not in the amendment set, so
the RFC changed a rule it never declared changing.

**Fixed.** The mechanism's item 5 is now in the amendment table with its replacement
text, and §Lifecycle no longer says the mechanism is unchanged.

### 1.5 The compatibility window was built on a false claim about the current behaviour

**Finding.** §Compatibility said the ledger "keeps RFC-0862's current behaviour of
marking what it cannot derive instead of refusing it". RFC-0862 v2.0.13 made the ledger
**refuse** a holder DID the vocabulary does not read, and v2.0.14 made the migration
**abort as a whole** on a row it cannot canonicalize. There is no marking anywhere in
the current tree. The paid-query upgrade window rested on a premise that is false about
the Accepted RFC it has to interoperate with.

**Fixed.** The paragraph now states the true current behaviour and inverts the window:
for the duration of the window the ledger writes the holder it is given and **marks**
what it cannot derive, because refusing a holder the old payload path still produces
would strand a prepaid balance mid-rollout. The dual-write risk the window creates is
named rather than waved — RFC-0873 Rule F9 forbids it, the window is one release, and
the removal is a scheduled change carried as an acceptance criterion by the phases that
open it.

## 2. The HIGH findings

| finding                                                                       | what it was                                                                                                                                                                  | disposition                                                                                                                                                                                                                                                                                                   |
| ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the proof's API took a caller-supplied body (P3)                              | `verify_proof(&self, body, proof)` let the caller choose the bytes it verified, so a proof could be checked against an unrelated message                                     | **fixed** — `authenticate(purpose, context, proof)` recomputes the body internally                                                                                                                                                                                                                            |
| the algorithm identifier was a parallel abstraction (P7, P8)                  | `SignatureAlgorithmId` + a new registry duplicated `octo_ident::AlgorithmId` and the registry RFC-0009 already defines, and the RFC cited RFC-0965 — the caveat DSL — for it | **fixed** — the substrate's existing typed discriminator and registry are used; RFC-0009 is declared a dependency                                                                                                                                                                                             |
| Rule G3 regressed the substrate's other algorithms (P10, D8)                  | "32 bytes, or no identity", read literally, would strip an identity from a holder whose key is a STARK-Schnorr key                                                           | **fixed in part** — Rule G3 is scoped to the DID derivation and says an algorithm with another key width is not a holder identity; the lens's claim that it would strip stark-schnorr holders was **overstated** (the STARK-Schnorr key is a prover key and never a holder identity), and the RFC now says so |
| the tree's own signer trait still fabricates an identity (P9)                 | `CapabilitySigner::did()` returns the retired hex form for a key that is not 32 bytes, so retiring §A1.1 without amending the trait leaves the fabrication reachable         | **fixed** — the trait is amended with §A1.1: `did()` returns `Option<WireDid>`, and "no identity" is a state the type can express                                                                                                                                                                             |
| the RFC's problem statement was false about the tree (P16)                    | "no protocol carries the holder's key" — the capability token carries a `holder_pub`                                                                                         | **fixed** — the sentence now says the holder's key does not reach the boundary that needs it, and names the token's field and why it does not help                                                                                                                                                            |
| the echo's disagreement test was a string comparison (S1)                     | a holder whose capability was minted under the signature spelling was refused as "disagreeing" with its own canonical DID                                                    | **fixed** — the test is by key: the canonical form and the signature form are both accepted, and anything else is refused                                                                                                                                                                                     |
| the capability token's holder field is copied verbatim and is not signed (S3) | `CapabilityToken::mint` copies the caller's `holder_did`, and the holder's signature covers the algorithm, the root id and the caveats — not the holder field                | **fixed** — the obligations table now says the issuer derives the field from the request's key and binds it in the caveat chain, and says why the holder's signature does not need to                                                                                                                         |
| the ZK public inputs were missing from the obligations (S4)                   | `PublicInputs.holder_did` is an asserted identity **hashed into the signed message root**; two spellings make two roots and two proofs over one capability                   | **fixed** — the ZK path is in the obligations table, and the gate's suffix list gained `Inputs`, which is what finds it                                                                                                                                                                                       |
| the ledger's write API still takes a string (S2)                              | the phases change the protocols but not the storage boundary, so any other writer can still file either spelling                                                             | **fixed** — the obligations table says the write API takes an authenticated identity                                                                                                                                                                                                                          |
| the peer-verification transfer named a mechanism that does not exist (S4)     | the transfer said "the transport's own handshake"; the cable handshake is a link-level WhatsApp P-256 exchange and says nothing about the peer's identity                    | **fixed** — the transfer names the mechanism that does the work: the envelope's signature-form signer field carries the peer's key, so the peer's identity is verifiable where the envelope is verified                                                                                                       |
| the market transfer does not hold for the buyer (S4)                          | the settling party presents a capability; the buyer presents none at settlement                                                                                              | **fixed** — the counterparties are named subjects, and a counterparty's identity is established where that counterparty acts                                                                                                                                                                                  |
| the RFC-0008 execution-class mapping did not use the classes (D10)            | the table said "deterministic" in the class column                                                                                                                           | **fixed** — the operations are Class A and the gate Class B, with the reason                                                                                                                                                                                                                                  |
| the exemption list's reasons were not checked against the code (S5)           | the resolver's registration was exempted on the strength of "the receiver derives and compares" — the _handler_ does neither                                                 | **corrected** — the lens was **partly right**: the handler does not re-derive, but the registry's write path enforces RFC-0873 Rule F7's A5 check (`hash_key_pair_is_consistent`), so a DID that contradicts the key beside it is refused with `HashMismatch`. The exemption's reason now says exactly that   |

## 3. The parent's own findings

Four findings the lenses did not raise, all confirmed against the tree and fixed:

- **The wallet's `Did(String)` wrapper.** The tree carried `octo_wallet::identity_record::Did(pub String)` — a string with no derivation invariant, used in ten files. Rule G2's "the handle is the only identity type" was false on day one, and the RFC did not mention it. Rule G2 now retires it, and the audit records the residual.
- **The proof body had no epoch.** The Adversarial Review table claimed "the context carries the authority's own epoch or capability id", but the body specification bound `context` as an opaque value and no epoch field existed. The body now carries the authority's epoch as a field, the context type's doc makes it a **MUST**, and a proof made under a superseded authority does not verify.
- **The gate classified an input type by its name.** The suffix heuristic is a proxy for role, and it is accurate today by accident — a record named `MintRequest` would be flagged, a request named `HolderBinding` would not. The audit now records this as an accepted risk with a closure deadline, and the mitigation is an annotation-based default in the primitive phase.
- **The RFC named six phases as missions.** A mission is created when its RFC is Accepted, and this RFC is Draft, so the phases were named as phases. (This was corrected in the previous commit.)

## 4. The design choices: the pros and the cons

The lenses were asked to argue the design rather than only to find defects. This is
the parent's synthesis; the per-lens arguments are in the reports.

### Derive-don't-assert (the key travels)

**Pros.** It makes the unverifiable state _unrepresentable_ at every boundary that
verifies, rather than merely discouraged; it turns the identity check from a guess
into a proof, because the derived DID is canonical by construction; the key is not new
— it is the same key the holder already signs with, so the protocol change is one
field rather than a new credential; and it kills the class rather than the instance.

**Cons.** The protocol change is a breaking wire change in three RFCs, which is exactly
the kind of change RFC-0873's family has been avoiding through migrations. A boundary
that must derive now needs the key, which means the key travels — a privacy change,
in that a request that carried a pseudonymous DID now carries a key. A holder whose
signer cannot sign an arbitrary body (a hardware-backed signer restricted to a message
format, for instance) needs a second path. And the derivation moves to every request
boundary: one hash each, which is free, but it is not free in _review_ — every
boundary that stores an identity now has a key-handling path it did not have.

**Verdict.** The right trade-off. The alternative — keep asserting, and accept the
residual — accepts a balance split, which is money, and the residual is not
detectable at the boundary that matters.

### The handle as the only identity type

**Pros.** A DID that contradicts its key is unrepresentable; the type documents the
invariant; it forces the call sites to hold a key.

**Cons.** The tree already carries `WireDid` and `Did(String)`, so this adds a third
identity-ish type unless the other two are retired — a new type is a new spelling in
costume. The fix is in Rule G2 (retire `Did(String)`) and in the artifact phase, and
it is not free.

**Verdict.** The right trade-off, provided the retirement is explicit. The RFC now
says so.

### "32 bytes, or no identity"

**Pros.** No fabricated identity; the fallback hack disappears; the type is honest
about what an identity is.

**Cons.** A holder on another curve has _no_ identity, and therefore cannot act in any
identity-bearing protocol. The `CapabilitySigner::did()` contract change is the most
expensive part of the migration, and every consumer of `signer.did()` must handle a
signer with no identity.

**Verdict.** The right trade-off, with the cost named. The alternative — a DID for a
key of any width — is the fabrication that produced the defect.

### The proof binding purpose, context and epoch, with no timestamp

**Pros.** A proof is neither transferable nor replayable; no clock is involved, so no
verifier's decision depends on the time source, and there is no expiry race; the
epoch gives expiry without a clock.

**Cons.** The context must be specified per protocol or the binding is vacuous, and
the epoch is only as good as the authority's own epoch discipline. A proof has no
independent expiry: it lives exactly as long as its context.

**Verdict.** The right trade-off, with the context's obligation now a MUST rather
than an assumption.

### Mark-and-keep rather than quarantine (Rule G7)

**Pros.** A balance is never destroyed by a doubt; a row a presentation can still
reach stays reachable; the operator sees the set with the balance it holds.

**Cons.** A marked row that is still spendable is a residual — the RFC must say
whether a marked row may be drained, and it now does not, which is a gap this round
leaves open. "Excluded from verified aggregates" is only as good as the aggregates
that exist.

**Verdict.** The right trade-off against quarantine, which would strand a reachable
balance. The drain question is recorded as an open item.

### The gate as the enforcement (Rule G8)

**Pros.** It converts a convention into a build failure; the baseline shrinks as the
migrations land, so the inventory is visible and finite; the exemption list is
reviewed, and an exemption without a reviewer is a finding.

**Cons.** The gate classifies by **name**, so it misses by naming — a request with an
unconventional name escapes, and a record with a conventional name is flagged. The
scope is `crates/*/src/**`, so `octo-sync/` and the binaries under `crates/*/src/bin/`
are outside it. The baseline mechanism is a second thing to maintain, and a baseline
that is never shrunk turns into a permanent amnesty.

**Verdict.** The right mechanism, with the heuristic acknowledged as an accepted risk
and a stronger default (an explicit annotation on every DID field) named as the
closure.

### Closing FW-1 (the wire-format tag) as not needed

**Pros.** It avoids a second canonical spelling, which is the hazard RFC-0873 exists
to close, and it avoids a tree-wide data migration of every stored DID.

**Cons.** It leaves the byte-level ambiguity in place for any boundary that holds only
a string — and such a boundary still cannot classify, it can only decline to record.
The closure is therefore conditional: it holds while every boundary that must classify
holds a key.

**Verdict.** The right trade-off, and the closure is now stated as conditional rather
than absolute, with the condition named in §Future Work.

## 5. What was declined, and what was corrected against the lens

- **"Rule G3 silently strips stark-schnorr holders of any identity"** (P10) — the
  claim is **overstated**. The STARK-Schnorr key is a prover key; it is never a holder
  identity and it does not implement the signer trait. The underlying concern is real
  — the rule needed scoping, and RFC-0009 needed declaring — and both are fixed, but
  the lens's specific claim is not in the RFC.
- **"The identity resolver's registration does not check the DID against the key"**
  (S5) — **partly wrong**. The handler does not re-derive and does not call the
  coordinator's re-validation, but the registry's write path performs RFC-0873 Rule
  F7's A5 check and refuses a mismatch with `HashMismatch`. The exemption's reason
  overstated _where_ the check happens; it now says exactly where.
- **"The RFC describes a tree that is not this tree"** (P16) — confirmed, and fixed.
  The claim was true about the holder's key and false about the gate's exemption list,
  which the lens counted as one entry when the shipped file holds five. The list is
  now named in the RFC's own §Data Structures, with its format.

## 6. What is still open

- **The mint protocol's holder key** — the open item RFC-0975 was written for. It is
  now specified, but the wire change lands in the phases, not in this commit.
- **The two baselined sites and the two the gate found this round.** The issuer node's
  issue request and the wallet node's mint request carry an asserted `holder_did`; the
  ZK public inputs carry one that is hashed into a signed message root. The gate's
  baseline now names all four.
- **A marked row's drain.** Rule G7 says a marked row is kept and excluded from
  verified aggregates, and does not say whether a presentation naming the stored
  spelling may still drain it. The answer is deliberately not given in this round: it
  is a policy decision about prepaid balances, and it belongs with the artifact phase
  that owns the ledger.
- **The gate's name heuristic and its scope** — recorded as an accepted risk with a
  closure deadline (an annotation-based default), not as a closure.
- **The RFC is Draft.** Nothing in it is implemented; the six phases become claimable
  missions when it is Accepted.

## 7. Verification

- The eight doc linters are green, including the new asserted-identity gate.
- The proof body is specified in DCS and the RFC pins a byte-exact vector for it.
- `cargo test --workspace` and clippy are unchanged by this round: it touched no Rust
  code, only the RFC, the gate's suffix list, the gate's baseline, and this record.
