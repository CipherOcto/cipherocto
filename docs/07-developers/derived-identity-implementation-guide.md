# Derived Identity Implementation Guide

How to build RFC-0976's substrate: the derived identity, the key-holder proof, the
unverified marker, and the gate that fails the build on an asserted identity.

**The RFC:** `rfcs/accepted/networking/0976-derived-identity-and-the-gate.md` — The Derived
Identity — a DID that cannot be built from a string.

**The missions:** `missions/claimed/0976a-derived-identity-and-key-holder-proof.md`,
`missions/claimed/0976b-asserted-identity-gate.md` and
`missions/claimed/0976c-unverified-identity-marker.md`.

**Prerequisites:** familiarity with RFC-0873 (the two DID forms), RFC-0126 (DCS) and
RFC-0009 (the algorithm registry). Familiarity with the crate layout below.

---

## What this guide covers

RFC-0976 has three phases and this guide has three parts:

| Part                            | Mission | What lands                                                                                                 |
| ------------------------------- | ------- | ---------------------------------------------------------------------------------------------------------- |
| [The substrate](#the-substrate) | `0976a` | `DerivedIdentity`, `AuthenticatedIdentity`, the proof, the body's DCS encoding, the signer-trait amendment |
| [The gate](#the-gate)           | `0976b` | the lint, its exception list, its shrinking baseline, its CI step                                          |
| [The marker](#the-marker)       | `0976c` | the unverified set, its persistence and the operator report                                                |

The protocols that carry the key are RFC-0975's, and they have their own guide:
`docs/07-developers/key-travel-implementation-guide.md`.

---

## The substrate

### Where the code lives

```
crates/octo-ident/src/
├── lib.rs                  # the new types: DerivedIdentity, AuthenticatedIdentity,
│                           #   IdentityProof, ProofPurpose, ProofContext
├── did_forms.rs            # canonical_did_from_key, signature_did_from_key (unchanged)
├── registry.rs             # the registry's write path takes the key (RFC-0975's artifacts phase)
└── signable_prefix.rs      # the DCS canonicalizer, called by path — the pattern to copy

crates/octo-cap-macaroon/src/
├── signer.rs               # CapabilitySigner::did() -> Option<WireDid>
└── token.rs                # the token's holder_pub / holder_sig (RFC-0975's mint phase)

crates/octo-wallet/src/
└── identity_record.rs      # the local Did(String) wrapper is retired
```

### The types

```rust
/// A holder's identity: a public key and the canonical DID derived from it.
///
/// The DID is **not** a field a caller can set. It is computed from the key
/// at construction, so a `DerivedIdentity` cannot carry a DID that
/// contradicts its key, and there is no code path that builds one from a
/// string.
pub struct DerivedIdentity {
    public_key: [u8; 32],
    did: WireDid,
}

/// An identity whose holder proved possession of the key, in one context.
pub struct AuthenticatedIdentity {
    identity: DerivedIdentity,
    proof: IdentityProof,
}
```

The construction is one call, and the substrate already has the function it needs:

```rust
impl DerivedIdentity {
    /// Derive the identity from a holder's public key.
    pub fn from_public_key(public_key: [u8; 32]) -> Self {
        Self {
            did: octo_ident::did_forms::canonical_did_from_key(&public_key),
            public_key,
        }
    }
}
```

`canonical_did_from_key` in `crates/octo-ident/src/did_forms.rs` is RFC-0873 §A1's
derivation — one BLAKE3 hash and one base58btc encode — and this RFC does not change
it. The change is that the DID is now **computed inside the type** rather than
supplied beside it.

**There is no `from_did`.** Not as a convenience, not as a `TryFrom<String>`, not as a
`From<WireDid>`. A canonical DID is a hash and cannot yield the key it was minted from,
so such a constructor could only ever produce an identity whose DID contradicts its
key, and the type's whole value is that it cannot.

#### Why there are two types

`DerivedIdentity` says "this DID is the canonical DID of this key". A public key is
public, so anyone can say that about anyone. `AuthenticatedIdentity` says "the presenter
holds that key", and only a verified proof produces one.

```rust
impl DerivedIdentity {
    pub fn authenticate(
        &self,
        purpose: ProofPurpose,
        context: &ProofContext,
        proof: &IdentityProof,
    ) -> Result<AuthenticatedIdentity, IdentityError> {
        // The body is RECOMPUTED here, from the purpose, the context and
        // this identity. A caller cannot supply the bytes that are verified.
        let body = identity_proof_body(purpose, context, self);
        octo_ident::verify_with(proof.algorithm, &self.public_key, &body, &proof.signature)?;
        Ok(AuthenticatedIdentity { identity: self.clone(), proof: proof.clone() })
    }
}
```

The recomputation is the point. A `verify(body)` that takes the bytes from the caller
verifies a message the caller chose, which is not a possession proof.

### The canonical body

The body is **DCS** — RFC-0126 Part 3 — and not JSON. RFC-0126 §JSON Allowed Contexts
forbids JSON in cryptographic proofs, and the substrate's canonicalizer for signed bytes
is the DCS function that `crates/octo-ident/src/signable_prefix.rs` already calls by
path:

```rust
use octo_determin::dcs::{dcs_serialize_bytes, dcs_serialize_string, dcs_serialize_struct};
use octo_ident::{AlgorithmId, DerivedIdentity, ProofContext, ProofPurpose};

pub fn identity_proof_body(
    purpose: &ProofPurpose,
    context: &ProofContext,
    identity: &DerivedIdentity,
    algorithm: AlgorithmId,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"cipherocto/identity-proof/v1");
    out.extend_from_slice(algorithm.as_bytes()); // the algorithm is IN the bytes
    // The values are OWNED here and borrowed afterwards: dcs_serialize_bytes
    // and dcs_serialize_string return a Result, and a borrowed temporary
    // would not outlive the statement that borrows it.
    let fields: Vec<(u32, Vec<u8>)> = vec![
        (0, dcs_serialize_bytes(purpose.as_bytes()).unwrap_or_default()),
        (1, dcs_serialize_bytes(context.digest()).unwrap_or_default()),
        (2, dcs_serialize_string(identity.did().as_str()).unwrap_or_default()),
        (3, dcs_serialize_bytes(identity.public_key()).unwrap_or_default()),
    ];
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    // RFC-0130 Amendment 2: the serializer refuses an identifier above 65535,
    // so it returns a Result and the caller has to hold the refusal.
    out.extend_from_slice(
        &dcs_serialize_struct(&borrowed)
            .expect("RFC-0130: the derived-identity body uses field identifiers 0..=3"),
    );
    out
}
```

Four things to get right, each of which is a defect if it is missed:

1. **The algorithm is inside the signed bytes.** A verifier that dispatches on an
   algorithm the signature does not commit to is verifying a signature under an
   algorithm the signer did not choose. This is the gap mission `0009-e10` closed for
   the macaroon, and this RFC must not reopen it.
2. **The context is the request's digest**, computed over the request's fields
   **excluding the proof itself** — a body cannot contain its own digest.
3. **There is no epoch and no timestamp.** The tree has no authority epoch for an
   identity, and the only `Epoch` it has is the governance-pulse counter of RFC-0105,
   which is clock-derived. A proof's lifetime is its context.
4. **The DCS field identifiers ascend in declaration order**, so this body's
   identifiers are `0, 1, 2, 3` in the order the fields are written. The corpus
   does not settle the general wire order — RFC-0126 §Struct says a struct's
   fields are serialized in declared order, and RFC-0127 §Change 13 says the
   wire order is strictly ascending field-identifier order — and the two agree
   for this body because its identifiers ascend. RFC-0130 §Amendment 3 says so
   too, and declines to decide the general question.

### The by-key echo test

A protocol that keeps an asserted identity field for compatibility must refuse a value
that does not name the key it was given — and the refusal is **by key**, because the
canonical form and the signature form are two spellings of one key:

```rust
/// Does this asserted value name this key?
pub fn echo_names_this_key(echo: &str, key: &[u8; 32]) -> bool {
    let canonical = octo_ident::did_forms::canonical_did_from_key(key);
    let signature = octo_ident::did_forms::signature_did_from_key(key);
    echo == canonical.as_str() || echo == signature.as_str()
}
```

Both spellings come from `crates/octo-ident/src/did_forms.rs`. Anything else — the
legacy hex spelling, a scoped DID, a string that is not a DID — does not name the key
and is refused.

A string comparison would refuse a holder as "disagreeing" when the two values name one
key, and the refusal would be a refusal of the **wrong thing**: the holder did nothing
wrong, the spelling did. A refusal that cannot be told apart from an attack is a
refusal that trains the operator to ignore refusals.

### The signer trait's amendment

`CapabilitySigner::did()` in `crates/octo-cap-macaroon/src/signer.rs` returns a
`String`, and for a key that is not 32 bytes wide it returns the **fallback** DID — a
hex form that names a key that has no canonical DID form. RFC-0976 Rule G3 retires the
fallback, and the trait is amended with it:

```rust
fn did(&self) -> Option<WireDid>;
```

The change from `String` to `Option<WireDid>` is the most expensive part of this
migration, and it is the point of the exercise. **Every consumer of `signer.did()` must
now handle the case where a signer has no identity**, and each of them is a site that
was previously comparing a value that was never an identity.

The alternative — keeping `String` and returning an empty string — is the same defect
in a worse disguise: an empty string is a DID that parses as nothing and compares
unequal to everything.

**The scope is the DID derivation.** An algorithm with a different key width (the
STARK-Schnorr prover key) is not a holder identity and keeps its own verification path.
RFC-0009's model of one identity under several algorithms is unaffected.

### Retiring the wallet's `Did(String)` wrapper

`crates/octo-wallet/src/identity_record.rs` carries a local `pub struct Did(pub String)`
— a string with no derivation invariant. It can hold anything, and nothing in the type
says the value names the key it was minted from.

It is the **third** identity type the tree would otherwise carry, and a third type is a
third spelling. Rule G2 retires it: replace it with the substrate's `WireDid`, and move
its call sites to the derived identity.

### The test vectors

| Vector      | What it pins                                                              |
| ----------- | ------------------------------------------------------------------------- |
| `TV-0976-1` | the derived identity holds the same DID as RFC-0873's vector for that key |
| `TV-0976-2` | there is no constructor that takes a DID string                           |
| `TV-0976-3` | a proof made for one context does not verify in another                   |
| `TV-0976-4` | a key of another width has no identity, and `did()` returns `None` for it |
| `TV-0976-5` | the unverified marker survives a reopen                                   |
| `TV-0976-6` | the proof body's **expected bytes**                                       |
| `TV-0976-7` | the gate rejects an asserted identity field                               |

`TV-0976-6` pins the **bytes**, not merely the properties. A vector that pins the
properties lets a second implementation that "also uses DCS" but orders its fields
differently pass.

---

## The gate

### What it is

`scripts/lint-asserted-identity.py` scans every workspace member's protocol schema
types for a field that carries a DID as a string on an **input** type, and fails the
build on any that is not in the reviewed exception list or the baseline.

```bash
python3 scripts/lint-asserted-identity.py                 # the gate
python3 scripts/lint-asserted-identity.py --list-exemptions
python3 scripts/lint-asserted-identity.py --write-baseline # shrink the baseline
```

The CI step is in `.github/workflows/lint.yml`.

### The three data files

| File                                             | What it holds                                                                       |
| ------------------------------------------------ | ----------------------------------------------------------------------------------- |
| `scripts/lint-asserted-identity-exemptions.toml` | the **permanent** exceptions, the reviewed amnesty records, and the reason for each |
| `scripts/lint-asserted-identity-baseline.txt`    | the tree's **current** inventory — the sites RFC-0975's missions migrate            |
| `scripts/lint-asserted-identity.py`              | the gate itself                                                                     |

### The baseline may only shrink

This is the property that keeps the gate a check rather than a census.

- A **new** finding is not absorbed by rewriting the baseline. `--write-baseline`
  **refuses** to widen it and says which findings need an amnesty.
- A **new** entry requires an **amnesty record** in the exception file, with the same
  discipline as an exemption: a reason, a reviewer and a date.
- A **stale** entry — a finding that disappeared because its migration landed —
  **fails** the build, so the baseline cannot rot into a permanent amnesty.

So the baseline shrinks as RFC-0975's migrations land, and every removal is forced by
the build rather than by good intentions.

### Adding an exemption

Only two classes are sanctioned:

```toml
[[exemption]]
file = "crates/octo-protocol/src/envelope.rs"
field = "NodeEnvelope::from_did"
reason = "RFC-0976 Rule G6: an envelope's signer field is a signed artifact and cannot be re-signed; it is compared against the identity derived from the signer's key, never stored as an identity."
reviewer = "@mmacedoeu"
reviewed_on = "2026-11-27"
```

**Rule G6** — an envelope's signature-form signer field. A signed artifact cannot be
re-signed.

**Rule G9** — a DID carried as a **subject**: the target of a lookup, the subject of a
query. The caller's own identity comes from the envelope's signature, and the subject is
never used as the actor's identity.

The key is `(file, Struct::field)`, so a file that holds an input type **and** a record
can exempt one and not the other.

**An exemption without a reviewer is a finding**, and the gate reports it. A reason
that is merely plausible is not a reason: the two reasons the tree already had were
factually false — one claimed a handler derived an identity it does not derive, the
other claimed a record was a signed artifact when it carries no signature field at all.

### What the gate sees

| Site                                      | How it is caught                                               |
| ----------------------------------------- | -------------------------------------------------------------- |
| a named field typed `String` on an input  | the field's name and its type                                  |
| a **tuple struct**'s field                | the scanner reads positional fields                            |
| `WireDid`, `Did`, `HolderDid`, `OwnerDid` | the tree's own string-carrying wrappers                        |
| a field named for an identity             | `owner`, `holder`, `principal`, `audience`, `account`, `actor` |
| any field ending in `_did`                | the substrate's naming convention                              |

**What it does not see**, and the RFC says so rather than claiming completeness: an
identity held in a `Vec<u8>`, in a map, or in a `serde_json::Value`; a field whose name
does not name an identity; a type the scanner does not know.

A name that fits two meanings is **not** on the list: `subject` is a claim's subject in
the reputation anchor and a group title in the WhatsApp adapter, and a name that cannot
discriminate cannot be a signal.

### The scope is derived, not written out

The gate reads the workspace manifest's member globs and its path dependencies, so a
new member is scanned from the day it lands. A hand-written list of directories would
be a gate with a hole in it that opens the next time a crate is added.

---

## The marker

A stored identity that no key can re-derive is **marked, kept and reported**. It is
never destroyed: a doubt about a spelling is not a licence to destroy a balance.

```rust
pub struct UnverifiedIdentity {
    pub artifact: String,
    pub record_id: String,
    pub stored_identity: String,
    pub reason: UnverifiedReason,
    pub observed_at_unix_ms: i64,
}
```

The three reasons are distinguished because they are different problems with different
remedies:

| Reason              | What it means                                                  | What fixes it            |
| ------------------- | -------------------------------------------------------------- | ------------------------ |
| `NoKeyAvailable`    | nothing to re-derive with, and nothing wrong                   | the key arrives          |
| `ContradictsItsKey` | the key was available and the identity does not derive from it | adjudication             |
| `RetiredSpelling`   | the value is a spelling the artifact has migrated past         | the artifact's migration |

A marked record is **excluded from the verified aggregate**, and the total it holds is
reported separately. Folding it into the aggregate is how a doubt disappears.

**This is inert today.** The tree is pre-production: there is no stored DID and no
artifact holding an identity, so the marker has nothing to mark. It is built now, with
the classification decided, so that the first data is handled by a rule rather than by
an improvisation.

---

## What must not happen

**Do not add a `from_did` "for convenience".** That constructor is the whole defect.

**Do not fabricate an identity for a key of another width.** Return `None`.

**Do not widen the baseline to make the build green.** That is the one move that turns
the gate into decoration. The amnesty record is the path, and it is reviewed.

**Do not exempt a field because it is inconvenient.** The two sanctioned classes are
narrow, and a field that is neither is a finding whose fix is a redesign of the
protocol that carries it.

**Do not put a clock in the proof.** No epoch, no timestamp. The context is the
lifetime.
