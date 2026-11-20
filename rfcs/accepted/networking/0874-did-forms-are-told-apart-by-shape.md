# RFC-0874 (Networking): The DID Forms Are Told Apart by Shape

> **Status:** Accepted (2026-11-19) — promoted from Draft after three adversarial review rounds (36 findings: 2 CRITICAL, 7 HIGH, 19 MEDIUM, 8 LOW; all closed — the per-finding closure table is in §Adversarial Review). Revision 1.3. Review artifacts under `docs/reviews/`.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process.

## Status

Accepted (2026-11-19), v1.3. **Amends RFC-0873 §A2 (all four branches), §A2's note,
Rule F3, Rule F4 and §A3.** No other RFC is amended by this document; where this document and
RFC-0873 differ, this document governs the **discrimination** of the DID forms and
RFC-0873 governs everything else about them.

**Why Rule F3 is in the amendment set.** Rule F3 is amended so that the vocabulary layer's
obligation is only to _read_ the form correctly, and the post-migration refusal of a retired
form belongs to the **artifact owner** — the component that knows the migration state of the
artifact the DID arrived through. Revision 1.1 amended Rule F3 in the body but omitted it from
this list; revision 1.2 states the same five-item set here, in §Compatibility and in §Version
History.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

RFC-0873 §A2 tells the retired base32 spelling (`did:octo:b` + 52 base32 characters) apart
from the legacy hex spellings by their **prefix**, and it does so **before** the branch that
can canonicalize a legacy hex DID. A legacy hex DID whose first hex digit is `b` begins
`did:octo:b` — the same prefix — so **one legacy identity in sixteen cannot be read by the
parser whose job is to read it**. This RFC specifies the discrimination **by shape**: a
payload of 64 hex characters is the legacy hex form whatever its first digit; only a
payload that is not 64 hex characters may be treated as the base32 form. It separates the
three questions the accepted RFC currently runs together — _can this DID be read_ (the
vocabulary layer), _is this the same identity_ (a fallible comparison, §A3 amended), and
_may this boundary still accept the retired form_ (Rule F3, the artifact owner's
decision) — and it requires the regression test that pins all 256 values of the key's
first byte.

## Dependencies

**Requires:**

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration
- RFC-0010 (Process): Canonical OctoID Identifier Codec

**Optional:**

- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — the envelope
  fields that carry the signature form, which this document does not change
- RFC-0968 (Economics): the reputation anchoring spec — the one subsystem whose subject
  DID **is specified** as the base32 spelling, which the current implementation does not
  emit (see §Implicit Assumptions Audit A4)

> Dependency validation: the graph is acyclic (RFC-0010 ← RFC-0873 ← RFC-0874). No 2-cycle
> sibling is declared, so the §Dependency Validation Rules' 2-cycle atomic-promotion gate
> does not apply.

## Design Goals

| Goal | Target  | Metric                                                                                                                                                                                                                                                                                      |
| ---- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | 256/256 | legacy hex DIDs **readable** by the identity vocabulary, for every value of the key's first byte                                                                                                                                                                                            |
| G2   | 0       | legacy hex DIDs accepted at a boundary whose artifact has been migrated — the vocabulary's own metric is "every legacy hex DID is readable" (G1); the boundary's metric is "no migrated artifact accepts the retired form", and it is discharged per artifact (Rule F3, amended; FW-0874-3) |
| G3   | 0       | identity comparisons that answer "different identities" for two spellings of the **same key** — excluding the signature-form/canonical-form pair, which RFC-0873 Rule F8 defines as never equal, and which the tree's own test pins (`crates/octo-ident/src/did_forms.rs:243`)              |
| G4   | 1       | a diagnostic that distinguishes a **retired form** from a malformed string — `DidError::LegacyFormExpired` against `DidError::UnrecognizedShape`                                                                                                                                            |
| G5   | 0       | new mandatory dependencies for the substrate's crates                                                                                                                                                                                                                                       |

G2 is a **boundary** metric, not a vocabulary metric: the vocabulary layer has no notion of
an artifact's migration state, so a vocabulary-scoped version of G2 would be satisfied by
the amendment itself and could not fail. The boundary-level vector is TV-0874-10.

## Motivation

RFC-0873 §A2 is:

```text
parse_identity_did(did):
    if did starts with "did:octo:b":
        return Err(UnrecognizedShape)   # the legacy base32 form is not an identity form
    if CanonicalCodec::parse(did, allow_legacy_bare = false) succeeds:
        return that wire form
    if key = legacy_hex_did_to_key(did):
        return canonical_did_from_key(key)
    return Err(UnrecognizedShape)
```

The prefix check runs **before** the hex branch, and the hex branch is the only one that
can canonicalize a legacy hex DID. The legacy **unmarked** hex spelling is
`did:octo:` + 64 hex characters; when its first hex digit is `b` the string begins
`did:octo:b`. The marked spelling (`did:octo:0x` + hex) is unaffected. The implementation
follows the RFC exactly (`crates/octo-ident/src/did_forms.rs:133-135`), so this is a defect
in the **specification**, not only in the code that implements it.

**What it costs, measured against the tree.**

1. **One identity in sixteen cannot be read.** The affected identity is refused with
   `DidError::UnrecognizedShape` — a refusal that reads as a malformed DID for a DID that
   is well formed, and that depends on the _key_, so it looks random: one test in sixteen
   fails for no visible reason.
2. **Two substrate paths refuse that identity outright.** The governance vote path
   canonicalizes the voter's DID before anything else
   (`crates/octo-governance/src/vote.rs:377`, `canonical_voter_did` → `:482`), so the vote
   is refused with `GovernanceError::InvalidArgument`. The role-selection path does the
   same (`crates/octo-role/src/select.rs:131`, `canonical_operator_did` → `:319`), refusing
   with `RoleError::SigningFailed`. **Both refusals are loud.** An earlier statement of
   this defect described the failure as silent; that was true of `identity_dids_equal` as
   a function and is corrected here — at these two call sites the canonicalization comes
   first and fails loudly, so the effect is an **availability** defect for one identity in
   sixteen, not an authorization bypass. §Security Considerations states what is and is
   not at stake.
3. **The comparison API cannot tell "different" from "unreadable".**
   `identity_dids_equal` (`crates/octo-ident/src/did_forms.rs:162-167`) returns `false` for
   any parse failure, while RFC-0873 §A3 specifies the comparison as **fallible**
   (`ca = parse_identity_did(a)?; cb = parse_identity_did(b)?`). The code and the accepted
   algorithm disagree, and the disagreement is invisible to a caller.

**Why the shape test is the right discriminator.** The two forms differ in **length** and
**alphabet**, and both are already known to the substrate: the legacy hex payload is
exactly 64 hex characters, and `legacy_hex_did_to_key`
(`crates/octo-ident/src/did_forms.rs`) checks the length and decodes the hex. The base32
payload is 52 characters of a different alphabet. A canonical or signature-form DID is a
`did:octo:z` string whose payload is 42–44 base58 characters — never 64 — so the two
tests cannot both fire.

**Why this is not a question of whether the legacy hex forms should exist.** RFC-0873
retires them; this document does not revive them, and does not change which form is the
identity form. It fixes the _reader_ so that the tree can read the spellings its own
migration has not yet removed. The vault still keys its records by the legacy form until
mission `0873c` migrates it (F-0874-10).

**The three questions the accepted RFC runs together.** §A2 (readability), §A3
(comparison) and Rule F3 (whether a retired form may still be _accepted_ at this
boundary) are three different decisions, and one prefix check was answering all three at
once. This document separates them: the vocabulary layer answers "can this be read",
the comparison answers "is this the same identity" and may **fail**, and the artifact
owner answers "may I still accept the retired form" — a question the vocabulary layer
cannot answer, because it does not know which artifact a DID arrived through.

## Roles and Authorities

This RFC defines no authority and grants none. It names the actors that the boundary
crosses, and the decision each owns.

**1. Roles** — every distinct class of actor:

| Role                    | Stable identifier                                                                                          | Base capabilities                                                     | Who can assume it                                     | Who can revoke it                      |
| ----------------------- | ---------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- | ----------------------------------------------------- | -------------------------------------- |
| The identity vocabulary | `octo_ident::did_forms`                                                                                    | read a DID into a canonical form; refuse what it cannot read          | the crate's own build                                 | a substrate release (Layer A/B change) |
| The comparison caller   | any crate holding two identity DIDs                                                                        | ask "are these the same identity"                                     | any                                                   | n/a                                    |
| The artifact owner      | the component that stored or received the DID (the vault, the ledger, the vote ledger, the agent registry) | decide whether a retired form is still acceptable **at its boundary** | the component's own configuration and migration state | the migration that closes the artifact |
| The migrator            | the mission that rewrites a stored DID to its canonical form                                               | rewrite a stored DID without changing its meaning                     | the per-artifact migration mission                    | n/a                                    |
| The key holder          | the holder of the key an identity names                                                                    | name the identity, in the canonical form                              | anyone holding the key                                | key rotation                           |

**2. Authorities** — every action that requires authorization:

| Action                                     | Who grants                               | Scope                         | Expiry                                | Audit trail                   |
| ------------------------------------------ | ---------------------------------------- | ----------------------------- | ------------------------------------- | ----------------------------- |
| Accepting a legacy hex input at a boundary | the artifact owner (its migration state) | that artifact's boundary only | until that artifact's migration ships | the boundary's own diagnostic |
| Refusing a retired form                    | the vocabulary layer                     | universal                     | none                                  | the diagnostic names the form |
| Rewriting a stored DID                     | the per-artifact migration               | that artifact's store         | permanent                             | the migration's own record    |

**3. Role transitions** — every state change a role can undergo:

| Transition                                                                | Trigger                | Deterministic? | Side effects                                  | Signing requirement  |
| ------------------------------------------------------------------------- | ---------------------- | -------------- | --------------------------------------------- | -------------------- |
| artifact: unmigrated → migrated                                           | the migration ships    | yes            | the boundary stops accepting the retired form | none (a code change) |
| a DID: stored → canonical                                                 | the migration reads it | yes            | none                                          | none                 |
| an identity: named by a legacy spelling → named by the canonical spelling | the same migration     | yes            | none                                          | none                 |

**4. Out-of-scope roles** — actors this document explicitly does not address: the
**peer table** (an operator's claim about a peer's endpoint — this document says nothing
about whether a peer is who it claims to be), and the **reputation subsystem**'s own DID
convention (RFC-0968 §2, whose subject DID is _specified_ as the base32 spelling — see
§Implicit Assumptions Audit A4). Both transfers are named assumptions in that audit (A4
and A9), as BLUEPRINT §Roles and Authorities requires.

### Role/Authority Coverage Table

| Role                | Identifier                      | Authority Scope                                           | Lifecycle                                                                            | Source/Ref                         |
| ------------------- | ------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------------ | ---------------------------------- |
| Identity vocabulary | `octo_ident::did_forms`         | none (read-only, pure)                                    | stateless — validation function with no persistent state                             | RFC-0873 §A2, this RFC §A2         |
| Comparison caller   | any crate holding identity DIDs | none                                                      | stateless                                                                            | RFC-0873 Rule F4, this RFC §A3     |
| Artifact owner      | per-artifact component          | accept or refuse a retired form, at its own boundary only | the artifact's migration state (unmigrated → migrated) — see §Lifecycle Requirements | RFC-0873 Rule F3, this RFC §A2     |
| Migrator            | per-artifact mission            | rewrite stored DIDs, preserving identity                  | stateless (a one-shot migration)                                                     | RFC-0873 §Data Migration Mechanism |
| Key holder          | the holder of the key           | name the identity                                         | stateless                                                                            | RFC-0873 Rule F5                   |

## Specification

### System Architecture

```mermaid
graph LR
    RAW["a DID string<br/>(one of the forms)"] --> SHAPE{"shape test:<br/>64 hex chars?"}
    SHAPE -->|yes| KEY["decode the key<br/>(legacy_hex_did_to_key)"]
    KEY --> MINT["canonical_did_from_key"]
    MINT --> CANON["canonical wire form"]
    SHAPE -->|no| Z{"did:octo:z ?"}
    Z -->|yes| WIRE["wire_to_raw<br/>(canonical or signature form)"]
    Z -->|no| B32{"did:octo:b +<br/>52 base32 chars?"}
    B32 -->|yes| RETIRED["Err(LegacyFormExpired)<br/>the retired base32 spelling"]
    B32 -->|no| GARBAGE["Err(UnrecognizedShape)<br/>not a recognized form"]
```

The order is the whole change: the **shape** test for the legacy hex form comes first,
and the base32 refusal is a shape test of its own, with **its own diagnostic** — the
crate's existing retired-form variant — so a caller can tell a retired form from a typo.

### Data Structures

No new type is introduced, and no existing signature changes. The vocabulary API gains
**one** function; the comparison gains a fallible sibling; and `DidError` gains **no**
variant — the crate already carries a retired-form variant, and this document uses it
(§Error Handling).

```rust
/// Read an identity DID, by shape.
///
/// Accepts the canonical form unchanged; accepts the signature form unchanged
/// (it cannot be distinguished from the canonical form — RFC-0873 Rule F8);
/// canonicalizes either legacy hex form by decoding the key it embeds and
/// re-minting it; refuses the retired base32 form with
/// [`DidError::LegacyFormExpired`]; refuses anything else with
/// [`DidError::UnrecognizedShape`].
///
/// Whether a legacy hex form may still be *accepted* at a given boundary is
/// RFC-0873 Rule F3's question, and it belongs to the artifact owner: this
/// function answers "can this be read", not "may this be accepted here".
pub fn parse_identity_did(did: &str) -> Result<WireDid, DidError>;

/// Whether two identity DIDs name the same key.
///
/// The fallible comparison: `Ok(false)` means "readable, and different";
/// `Err` means "at least one of them could not be read". The distinction is
/// the point — RFC-0873 §A3 (amended).
pub fn identity_dids_equal_checked(a: &str, b: &str) -> Result<bool, DidError>;

/// Whether two identity DIDs name the same key.
///
/// The infallible form: an unreadable DID compares as "not the same identity".
/// Prefer [`identity_dids_equal_checked`] where the distinction matters.
pub fn identity_dids_equal(a: &str, b: &str) -> bool;
```

`identity_dids_equal_checked` is the function that delivers the distinction the
motivation asks for; `identity_dids_equal` remains as the convenient, infallible form and
is defined in terms of it. **Neither replaces the other**, and the infallible form is
explicitly documented as dropping the error.

### Algorithms

#### A2 (amended) — read an identity DID

```text
parse_identity_did(did):
    # 1. The legacy hex form, by shape. A payload of 64 hex characters is
    #    the legacy hex form whatever its first digit is — including "b".
    if key = legacy_hex_did_to_key(did):        # shape: prefix + 64 hex chars
        return canonical_did_from_key(key)
    # 2. The canonical and signature forms. Restated from RFC-0873's second
    #    branch to match the implemented path: `wire_to_raw` accepts the full
    #    42-44 character range, where the codec's own `parse` requires 43-44
    #    and rejects the ~1-in-256 canonical DID whose payload is 42
    #    characters (RFC-0873 §Version History 1.3, FW-5).
    if did starts with "did:octo:z":
        return wire_to_raw(did)                 # 42-44 base58 chars -> 32 bytes
    # 3. The retired base32 form, by shape: "did:octo:b" plus 52 characters of
    #    RFC 4648 §6 lowercase, no-padding base32 (the encoding of a 32-byte
    #    value), total length 62, whose FINAL character is "a" or "q".
    if did starts with "did:octo:b"
       and len(did) == 62
       and suffix is 52 chars of the base32-lowercase-no-padding alphabet
       and suffix[51] in {"a", "q"}:
        return Err(LegacyFormExpired)
    # 4. Anything else.
    return Err(UnrecognizedShape)
```

**The second branch is restated, not changed.** RFC-0873's §A2 says
`CanonicalCodec::parse(did, allow_legacy_bare = false)`; the implemented path is the
`did:octo:z` prefix with `wire_to_raw`, which accepts the 42-character canonical DIDs the
codec's own `parse` rejects. The two differ only in that range, and the implemented
behaviour is the one RFC-0873 documents as its intent (FW-5). This document discloses the
restatement rather than folding it in silently.

**The amended second branch is a superset of RFC-0873's, and the superset is exactly the
42-character payload.** `CanonicalCodec::parse(did, false)` accepts a `did:octo:z` string
whose payload is 43–44 characters and rejects the bare legacy form with
`DidError::LegacyFormExpired` (`crates/octo-ident/src/lib.rs:397-433`); `wire_to_raw`
accepts any `did:octo:z` payload of up to 64 characters that decodes to exactly 32 bytes
(`crates/octo-ident/src/lib.rs:324-352`). The two therefore agree on every `did:octo:z`
input RFC-0873's branch accepted, and the amended branch accepts **more**: the
42-character payload. A 42-character `did:octo:z` payload is accepted and returned
**unchanged**; it is byte-indistinguishable from a canonical DID (Rule F8), and a boundary
that cannot distinguish the two MUST NOT record it as an identity. Everything the amended
branch stops accepting is stated in §Error Handling: a `did:octo:z` string whose payload
does not decode to 32 bytes.

**The third branch's terminal-character rule.** 52 base32 characters carry 260 bits, and a
32-byte value is 256 bits, so the **final character carries ONE significant bit** and four
padding bits: in the RFC 4648 §6 lowercase, no-padding alphabet its index is therefore `0`
(`a`) or `16` (`q`), and no other character can end a valid encoding of a 32-byte value.
The branch therefore tests the final character explicitly. A length-and-alphabet test
alone would over-accept, and so would a _decode_ test: the tree's decoder
(`base32_lc_nopad_decode`, `crates/octo-ident/src/lib.rs:441-459`) discards the trailing
bits without checking that they are zero, so a 52-character payload ending in any alphabet
character decodes to 32 bytes. The terminal-character rule is the precise one, and TV-0874-2
pins the difference.

#### A2's note (amended)

The note that stands today reasons about the codec's base32 decode length: 52 base32
characters decode to 32 bytes, and `legacy_to_wire` then demands 52, so the codec's own
legacy path is unreachable for that spelling (pinned by
`crates/octo-ident/src/did_forms.rs:334-342`; RFC-0873 §Version History 1.4). **That
reasoning is correct, and it is not the reason for the discrimination this document
specifies.** The discrimination is a **prefix** where it has to be a **shape**, and a
prefix catches strings it was never aimed at. The note is extended with the collision
explicitly, because a reader who has only the old note will not see why the check moved.

The note's second sentence — "the base32 spelling is rejected everywhere in the tree: the
two reputation CLI parsers own two different 104-hex spellings of the same 52 bytes, not
the base32 one" — **stands and is not amended**. It describes the tree's implementation,
and the implementation still matches it (A4). What differs is RFC-0968 §2's
_specification_, which mandates the base32 spelling as the reputation subject DID; the
current implementation deliberately takes the RFC-0010 path instead
(`crates/octo-reputation/src/types.rs:44-57`). Specification and implementation are
separated in A4 so that the two documents do not assert opposite things about the same
spelling.

#### Rule F4 (amended) — identity comparison

> **Rule F4.** Two identity DIDs name the same key if and only if their canonical forms
> are equal. The comparison is made on the canonical forms, never on the raw strings. A
> legacy hex input canonicalizes by decoding the key it embeds, so the comparison is
> correct across the form change without any data migration. The comparison is
> **fallible** (§A3): an unreadable DID is an error, not "a different identity". The
> infallible form (`identity_dids_equal`) maps that error to "not the same identity", and
> a boundary that must tell the two apart uses the fallible form.

#### A3 (amended) — identity comparison

```text
identity_dids_equal_checked(a, b):
    ca = parse_identity_did(a)?;  cb = parse_identity_did(b)?
    return ca == cb

identity_dids_equal(a, b):
    return identity_dids_equal_checked(a, b).unwrap_or(false)
```

RFC-0873's §A3 already specifies the fallible comparison and **propagates the error**;
the implementation does not. This document aligns the implementation with the accepted
algorithm and keeps the infallible form as an explicitly-documented wrapper. The amended
Rule F4 states the same thing in prose, so the algorithm and the rule agree.

#### Rule F3 (amended) — where the retired-form rejection lives

> **Rule F3 (amended).** No producer emits a legacy hex DID. A boundary MAY accept one as
> input only while the artifact it belongs to has not yet been migrated; after that
> artifact's migration ships, the boundary MUST reject it with a diagnostic that names
> the retired form and points at the canonical form. **The vocabulary layer's obligation is
> only to read the form correctly** — it answers "can this be read", by shape, and it
> refuses the retired base32 spelling with `LegacyFormExpired`. **Whether a legacy hex form is
> still acceptable at a particular boundary is the artifact owner's decision**, keyed on
> that artifact's migration state, and it is discharged there.

This amendment keeps RFC-0873's retirement semantics intact and removes the ambiguity
that caused the CRITICAL finding: the accepted RFC required a post-migration refusal that
the vocabulary layer could not know about, and this document says where that decision
belongs.

### Lifecycle Requirements

**No new stateful actor is defined by this document.** The vocabulary is stateless: a
pure function of its input. The stateful actor in this area is the **artifact owner**,
whose migration state already exists under RFC-0873, and whose transition this document
does not change.

```mermaid
stateDiagram-v2
    [*] --> Unmigrated
    Unmigrated --> Migrated : the artifact's migration ships
    Migrated --> [*]
```

| From       | To       | Trigger                        | Deterministic? | Side Effects                                                                                 | Signing Requirement  |
| ---------- | -------- | ------------------------------ | -------------- | -------------------------------------------------------------------------------------------- | -------------------- |
| Unmigrated | Migrated | the artifact's migration ships | yes            | the boundary stops accepting the retired form; it refuses it with a diagnostic that names it | none (a code change) |

- **Liveness check:** no check. The state changes only when a migration ships; there is no
  heartbeat, probe or epoch bound, because the vocabulary is a pure function and the
  artifact owner's state is changed by a code change, not by a runtime event.
- **Recovery semantics:** not applicable. The transition is idempotent — a migration that
  has shipped cannot be un-shipped, and re-running it changes nothing. There is no missed
  heartbeat, no slash and no demotion to recover from. A **rollback** of the vocabulary
  change (not of the migration) restores the old prefix check and re-introduces the
  availability defect; that is a deployment decision, not a lifecycle state.
- **Time bounds:** no minimum or maximum term and no cool-down. The boundary accepts the
  retired form **until** its artifact's migration ships and **no longer**; the interval is
  bounded by the migration's own schedule (RFC-0873's §Data Migration Mechanism), not by
  this document.

### Determinism Requirements

Every function in §Data Structures is pure, deterministic and total over its input
domain: no clock, no randomness, no IO, no environment. `parse_identity_did` is a pure
function of the DID string and of the substrate's own derivation rules (RFC-0010's
`mint`/`raw_to_wire` and RFC-0873's `canonical_did_from_key`). Two implementations that
agree on those rules produce the same string for the same input — which is what the
§Test Vectors pin.

### RFC-0008 Execution Class Mapping

| Function                      | Class | Rationale                                       |
| ----------------------------- | ----- | ----------------------------------------------- |
| `parse_identity_did`          | A     | deterministic, pure, no IO, no model, no clock  |
| `identity_dids_equal_checked` | A     | deterministic, pure, comparison only            |
| `identity_dids_equal`         | A     | deterministic, pure, comparison only            |
| `legacy_hex_did_to_key`       | A     | deterministic, pure, shape test plus hex decode |
| `canonical_did_from_key`      | A     | RFC-0010's derivation, already Class A          |

### Error Handling

| Condition                                                                              | Error                               | Notes                                                                                                                                                                                                                                                                                                               |
| -------------------------------------------------------------------------------------- | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The retired base32 spelling (`did:octo:b` + 52 base32 chars, terminal char `a` or `q`) | `DidError::LegacyFormExpired`       | **existing variant** (`crates/octo-ident/src/lib.rs:228-230`); the diagnostic names the legacy form and points at the canonical remedy, as RFC-0873 Rule F3 requires of a retired-form rejection. In the amended vocabulary this is the **only** input that yields it — the legacy hex forms are read, not refused. |
| A `did:octo:b` string of 62 characters whose terminal character is not `a` or `q`      | `DidError::UnrecognizedShape`       | not the encoding of any 32-byte value; a malformed string, not a retired form                                                                                                                                                                                                                                       |
| A string that is not any recognized form                                               | `DidError::UnrecognizedShape`       | unchanged                                                                                                                                                                                                                                                                                                           |
| A `did:octo:z` string whose payload is not 32 bytes                                    | `DidError::UnrecognizedShape`       | the codec's `InvalidLength` / `InvalidEncoding` are mapped to `UnrecognizedShape` at `crates/octo-ident/src/did_forms.rs:147` (as today)                                                                                                                                                                            |
| A `did:octo:z` string with a 42-character payload                                      | **no error**                        | accepted and returned unchanged; byte-indistinguishable from a canonical DID (Rule F8), so a boundary that cannot distinguish them MUST NOT record it as an identity (TV-0874-11)                                                                                                                                   |
| A legacy hex form at a **migrated** boundary                                           | the artifact owner's own diagnostic | RFC-0873 Rule F3's obligation, discharged at the owner (Rule F3, amended)                                                                                                                                                                                                                                           |

**No new error variant — the crate already has the right one.** Revision 1.1 proposed
`DidError::RetiredForm`; revision 1.2 withdraws that proposal, because
`DidError::LegacyFormExpired` already carries the meaning ("the deprecation window has
closed and the legacy form is no longer accepted",
`crates/octo-ident/src/lib.rs:228-230`) and is already the codec's own retired-form
diagnostic: `CanonicalCodec::parse` returns it for the retired bare legacy form
(`crates/octo-ident/src/lib.rs:429`). Two variants meaning "the retired form", with
different messages and no stated relationship, is a defect in an error taxonomy, and it is
also a source-level break for every downstream crate that matches `DidError`
exhaustively. **The mapping a caller needs:**

- `LegacyFormExpired` means "this input is a **retired spelling**, not an identity form".
  In the amended vocabulary it is returned for exactly one shape — the retired base32
  spelling — because the legacy hex spellings are read, not refused.
- `UnrecognizedShape` means "this input is not a recognized form" — the malformed case.
- A caller that must tell a retired form from a typo matches on
  `LegacyFormExpired` (G4). There is no second retired-form variant to match on, and
  none is introduced.

The tree's convention is to change a public error surface and update the matching sites
in the same change; the precedent for a public enum with an escape-hatch variant is
RFC-0871's `Authorization` enum, and RFC-0965's §Version History 1.3 records the same
pattern. This document follows that convention and, because it adds **no** variant, does
not break any exhaustive `match`.

## Performance Targets

| Operation                     | Target                                     | Rationale                              |
| ----------------------------- | ------------------------------------------ | -------------------------------------- |
| `parse_identity_did`          | O(1) in the DID's length (≤ 75 characters) | shape test, one hex decode, one BLAKE3 |
| `identity_dids_equal_checked` | 2 reads, O(1)                              | as today                               |
| `identity_dids_equal`         | 2 reads, O(1)                              | as today                               |
| `legacy_hex_did_to_key`       | O(32)                                      | 64 hex chars, one pass                 |
| Memory                        | zero allocation beyond the returned string | pure                                   |

No hot path changes: the vote and role-selection paths read once per call, as they
already do.

## Implicit Assumptions Audit

BLUEPRINT §Implicit Assumptions Audit lists eight categories that MUST be considered for
every RFC. Each is stated here with its verdict:

- **Operator trust** — not applicable: the vocabulary is a pure function with no human in
  the path, and no operator action can change its result.
- **Platform trust** — not applicable: no external platform is trusted. The reputation
  subsystem's DID convention is a _protocol compatibility_ assumption (A4), not a trust
  assumption, and it is recorded there.
- **Time source** — not applicable: no clock, no monotonic time and no NTP is read; the
  artifact owner's migration state is a code-change fact, not a time reading.
- **Network partition** — not applicable: the function has no network dependency. A
  partitioned peer cannot influence the result of a local read.
- **Upgrade safety** — see A7.
- **Configuration** — not applicable: no configuration is read. The one stateful input in
  the area — an artifact's migration state — is owned outside this document and is
  discharged at the artifact owner (Rule F3, amended).
- **Identity stability** — assumed: the legacy hex form embeds the key it names, so
  canonicalization preserves identity across the form change and across a key-rotation
  boundary (A1, A2).
- **Resource availability** — not applicable: the function allocates nothing beyond the
  returned string and assumes no disk, memory, bandwidth or stake.

The rows below record the assumptions the design leans on that are **not** enforced by
types, runtime validation or test coverage, plus the code facts the design depends on
(rows marked **implementation** — those are re-verified against the tree and recorded here
because the algorithm rests on them, not because they are unverified).

| #   | Category                                | Assumption                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Blast radius                                                                                                                                            | Tracked to closure                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| --- | --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A1  | identity stability                      | The legacy hex spellings are still in use in the tree, and the vault still keys its records by them until mission `0873c`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | high — the fix is only needed while they are                                                                                                            | closed by `0873c`; this document makes the interim safe                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A2  | implementation                          | A legacy hex DID is exactly 64 hex characters after the prefix, in both spellings                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | high — the shape test depends on it                                                                                                                     | verified: `crates/octo-ident/src/did_forms.rs` checks the length and decodes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A3  | implementation                          | The retired base32 spelling is `did:octo:b` + 52 characters of RFC 4648 §6 lowercase no-padding base32 (62 characters total) **whose final character is `a` or `q`**, because a 32-byte value's last base32 character carries exactly one significant bit (the other four bits of the character are padding)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | medium — the refusal's target, and the terminal-character rule is what makes the refusal exact                                                          | verified: `crates/octo-ident/src/did_forms.rs:345-362` (`base32_lc_nopad`) is the reference encoder, and its final character is `ALPHABET[0]` (`a`) or `ALPHABET[16]` (`q`). **Note:** RFC-0010 §Data Structures describes the payload as "52 bytes" of base32 (84 characters) in prose while its own §Algorithms says "length == 62"; the code and the algorithms agree on 52 **characters**, and this document follows the code. The tree's decoder discards the four trailing bits without checking they are zero (`crates/octo-ident/src/lib.rs:441-459`), so a decode-only test would over-accept; the terminal-character rule is stated instead. |
| A4  | platform trust (protocol compatibility) | **The base32 spelling is not retired tree-wide, but it is not emitted tree-wide either.** RFC-0968 §2 _specifies_ `did:octo:b<52-char base32-lowercase-no-padding>` as the reputation subject DID. The **implementation** deliberately takes the RFC-0010 path instead: `RecorderDid::to_wire` emits `did:octo:z<base58btc>` and says so in its own doc comment (`crates/octo-reputation/src/types.rs:44-57`); the reputation rows carry the **104-hex** spelling of the same 52 bytes (`RecorderDid` is a 52-byte newtype, `crates/octo-reputation/src/types.rs:18-21`), not the 62-character base32 one; and the reputation anchor node's query handler **rejects** the legacy spelling, because it validates with `CanonicalCodec::parse(&req.0, false)` (`crates/octo-reputation-anchor-node/src/handlers/query.rs:89`) and pins that refusal in the test `handle_rejects_legacy_bare_did` (`:130-139`) | high — a shape test that refuses the base32 spelling _in the identity vocabulary_ is correct, and the two subsystems' DIDs are different planes         | **tracked:** the refusal is scoped to the identity vocabulary, and the spelling is _specified but not emitted_ today; a future reconcile amendment that makes the base32 spelling live MUST say so before this refusal moves. The one place the `b` spelling is accepted textually (`crates/quota-router-core/src/marketplace/reputation_compat.rs:353-365`) accepts it and then errors, because its `CanonicalCodec::legacy_to_wire` call always fails with `InvalidLength` for a 52-character base32 payload.                                                                                                                                        |
| A5  | implementation                          | A canonical or signature-form DID is never 64 hex characters                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | high — the two tests must not both fire                                                                                                                 | verified: the payload is 42–44 base58 characters under a `z` prefix                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A6  | implementation                          | No caller depends on the **refusal** of a legacy hex DID beginning with `b`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | medium                                                                                                                                                  | checked at review: the two call sites read first and would now succeed — a widening of readability, not a narrowing; no caller asserts the refusal. **But** RFC-0873 Rule F3 _mandates_ a refusal after an artifact's migration — that refusal moves to the artifact owner (Rule F3, amended), and the two call sites are pre-migration artifacts today.                                                                                                                                                                                                                                                                                               |
| A7  | upgrade safety                          | A node running the new vocabulary alongside a node running the old one: the new one reads a legacy hex DID the old one refuses (for 1 in 16 of them), and the old one refuses a DID the new one reads. Both directions are _readability_ differences, not security differences — the old node's refusal is the bug this document fixes, and the new node's wider acceptance is bounded by Rule F3 at the artifact owner                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | medium                                                                                                                                                  | **tracked:** the migration of each artifact is the cut-over, and the vocabulary change is independent of it; a mixed fleet differs only in readability of 1 in 16 legacy DIDs                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| A8  | implementation                          | The longest DID string is 75 characters (`did:octo:0x` + 64 hex)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | low                                                                                                                                                     | verified: the longest spelling in the tree's forms table                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| A9  | platform trust (protocol compatibility) | **The mesh peer table is out of scope for this document:** it stores whatever the canonical codec accepts, and this amendment does not change what the codec accepts                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | medium — a peer table that keys on a DID may hold two spellings of one peer (RFC-0873's inventory: "the peer table keeps two records for one peer key") | **tracked:** the peer table's rewrite is RFC-0873's, and this document changes no codec behaviour; if the peer table is ever migrated to use `parse_identity_did`, it inherits the widened readability and must be re-reviewed.                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A10 | implementation                          | The defect report that motivated this RFC comes from outside this tree and cannot be verified from it (§Related Use Cases)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | low — this RFC's substance is derived from the tree's own code and RFC-0873, not from that document                                                     | **accepted risk:** the external document is cited as an unanchored claim and nothing in this RFC depends on it; closure is when the wallet project publishes the specification in-tree, at which point this row is replaced by a path reference                                                                                                                                                                                                                                                                                                                                                                                                        |

## Security Considerations

**What is at stake, stated precisely.** The defect is an **availability and correctness**
defect, not an authorization bypass. The two substrate call sites read before comparing,
so the affected identity is **refused loudly** — the vote path returns
`GovernanceError::InvalidArgument`, the role path `RoleError::SigningFailed`. No identity
gains a capability, no comparison is silently inverted, and no authorization decision
changes.

**The one property that would have been a security property, and is not.** If a caller
compared a DID it could not read against a DID it could read, `identity_dids_equal` would
answer "different identities" — a false negative. A false negative is fail-closed. The
dangerous direction would be a false **positive** — "these are the same identity" for two
different identities — and the defect never produced one: the affected DID was refused,
not confused. That is worth stating, because the natural reading of "the comparison is
wrong" suggests otherwise, and it is why §Motivation corrects the earlier statement.

**What the amendment does not weaken.** The retired base32 spelling is still refused, and
now with a diagnostic that names it. The justification is **defensive**, and this
document states it correctly: the codec's own legacy path is unreachable for that
spelling (52 base32 characters decode to 32 bytes, and `legacy_to_wire` demands 52 —
RFC-0873 §Version History 1.4), so accepting it could not split the spend ledger
**today**. The live second spelling is the **signature** form, and the spend-ledger
split RFC-0873 documents is that one. The base32 refusal is kept because the spelling is
**specified** — RFC-0968 §2 mandates it for the reputation plane, and the two planes would
otherwise be indistinguishable at a boundary that cannot tell the identity plane's retired
spelling from another plane's live spelling. The tree's own stored rows carry the
**104-hex** spelling of the same 52 bytes, not the base32 one (A4), so the refusal is
defensive today and load-bearing only if the reconcile amendment makes the base32 spelling
live — which is why FW-0874-2 requires that amendment to say so before it moves.

**The Rule F4 and Rule F11 coupling.** RFC-0873 binds Rules F4 and F11 into one unit on
the governance vote path (a comparison without a canonical index key would open a
double-vote window). This amendment changes **what is readable**, not what is compared:
the vote path's comparison and its index key both go through the same read, so the
coupling is preserved by construction — a DID that reads now also indexes now, and one
that does not read still does neither. The vote ledger's append path canonicalizes the
receipt's voter DID before it indexes it
(`crates/octo-governance/src/vote.rs:286-294`), and the vote path canonicalizes before
comparing (`:377`) — the same read on both sides. §Implementation Phases keeps the two on
the same path and names the coupling in the acceptance criteria (TV-0874-9).

**The residual risk.** After the amendment, a DID string that is not any recognized form
is still unreadable, and the infallible comparison still answers `false` for it. A caller
that needs to distinguish "different" from "unreadable" uses the fallible comparison. That
is a caller-visible obligation, stated in Rule F4 and A3.

**BLUEPRINT's five mandatory topics.**

- **Consensus attacks** — not applicable: the identity vocabulary is not consensus-bearing
  and takes no part in ordering, finality or slashing.
- **Economic exploits** — none: the change is a widening of readability with no value
  transfer, no stake and no token semantics. The one economic-adjacent property — the
  spend ledger's spelling split — is the **signature** form's, and this amendment does
  not touch it.
- **Proof forgery** — not applicable: no proof is verified here. The amended function
  decodes a key and re-mints a canonical DID; it verifies nothing and asserts nothing
  about the key's holder.
- **Replay attacks** — the widened input set does not change what a signature covers. The
  signature form and the canonical form remain distinct spellings (Rule F8), and the
  amendment changes only which inputs are _read_: a DID that was unreadable becomes
  readable, and a DID that was readable is unchanged. A replayed envelope carries the
  same signature over the same bytes, and widening the reader's vocabulary neither
  mints a signature nor accepts a new one.
- **Determinism violations** — none: §Determinism Requirements holds. The amended
  function is pure and total, and the shape tests it uses are length and alphabet checks
  with no clock, no randomness and no IO.

## Adversarial Review

Multi-round adversarial review per BLUEPRINT §Adversarial Review Process. Rounds are
recorded in `docs/reviews/`, and the final summary lands in §Version History.

**Review artifacts.**

- `docs/reviews/rfc-0874-adversarial-review-r1.md` — round 1: 20 findings (1 CRITICAL, 5
  HIGH, 9 MEDIUM, 5 LOW).
- `docs/reviews/rfc-0874-adversarial-review-r2.md` — round 2: re-judgement of the round-1
  findings (10 closed, 9 partially closed, 1 not closed) plus 15 new findings (2 HIGH, 10
  MEDIUM, 3 LOW).

| Round | Findings | CRITICAL | HIGH | MEDIUM | LOW | Outcome                                                                               |
| ----- | -------- | -------- | ---- | ------ | --- | ------------------------------------------------------------------------------------- |
| 1     | 20       | 1        | 5    | 9      | 5   | all closed in revision 1.2 (9 were only partially closed at revision 1.1)             |
| 2     | 15 new   | 0        | 2    | 10     | 3   | all closed in revision 1.2                                                            |
| 3     | 1 new    | 1        | 0    | 0      | 0   | closed in revision 1.3 — the terminal-character rule, corrected during implementation |

**Round 1, in summary.** The CRITICAL finding was that the amendment contradicted
RFC-0873 Rule F3, which _mandates_ a post-migration rejection of the legacy hex forms that
the vocabulary layer cannot know about; Rule F3 is amended to say that the vocabulary
answers "can this be read" and the artifact owner answers "may I still accept it". The
HIGH findings were that the new API duplicated an existing one and delivered none of the
promised distinction (replaced by a fallible comparison), that the amendment's scope was
misstated and a second branch was changed silently (now disclosed), that §A3 contradicted
the amended Rule F4 (now aligned, with the implementation following the accepted
algorithm), that the base32 refusal was justified with a claim RFC-0873 had retracted
(now stated defensively, with the live split correctly attributed to the signature form),
and that a design goal was unsatisfiable under the RFC's own Rule F8 (restated). The
MEDIUM and LOW findings covered a no-op branch (now a distinct error), an unspecified
base32 alphabet (now pinned), a tautological test vector, a wrong mission reference, the
roles and assumptions enumerations, the lifecycle table, the F4/F11 coupling, the base32
spelling's status in the reputation subsystem, a length figure, a citation that resolves to
nothing outside this tree, an inconsistent RFC title, a test vector that could not detect
the defect, and a Mermaid label.

**Round 2, in summary.** The central diagnosis was confirmed and the substantive fix was
found sound. What remained was bookkeeping and evidence: the §Status amendment set omitted
Rule F3; the A4 evidence for the reputation plane was wrong, and one of its citations
pointed the wrong way; the proposed new error variant duplicated an existing one; the
"Layer B, additive" claim contradicted §Error Handling; the lifecycle table was malformed;
BLUEPRINT's eight audit categories and five mandatory security topics were not covered;
the peer-table out-of-scope transfer was missing from the audit; one design goal was
vacuous; and three test vectors were not mechanically checkable.

### Per-finding closure table

Round 1 findings (artifact `docs/reviews/rfc-0874-adversarial-review-r1.md`), re-judged
by round 2 and closed in revision 1.2:

| Finding   | Severity | Round-2 verdict  | Closed in 1.2 by                                                                                                                                                                                                                                                       |
| --------- | -------- | ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| F-0874-1  | CRITICAL | PARTIALLY CLOSED | **Closed.** §Status now lists Rule F3 in the amendment set and states _why_ it is amended; the body text it refers to is "Rule F3 (amended)". The same five-item set appears in §Compatibility and §Version History 1.2.                                               |
| F-0874-2  | HIGH     | CLOSED           | **Closed.** `canonicalize_identity_did` is gone; the API is `identity_dids_equal_checked(a,b) -> Result<bool, DidError>` with `identity_dids_equal` as the documented infallible wrapper.                                                                              |
| F-0874-3  | HIGH     | PARTIALLY CLOSED | **Closed.** §Status, §Compatibility and §Version History now carry one amendment set — §A2 (all four branches), §A2's note, Rule F3, Rule F4, §A3 — and the second branch's restatement is disclosed in §Algorithms (the A2 algorithm).                                |
| F-0874-4  | HIGH     | CLOSED           | **Closed.** §A3 (amended) specifies `identity_dids_equal_checked` with `?` propagation; amended Rule F4 says the same in prose.                                                                                                                                        |
| F-0874-5  | HIGH     | CLOSED           | **Closed.** §Security Considerations calls the justification **defensive**, drops the spend-ledger attribution and attributes the live second spelling to the signature form.                                                                                          |
| F-0874-6  | HIGH     | CLOSED           | **Closed.** G3 carries the Rule F8 exclusion and cites the tree's own assertion (`crates/octo-ident/src/did_forms.rs:243`).                                                                                                                                            |
| F-0874-7  | MEDIUM   | CLOSED           | **Closed, re-shaped.** The retired form is refused with `DidError::LegacyFormExpired` — the crate's _existing_ retired-form variant — and the Mermaid diagram has distinct `RETIRED` and `GARBAGE` nodes. Revision 1.1's new-variant proposal was withdrawn: see R2-3. |
| F-0874-8  | MEDIUM   | CLOSED           | **Closed.** The spelling is pinned ("52 characters of RFC 4648 §6 lowercase, no-padding base32 … total length 62"), the reference encoder is cited, and R2-11's terminal-character rule was added on top.                                                              |
| F-0874-9  | MEDIUM   | PARTIALLY CLOSED | **Closed.** TV-0874-6 now names the retired spelling explicitly and can fail.                                                                                                                                                                                          |
| F-0874-10 | MEDIUM   | CLOSED           | **Closed.** All occurrences read `0873c`, and the mission that owns the vault's `owner_did` rehash is named.                                                                                                                                                           |
| F-0874-11 | MEDIUM   | CLOSED           | **Closed.** §Roles and Authorities enumerates the four BLUEPRINT-mandated parts plus a populated Role/Authority Coverage Table.                                                                                                                                        |
| F-0874-12 | MEDIUM   | PARTIALLY CLOSED | **Closed.** §Implicit Assumptions Audit now sweeps BLUEPRINT's eight categories (R2-6), each with a stated verdict, and A7 keeps the upgrade-safety analysis.                                                                                                          |
| F-0874-13 | MEDIUM   | PARTIALLY CLOSED | **Closed.** §Lifecycle Requirements now has a Mermaid `stateDiagram-v2`, a seven-column transition table (From, To, Trigger, Deterministic?, Side Effects, Signing Requirement), and the liveness, recovery and time-bound lines.                                      |
| F-0874-14 | MEDIUM   | PARTIALLY CLOSED | **Closed.** §Security Considerations now cites the vote ledger's append path (`crates/octo-governance/src/vote.rs:286-294`) and the vote path (`:377`), so the assurance is shown rather than asserted.                                                                |
| F-0874-15 | MEDIUM   | PARTIALLY CLOSED | **Closed.** A4 now separates RFC-0968's _specification_ from the tree's _implementation_ (R2-2), with the correcting citations; §Security Considerations and FW-0874-2 were corrected with it.                                                                         |
| F-0874-16 | LOW      | CLOSED           | **Closed.** §Performance Targets says "≤ 75 characters"; A8 records the derivation.                                                                                                                                                                                    |
| F-0874-17 | LOW      | PARTIALLY CLOSED | **Closed as an accepted risk.** §Related Use Cases states that the document lives outside this tree, is not referenced by path here, and that its provenance therefore cannot be verified from this tree — an explicit statement rather than an unanchored claim.      |
| F-0874-18 | LOW      | NOT CLOSED       | **Closed.** §Dependencies and §Related RFCs now title RFC-0872 as "Specialized Node Identity **Forms** and Response Envelope", matching the accepted RFC's H1 (`rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md:1`).                  |
| F-0874-19 | LOW      | PARTIALLY CLOSED | **Closed.** TV-0874-4 is labelled the **negative control** that passes before and after the amendment, and the trailing note under §Test Vectors says so.                                                                                                              |
| F-0874-20 | LOW      | CLOSED           | **Closed.** The Mermaid diagram separates `RETIRED` from `GARBAGE`.                                                                                                                                                                                                    |

Round 2 findings (artifact `docs/reviews/rfc-0874-adversarial-review-r2.md`), closed in
revision 1.2:

| Finding | Severity | Closed in 1.2 by                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R2-1    | HIGH     | **Closed.** §Status amends "§A2 (all four branches), §A2's note, **Rule F3**, Rule F4 and §A3" and adds the sentence explaining why Rule F3 is in the set; §Compatibility and §Version History 1.2 carry the same set.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R2-2    | HIGH     | **Closed.** A4 now separates specification from implementation: RFC-0968 §2 mandates the base32 spelling; the implementation emits the RFC-0010 form (`crates/octo-reputation/src/types.rs:44-57`), the rows carry the 104-hex spelling, and the anchor node's query handler _rejects_ the spelling (`crates/octo-reputation-anchor-node/src/handlers/query.rs:89`, `:130-139`). §Security Considerations and FW-0874-2 were corrected to match, and §A2's note now says explicitly that RFC-0873's "rejected everywhere in the tree … two different 104-hex spellings" sentence stands.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| R2-3    | MEDIUM   | **Closed by reuse.** The proposed `DidError::RetiredForm` is withdrawn; the crate's existing `DidError::LegacyFormExpired` (`crates/octo-ident/src/lib.rs:228-230`) carries the meaning and is already the codec's own retired-form diagnostic (`crates/octo-ident/src/lib.rs:429`). §Error Handling states the mapping a caller needs, and the `InvalidLength` / `InvalidEncoding` mapping to `UnrecognizedShape` is now a table row.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R2-4    | MEDIUM   | **Closed.** With no new enum variant the change set is genuinely additive: §Compatibility says "Layer B, additive — one new function, one behaviour change, and no new error variant", and the Alternatives row no longer invokes an "additive-only" rule the document does not honour.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| R2-5    | MEDIUM   | **Closed.** §Lifecycle Requirements has a corrected seven-column transition table, a Mermaid `stateDiagram-v2` for the artifact owner, and explicit liveness, recovery and time-bound lines.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R2-6    | MEDIUM   | **Closed.** The preamble under §Implicit Assumptions Audit now states BLUEPRINT's eight categories (operator trust, platform trust, time source, network partition, upgrade safety, configuration, identity stability, resource availability), each with a verdict; identity stability and upgrade safety carry real assumptions (A1, A2, A7).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| R2-7    | MEDIUM   | **Closed.** §Security Considerations now states the position on all five mandatory topics — consensus attacks, economic exploits, proof forgery, replay attacks, determinism violations — including the non-trivial replay answer.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| R2-8    | MEDIUM   | **Closed.** The peer-table out-of-scope transfer is now A9 in the audit, with blast radius and mitigation, as BLUEPRINT §Roles and Authorities requires.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| R2-9    | MEDIUM   | **Closed.** G2 is now a boundary-scoped metric ("no migrated artifact accepts the retired form"), with the vocabulary's own metric stated as G1, and TV-0874-10 is the boundary-level vector the finding asked for.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R2-10   | MEDIUM   | **Closed.** TV-0874-7 pins the payload to characters base58btc excludes (`0`, `O`, `I`, `l`) and names the expected variant, and adds the positive case (a 43-character payload that decodes to 32 bytes parses and compares `Ok(false)`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| R2-11   | MEDIUM   | **Closed in revision 1.2, and corrected in revision 1.3.** The third branch tests the terminal character. The finding's alternative — "equivalently, the suffix decodes to exactly 32 bytes" — is **not** equivalent in this tree: `base32_lc_nopad_decode` discards the trailing bits without checking they are zero (`crates/octo-ident/src/lib.rs:441-459`), so a decode test accepts any terminal character. Revision 1.2 stated the terminal set as `a` or `b`, which was **wrong**: 52 base32 characters carry 260 bits and a 32-byte value carries 256, so the final character holds **one** significant bit and four padding bits — its index is `0` (`a`) or `16` (`q`). Revision 1.3 corrects the rule, the error table, the assumption and the vector; see R3-1.                                                                                                                                                                                                                                                                                                                  |
| R2-12   | LOW      | **Closed.** TV-0874-6 now states the retired spelling's behaviour at both entry points — the infallible form drops the error, the fallible form names it — and the former tautology is kept as a non-vector note.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| R2-13   | LOW      | **Closed.** The "RFC-0965 §3.2" citation is replaced by RFC-0871's `Authorization` enum and RFC-0965's §Version History 1.3, and the operative content — update the matching sites in the same change — is kept.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| R2-14   | LOW      | **Closed.** The three "all closed" statements are replaced by the accurate counts (35 findings across two rounds; the per-finding table above), and the round-2 artifact is listed in the review artifacts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| R3-1    | CRITICAL | **Closed in revision 1.3.** Found during implementation of mission `0874a`: the terminal-character rule was **wrong**. Revision 1.2 stated that the final base32 character of a 32-byte value is `a` or `b`, on the reasoning that it "encodes four significant bits". The arithmetic is inverted — 52 base32 characters carry 260 bits and a 32-byte value carries 256, so the final character carries **one** significant bit and four padding bits, and its alphabet index is `0` (`a`) or `16` (`q`). The consequence was that the rule refused roughly **half** of the retired base32 spellings (`q`-terminated) as `UnrecognizedShape` instead of naming them as retired, and accepted a terminal `b` that no valid 32-byte encoding produces. Revision 1.3 corrects §A2's pseudocode and its explanation, §Error Handling, the A3 assumption, TV-0874-2 and the R2-11 closure row. The implementation was corrected with it (`crates/octo-ident/src/did_forms.rs`, `is_retired_base32_shape`), and TV-0874-2 now covers both terminal characters and uses a `b`-terminated near-miss. |

## Adversary Analysis

The 5-Question Adversary Test, applied to the surface this RFC touches.

| Question                             | Answer                                                                                                                                                                                                      |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | No attacker. The defect denies a legitimate identity its own governance and role paths; the beneficiary is whoever holds a _different_ identity that happens to be affected — a bystander, not an attacker. |
| **What does it cost them?**          | Nothing; the cost falls on the affected identity: one vote, or one operator binding, refused, per attempt.                                                                                                  |
| **What do they gain if successful?** | Nothing. There is no privilege to take: the refusal is loud, and the comparison error is a false negative.                                                                                                  |
| **What's our defense?**              | The canonicalization at the boundary, in both call sites, before any comparison. It converts the defect from a silent one into a refusal.                                                                   |
| **What's the residual risk?**        | A DID that is not any recognized form is unreadable and compares as "not equal" — fail-closed, and the obligation to distinguish is stated in Rule F4 and delivered by the fallible comparison. Acceptable. |

**Adversaries considered and rejected.** A Sybil that mints many keys to find one that
begins with `b`: the defect does not help it — it makes _its own_ identity unusable, and
the cost is on it. A peer that sends a malformed DID to make a comparison fail: the
comparison fails closed, and the failure is a refusal. An attacker who wants the
**base32** spelling accepted to split the ledger's rows: the amendment keeps the refusal
and makes it exact — and the refusal now carries a diagnostic that names the form.

## Compatibility

- **Layer B, additive.** One new function, one behaviour change (the readability of 1 in
  16 legacy DIDs), and **no new error variant** — the crate's existing retired-form
  variant is reused (§Error Handling). No crate's dependency edges change, and no public
  enum gains a variant, so no downstream exhaustive `match` breaks.
- **Behavioural widening.** `parse_identity_did` now reads the legacy hex DIDs it used to
  refuse, and refuses the retired base32 spelling with a retired-form diagnostic instead
  of the catch-all. This is a bug fix in the direction of RFC-0873's intent, and it is
  bounded by Rule F3 at the artifact owner (Rule F3, amended).
- **Rule F3's retirement semantics are preserved**, and their location is made explicit.
- **No wire change.** No envelope, no frame, no store layout changes.
- **No store migration.** Nothing is rewritten; the legacy records are read correctly
  until mission `0873c` rewrites them.
- **Cross-RFC.** RFC-0873's §A2 (all four branches), §A2's note, Rule F3, Rule F4 and §A3
  are amended by this document; every other section of RFC-0873 stands. The reputation
  subsystem's DID convention (RFC-0968) is **not** amended by this document and is
  recorded as an assumption (A4).

## Test Vectors

```text
TV-0874-1 — every legacy hex DID is readable, for every first byte.
  for first_byte in 0x00..=0xff:
      key = [first_byte] ++ 0x00 * 31
      legacy = "did:octo:" ++ hex(key)
      parse_identity_did(legacy) == Ok(canonical_did_from_key(key))
  and the same for the marked spelling "did:octo:0x" ++ hex(key).

TV-0874-2 — the retired base32 spelling is refused, by its own diagnostic.
  base32 = 52 chars of RFC 4648 §6 lowercase no-padding base32 (the encoding
           of a 32-byte value; its final character is "a" or "q")
  parse_identity_did("did:octo:b" ++ base32) == Err(LegacyFormExpired)
  # and BOTH terminal characters are retired forms:
  parse_identity_did("did:octo:b" ++ base32_ending_in_a) == Err(LegacyFormExpired)
  parse_identity_did("did:octo:b" ++ base32_ending_in_q) == Err(LegacyFormExpired)
  # and the near-miss is NOT a retired form (a terminal character that no
  # 32-byte encoding produces):
  parse_identity_did("did:octo:b" ++ base32[0..51] ++ "b") == Err(UnrecognizedShape)

TV-0874-3 — the two hex spellings are one identity, for every first byte.
  identity_dids_equal_checked("did:octo:" ++ hex(key),
                              "did:octo:0x" ++ hex(key)) == Ok(true)
  identity_dids_equal_checked("did:octo:" ++ hex(key),
                              canonical_did_from_key(key)) == Ok(true)

TV-0874-4 — NEGATIVE CONTROL: a different key is a different identity, for
  every first byte. This vector PASSES BEFORE AND AFTER the amendment; it
  guards against a widening that makes two different keys compare equal, and
  is not evidence that the defect is fixed.
  identity_dids_equal_checked(legacy(key),
                              canonical_did_from_key(other_key)) == Ok(false)

TV-0874-5 — the canonical and signature forms are untouched.
  parse_identity_did(canonical_did_from_key(key)) == Ok(canonical_did_from_key(key))
  parse_identity_did(signature_did_from_key(key)) == Ok(signature_did_from_key(key))
  and the signature form still compares unequal to the canonical form
  (RFC-0873 Rule F8; the tree's own test at crates/octo-ident/src/did_forms.rs:243).

TV-0874-6 — both entry points agree on the retired spelling: the infallible
  form drops the error, the fallible form names it.
  identity_dids_equal("did:octo:b" ++ base32, canonical) == false
  identity_dids_equal_checked("did:octo:b" ++ base32, canonical)
      == Err(DidError::LegacyFormExpired)
  # (Over the recognized forms the two agree by definition of the wrapper:
  #  identity_dids_equal(a, b) == identity_dids_equal_checked(a, b).unwrap_or(false).)

TV-0874-7 — an unreadable DID is an error, not "a different identity".
  # base58btc excludes "0", "O", "I" and "l", so this payload cannot decode:
  identity_dids_equal_checked("did:octo:z" ++ "0OIl" ++ 39 chars,
                              canonical) == Err(DidError::UnrecognizedShape)
  identity_dids_equal(same pair) == false          # the infallible form drops the error
  # and the complementary positive case — a 43-character payload that DOES
  # decode to 32 bytes parses, and compares as a different identity:
  identity_dids_equal_checked("did:octo:z" ++
                              "4uQeVj5tqViQh7yWWGStvkEG1Zmhx6uasJtWCJziofM",
                              canonical_did_from_key(other_key)) == Ok(false)

TV-0874-8 — the regression that motivated this RFC, end to end.
  key = 0xb0 ++ 0x00 * 31
  legacy = "did:octo:" ++ hex(key)          # starts "did:octo:b"
  the governance vote path reads the voter DID without error
  the role-selection path reads the operator DID without error

TV-0874-9 — the F4/F11 coupling is preserved on the vote path.
  a DID that reads is also the key the vote ledger indexes under (Rule F11),
  for every first byte of the key.

TV-0874-10 — the boundary's Rule F3 obligation (G2), per artifact.
  given an artifact whose migration has shipped, the boundary refuses a
  legacy hex DID of that artifact with a diagnostic that names the retired
  form, and refuses it for no other reason;
  given an artifact whose migration has NOT shipped, the boundary MAY accept
  the same DID.

TV-0874-11 — the amended second branch's superset.
  a 42-character "did:octo:z" payload is accepted and returned unchanged
  (the codec's own parse rejects it with InvalidLength), and it is
  byte-indistinguishable from a canonical DID, so a boundary that cannot
  distinguish them MUST NOT record it as an identity.
```

TV-0874-4 is stated per first byte because the defect is per first byte: a vector that
uses one key would pass both before and after the amendment. TV-0874-4 is labelled a
**negative control** for the same reason — it passes before and after, and is therefore
evidence that the widening did not over-accept, not evidence that the defect is fixed.

## Alternatives Considered

| Alternative                                                                                           | Why not                                                                                                                                                                                                                                                                                                                            |
| ----------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep the prefix check, and add a length guard to it (`starts_with("did:octo:b")` **and** `len == 62`) | Rejected: it fixes this instance by accident of the base32 length, and leaves the discriminator a prefix. A shape test states the intent — "the base32 spelling has this shape" — and survives the next form being added.                                                                                                          |
| Make the codec shape-aware, and let `CanonicalCodec::parse` do the discrimination                     | Rejected: the codec is RFC-0010's Layer A surface and its `parse` has its own contract (the 43–44 character `z` payload, which rejects the 42-character canonical DIDs RFC-0873 FW-5 documents). Changing it would amend RFC-0010's behaviour for every caller, when the defect is in the identity vocabulary above it.            |
| Rename the base32 prefix (e.g. `did:octo:x`) so it cannot collide                                     | Rejected: it changes a wire spelling that RFC-0968 §2 _specifies_ for the reputation plane (A4) and that the tree's stored rows would have to be rewritten for — for a defect that shape testing solves exactly and without touching stored data.                                                                                  |
| Retire the legacy hex forms by force (mission `0873c` on its own)                                     | Rejected as the _whole_ answer: the migration rewrites the wallet's and the vault's records, but the boundary must read what it finds until the migration reaches each artifact. The defect is in the reader, and the reader is fixable now.                                                                                       |
| Add a new `DidError::RetiredForm` variant for the retired base32 spelling                             | Rejected: the crate already has `DidError::LegacyFormExpired` (`crates/octo-ident/src/lib.rs:228-230`), which is already the codec's retired-form diagnostic, and a new variant on a public enum breaks every downstream exhaustive `match`. The existing variant carries the meaning; §Error Handling states the mapping instead. |
| Change `identity_dids_equal`'s signature to `Result<bool, DidError>`                                  | Rejected: it is a breaking change to a public Layer B API's signature. The additive form — a new fallible comparison beside the existing infallible one — gives the caller the same information without breaking existing callers.                                                                                                 |
| Put the retired-form rejection in the vocabulary layer, keyed on a flag                               | Rejected: the vocabulary does not know which artifact a DID arrived through, so a flag would have to be threaded through every call site for a decision that belongs to the artifact owner (Rule F3, amended).                                                                                                                     |

## Implementation Phases

### Phase 1 — the boundary

- `crates/octo-ident/src/did_forms.rs`: add `identity_dids_equal_checked`; make
  `parse_identity_did` read by shape (legacy hex first, then `z`/`wire_to_raw`, then the
  base32 refusal with the terminal-character rule); return the existing
  `DidError::LegacyFormExpired` for the retired base32 spelling; make
  `identity_dids_equal` a wrapper over the fallible form.
- `crates/octo-ident/src/lib.rs`: export the new function. **No new error variant.**
- Tests: TV-0874-1 … TV-0874-11, including the 256-first-byte property test.

### Phase 2 — the callers

- `crates/octo-governance/src/vote.rs` and `crates/octo-role/src/select.rs`: use the
  fallible comparison where they read first, so a DID they cannot read is an explicit
  error rather than a comparison's false — keeping Rules F4 and F11 together on the vote
  path.

### Phase 3 — the documents

- RFC-0873's §A2, §A2's note, Rule F3, Rule F4 and §A3, on acceptance of this document.

## Key Files to Modify

| File                                                              | Change                                                                                                                |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-ident/src/did_forms.rs`                              | the shape-first read; `identity_dids_equal_checked`; the base32 refusal with the terminal-character rule; the wrapper |
| `crates/octo-ident/src/lib.rs`                                    | export the new function (no new error variant)                                                                        |
| `crates/octo-governance/src/vote.rs`                              | the fallible comparison, with Rule F11's index key on the same read                                                   |
| `crates/octo-role/src/select.rs`                                  | as above                                                                                                              |
| `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` | §A2, §A2's note, Rule F3, Rule F4 and §A3, on acceptance of this document                                             |

## Future Work

- **FW-0874-1.** The legacy hex forms are retired by RFC-0873; this document keeps the
  tree able to read them until mission `0873c` removes them. When the last reader is
  gone, the shape test for the legacy hex form goes with them, and this document's §A2
  reduces to the `z` test and the base32 refusal.
- **FW-0874-2.** The base32 refusal is **defensive** today, because the codec's legacy
  path is unreachable for that spelling. It would become load-bearing if RFC-0010's
  legacy path were made reachable — and it would become live in a second sense if the
  RFC-0968 §2 / RFC-0010 reconcile amendment makes the base32 spelling the reputation
  plane's emitted subject DID, which the current implementation deliberately does not do
  (A4). A future amendment of either plane should say so before it moves.
- **FW-0874-3.** The artifact owners' Rule F3 discharges are per artifact and per
  boundary. When each artifact's migration ships, its boundary must refuse the retired
  form with a diagnostic that names it — and nothing in the tree currently tracks which
  boundaries have discharged it. A mission per artifact is the natural home; this
  document does not create it.

## Rationale

Shape over prefix, because a prefix is a _name_ and a shape is a _fact_. The retired
base32 spelling and the legacy hex spelling share a prefix because one of them was
retired and the other was not, and a discriminator that cannot tell them apart is a
discriminator that will keep confusing them. The length-and-alphabet tests are already
in the tree — `legacy_hex_did_to_key` checks the length and decodes the hex — so the
correct discriminator costs nothing and states its own intent.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-11-19 | Initial draft. Amends RFC-0873 §A2: the retired base32 spelling is discriminated by shape rather than by prefix, so a legacy hex DID whose first hex digit is `b` is read rather than refused; TV-0874-1 … TV-0874-7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.1     | 2026-11-19 | Adversarial review round 1 applied (20 findings: 1 CRITICAL, 5 HIGH, 9 MEDIUM, 5 LOW). **Rule F3 amended** so the vocabulary answers "can this be read" and the artifact owner answers "may this be accepted here" — resolving the CRITICAL conflict with RFC-0873's mandated post-migration rejection. The duplicated API was replaced by a **fallible comparison** (`identity_dids_equal_checked`), with the infallible form kept and documented; **§A3 amended** to the fallible comparison, aligning the code with RFC-0873's already-error-propagating algorithm. The amendment set is now stated in full (§A2's four branches, §A2's note, Rules F3 and F4, §A3), including the disclosure that the second branch is restated to the implemented `wire_to_raw` path. The base32 refusal gains its own error variant and is justified **defensively** — RFC-0873's retracted spend-ledger attribution is dropped, and the live second spelling is correctly identified as the signature form. G3 restated under Rule F8; the base32 alphabet pinned (RFC 4648 §6 lowercase, no padding, 52 characters); the reputation subsystem's live use of the base32 spelling recorded as an assumption; the F4/F11 coupling discharged; the roles, authorities, transitions, lifecycle table and assumptions audit completed per BLUEPRINT; the mission reference corrected to `0873c`; the origin cited as outside this tree; the longest-DID figure corrected to 75; and TV-0874-4, TV-0874-6 and TV-0874-9 restated so they can detect the defect they guard.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.2     | 2026-11-19 | Adversarial review round 2 applied (round 1: 20 findings; round 2: 15 new findings; 35 in total: 1 CRITICAL, 7 HIGH, 19 MEDIUM, 8 LOW). **Scope:** §Status now lists Rule F3 in the amendment set and says why it is amended (R2-1). **Evidence:** A4 rewritten to separate RFC-0968 §2's _specification_ from the tree's _implementation_ — the implementation emits the RFC-0010 form, the rows carry the 104-hex spelling, and the anchor node's query handler _rejects_ the base32 spelling — with §Security Considerations, FW-0874-2 and §A2's note corrected to match (R2-2, F-0874-15). **Error taxonomy:** the proposed new `DidError::RetiredForm` is withdrawn in favour of the crate's existing `DidError::LegacyFormExpired`, with the caller-facing mapping stated and the `InvalidLength`/`InvalidEncoding` rows added; the change set is therefore genuinely "Layer B, additive" and the Alternatives row no longer invokes an additive-only rule the document does not honour (R2-3, R2-4). **Precision:** the base32 shape test now pins the terminal character (`a` or `b`), because the tree's decoder discards the trailing bits and would over-accept; the finding's suggested "decodes to 32 bytes" equivalence is shown not to hold in this tree (R2-11). The amended second branch now states its superset over RFC-0873's, the 42-character payload, and the Rule F8 recording constraint (R2-15). **Template conformance:** the lifecycle table is fixed to seven cells and joined by a `stateDiagram-v2`, liveness, recovery and time bounds (R2-5); the assumptions audit sweeps BLUEPRINT's eight categories and adds the peer-table out-of-scope transfer as A9 (R2-6, R2-8); §Security Considerations states the position on all five mandatory topics (R2-7); RFC-0872's title is corrected to "Specialized Node Identity Forms and Response Envelope" (F-0874-18); G2 is restated as a boundary-scoped, falsifiable metric with the boundary-level vector TV-0874-10 (R2-9). **Vectors:** TV-0874-2 gains the over-acceptance case, TV-0874-4 is labelled a negative control, TV-0874-6 is rewritten so it can fail and covers the retired spelling, TV-0874-7 is pinned to characters base58btc excludes, and TV-0874-11 is added (R2-10, R2-12, F-0874-9). The closure claim is replaced by an accurate count and a per-finding closure table (R2-14), and the §Error Handling precedent citation is corrected to RFC-0871's `Authorization` enum (R2-13). |
| 1.3     | 2026-11-19 | **The base32 terminal-character rule corrected** (R3-1), after the implementation of mission `0874a` exposed it. A 32-byte value's RFC 4648 §6 lowercase no-padding base32 encoding is 52 characters carrying 260 bits against 256 bits of data, so the final character holds **one** significant bit and four padding bits: its alphabet index is `0` (`a`) or `16` (`q`), not `a` or `b`. §A2's pseudocode and explanation, the two rows under §Error Handling, the A3 assumption, TV-0874-2 and the R2-11 closure row are corrected. The implementation follows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |

## Related RFCs

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — the
  document this amends
- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical form's derivation
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — the
  signature form's use in envelope fields
- RFC-0968 (Economics): the reputation anchoring spec — the one plane whose subject DID
  is _specified_ as the base32 spelling, and which the current implementation does not
  emit (A4)

## Related Use Cases

- A downstream specification, written by the wallet project and addressed to this
  substrate, states the defect from the outside — "the legacy hex form and the retired
  base32 form share a prefix" — and asks for this amendment. **Provenance: outside this
  tree.** The document is not in this repository, is not referenced by path here, and its
  provenance cannot be verified from this tree; it is recorded as an unanchored external
  claim and nothing in this RFC depends on it.

## Appendices

### A. Code-claim index

Every code claim this RFC makes, and where it was verified. The file is the source of
truth; the line numbers are the round-2 verification points.

| Claim                                                                                                                       | Site                                                                                                                                               |
| --------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| The prefix check refuses `did:octo:b*` before the legacy-hex branch                                                         | `crates/octo-ident/src/did_forms.rs:133-135` (the legacy branch is `:149-152`)                                                                     |
| `identity_dids_equal` returns `false` for any parse failure                                                                 | `crates/octo-ident/src/did_forms.rs:162-167`                                                                                                       |
| The signature form and the canonical form of one key never compare equal                                                    | `crates/octo-ident/src/did_forms.rs:243`                                                                                                           |
| The codec's legacy path is unreachable for the base32 spelling                                                              | `crates/octo-ident/src/did_forms.rs:334-342`                                                                                                       |
| `base32_lc_nopad` is the reference encoder (alphabet `abcdefghijklmnopqrstuvwxyz234567`)                                    | `crates/octo-ident/src/did_forms.rs:345-362`                                                                                                       |
| The tree's base32 decoder discards the four trailing bits without checking them                                             | `crates/octo-ident/src/lib.rs:441-459`                                                                                                             |
| `DidError::LegacyFormExpired` exists and is the codec's retired-form diagnostic                                             | `crates/octo-ident/src/lib.rs:228-230`, `:429`                                                                                                     |
| The codec's `parse` accepts a 43–44 character `z` payload and rejects the bare legacy form                                  | `crates/octo-ident/src/lib.rs:397-433`                                                                                                             |
| `wire_to_raw` accepts a `z` payload of up to 64 characters that decodes to 32 bytes                                         | `crates/octo-ident/src/lib.rs:324-352`                                                                                                             |
| The `z` branch maps the codec's `InvalidLength`/`InvalidEncoding` to `UnrecognizedShape`                                    | `crates/octo-ident/src/did_forms.rs:147`                                                                                                           |
| The vote path canonicalizes the voter's DID before comparing                                                                | `crates/octo-governance/src/vote.rs:377`, `:482`                                                                                                   |
| The vote ledger's append path canonicalizes the receipt's voter DID before indexing it                                      | `crates/octo-governance/src/vote.rs:286-294`                                                                                                       |
| The role path canonicalizes the operator's DID before comparing                                                             | `crates/octo-role/src/select.rs:131`, `:319`                                                                                                       |
| The reputation implementation emits the RFC-0010 form, not the base32 one                                                   | `crates/octo-reputation/src/types.rs:44-57`                                                                                                        |
| The reputation subject DID is a 52-byte newtype (104 hex characters)                                                        | `crates/octo-reputation/src/types.rs:18-21`                                                                                                        |
| The reputation anchor node's query handler validates with `CanonicalCodec::parse(·, false)` and rejects the legacy spelling | `crates/octo-reputation-anchor-node/src/handlers/query.rs:89`, `:130-139`                                                                          |
| The peer table stores whatever the canonical codec accepts                                                                  | RFC-0873 (the per-artifact migration table in its §Version History), `rfcs/accepted/networking/0873-did-string-forms-and-migration.md:402`, `:758` |
