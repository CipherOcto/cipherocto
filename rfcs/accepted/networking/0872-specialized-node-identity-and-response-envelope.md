# RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope

> **Status:** Accepted (2026-11-14) — converged after 7-round adversarial review (R1–R7; R7 DRY). All required BLUEPRINT §RFC Process sections present (§Roles and Authorities with a Role/Authority Coverage Table, §Specification, §Lifecycle Requirements, §Determinism Requirements, §RFC-0008 Execution Class Mapping, §Error Handling, §Implicit Assumptions Audit, §Security Considerations, §Adversary Analysis A1–A7, §Compatibility, §Test Vectors TV1–TV5, §Alternatives Considered, §Implementation Phases 1–3, §Future Work, §Version History, §Related RFCs).
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §RFC Process. RFC-0872 converged in R1–R7 (2026-11-14); review artifacts under `docs/reviews/`.

## Status

Accepted (2026-11-14) — promoted from Draft after 7-round adversarial review per BLUEPRINT §RFC Process (R7 = DRY). 51 findings across rounds 1–6, all closed; the round-7 re-read produced no new finding. Cross-RFC Consistency Checklist verified: shared types (the three identity representations and the response-kind pairing are the only new types, and none collides with an existing RFC's type), token economics (not applicable — this RFC grants no authority, consumes no stake, and touches no token), execution class mapping (§RFC-0008 Execution Class Mapping, all entries deterministic), dependency graph (RFC-0010, RFC-0871 — acyclic), prerequisite alignment (mission `0872a` requires exactly RFC-0872, RFC-0010 and RFC-0871), section references (all § citations resolve — `scripts/lint_section_cites.sh` clean), roles and authorities (§Roles and Authorities, every role with a stable identifier, scope and lifecycle), implicit assumptions (§Implicit Assumptions Audit, with the two new assumptions tracked), adversary analysis (§Adversary Analysis, A1–A7 decision table, no unresolved CRITICAL finding), lifecycle requirements (§Lifecycle Requirements, peer-cache state machine plus the dispatcher's two caches). Implementation mission `0872a` opened in `missions/open/`.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

RFC-0871 defines the `NodeEnvelope` that every specialized node speaks, but it
leaves two things unspecified that the envelope cannot be built or verified
without: **which DID form each identity-bearing field carries**, and **what a
response envelope is**. This RFC names the three identity forms a specialized
node holds, states which field carries which form, defines the join between
them and the direction it runs, and specifies the response envelope contract —
recipient, nonce, expiry, authorization, and payload kind — as the
construction rules a responder MUST follow when it answers a request
envelope.

RFC-0871's `from_did` and `Authorization::Signature.signer_did` were documented
to carry the RFC-0010 canonical DID — a form that does not work:
`verify_authorization_signature` decodes those 32 bytes and uses them **as the
Ed25519 verifying key**, and the canonical DID's 32 bytes are
the mint of that key (RFC-0010 §Algorithms `mint`), which is not a key. The working form is the raw
public key, which is not the RFC-0010 canonical DID, and which is
syntactically indistinguishable from it. RFC-0871 version 1.4 corrected its own
doc comments to match the implementation; this RFC is the normative rule they
now point at, and it replaces "the documentation is wrong" with a rule.

## Dependencies

**Requires:**

- RFC-0010 (Process): Canonical DID Codec — the canonical DID form and its derivation
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope this RFC refines

**Optional:**

- RFC-0870 (Networking): Distributed Quota Router Network — the mesh that caches announces by node id
- RFC-0863 (Networking): General-Purpose Network Integration — the transport the response envelope travels over

**Substrate dependency (not an RFC):** the response envelope is carried by
`octo-transport`'s request/response substrate — `request_response` /
`register_response_handler` / `dispatch_response` — which already exists and
already correlates by the request's envelope id (Rule G5.7). This RFC does
not change it, but a response envelope is undeliverable without it, so it is
named here rather than left implicit.

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles)
> 2. All "Requires" RFCs MUST be listed as mission prerequisites
> 3. Optional dependencies MUST be documented separately from required
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted

## Design Goals

| Goal | Target | Metric                                                                            |
| ---- | ------ | --------------------------------------------------------------------------------- |
| G1   | 100%   | Identity-bearing envelope fields with exactly one specified form                  |
| G2   | 100%   | Node types constructible from an announce alone, with no out-of-band knowledge    |
| G3   | 100%   | Response envelopes constructible from a request envelope alone, deterministically |
| G4   | 0      | Fields whose documented semantics contradict their implementation                 |

G1 is measured by the field→form table: every identity-bearing field of
`NodeEnvelope`, `Authorization`, `RecipientRef` and the announce body appears
exactly once in it. G2 is measured by the A4 derivation being local — no
network exchange is needed to turn a cached announce into a usable address.
G3 is measured by TV-0872-4, which reproduces a response envelope byte-exactly
from a request envelope and a responder key. G4 is measured against the
documents that state those semantics: the contradiction this RFC exists to fix
lived in RFC-0871 §Data Structures, §Algorithms and §Design Goals, and
RFC-0871 version 1.4 amended all three. What G4 still waits on is the
code-side half — the doc comments in `crates/octo-protocol` — and this RFC's
own acceptance (Phase 1 of §Implementation Phases).

## Motivation

### The field that is documented one way and implemented another

RFC-0871 §Data Structures declares `NodeEnvelope.from_did` to be the _sender
canonical DID_, "validated via `octo_ident::CanonicalCodec::parse()`", and
declares `Authorization::Signature.signer_did` to be "DID of the signer (must
canonical-form per RFC-0010)".

> **Dating this contradiction.** The three sites above are quoted as they
> stood in RFC-0871 version 1.3. RFC-0871 version 1.4 amended all three —
> §Data Structures, §Algorithms and §Design Goals — to state the form this
> RFC assigns, so the specification now matches the implementation. What
> remains open is the wire-format question (Future Work F1), not the
> documentation.

The implementation does not accept the canonical form. `verify_authorization_signature`
base58-decodes the `signer_did` payload and passes those 32 bytes to
`octo_algo_ed25519::verify_dispatch` **as the verifying key**:

```rust
// crates/octo-protocol/src/authorization.rs
let pk_bytes = bs58::decode(suffix).into_vec()?;
if pk_bytes.len() != 32 { /* reject */ }
octo_algo_ed25519::verify_dispatch(algorithm, &pk_arr, msg, &sig_bytes.0)
```

The RFC-0010 canonical DID's 32 bytes are the mint of `pk` (RFC-0010 §Algorithms
`mint`) — a hash, not a key. A signature made by a node that followed its own
documentation therefore fails to verify, and the reason is not legible from
the error: the failure is "signature verify: …", not "wrong DID form".

Every node in the tree resolves this by carrying the **raw public key** in
`from_did` and `signer_did`. That is a de-facto convention, enforced nowhere,
documented backwards.

### The two forms are syntactically identical

RFC-0010 §Algorithms `mint` derives the canonical DID, and `raw_to_wire`
renders it as `did:octo:z<base58btc>`. The raw public key renders as
`did:octo:z<base58btc(pk)>` — the same prefix, and both payloads are 32 bytes,
so both encode to 42–44 base58btc characters.

`CanonicalCodec::parse` accepts any `did:octo:z` suffix of 43–44 characters
and returns it unchanged. A receiver therefore **cannot** tell which form it
holds from the bytes, and `validate_canonical_did` cannot either. The form is
determined by the field it appears in — and no document says which field means
which.

### Discovery and addressing do not join

The announce body advertises `node_id`, the raw 32-byte public key. The quota
router's peer cache is keyed on `node_id`. Mesh addressing, meanwhile, is
`RecipientRef::Domain(WireDid)` — a DID, in a form RFC-0871 does not specify,
in a namespace that is not derived from the node id by any stated rule.

RFC-0871 §Test Vectors TV5 says that after a wallet announces, a subsequent
`WALLET_SIGN_ED25519` envelope "can be addressed via `RecipientRef::Domain(wallet_did)`".
A peer that learned the wallet only from its announce holds the wallet's
`node_id`; it can compute the wallet's canonical DID, because the canonical DID
is a deterministic function of the public key. That join works — in that one
direction, for that one derivation, and nowhere in the RFCs.

The reverse does not work and cannot: the canonical DID is a hash, so a peer
holding only a canonical DID cannot recover a node id, and therefore cannot
verify that node's signatures, whose verifying key _is_ the node id.

### The response envelope is promised and never built

RFC-0871 §Lifecycle Requirements sketches a `SpecializedNode` trait whose
handler returns a response envelope:

```rust
// crates/octo-protocol/src/node.rs
async fn handle_payload(
    &self,
    envelope: &crate::NodeEnvelope,
    payload: &[u8],
) -> Result<crate::NodeEnvelope, ProtocolError>;
```

No node type implements that trait, and nothing in the tree constructs such an
envelope. What the wallet node actually returns is a `HandlerOutput` — a
response _body_, a response payload _kind_, and a note — and the transport
decides what to do with it. The response's recipient, nonce, expiry,
authorization, and payload kind are all unspecified. So the trait is a promise
about an envelope that has no construction rule, and a node type that
implemented it today would have to invent one.

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer):** Every actor that affects correctness, security, accountability, or consensus MUST be named with a stable identifier, a defined authority scope, and a typed lifecycle. Inference is a defect. Cross-reference: BLUEPRINT.md "Human vs Agent Roles" table.

1. **Roles**

   - **Announcing Node** — a specialized node that broadcasts its announce.
     Base capability: read the mesh shared secret, sign with its identity
     key. Assumed by: every node type that implements RFC-0871. Revoked by:
     key rotation, or leaving the mesh.
   - **Discovering Peer** — a node that caches an announce and learns a
     peer's node id and served payload kinds. Base capability: read the
     announce, verify its HMAC. Assumed by: any node that maintains a peer
     cache. Revoked by: cache expiry (24 hours per RFC-0871 §Test Vectors TV5).
   - **Requesting Node** — a node that sends a request envelope and awaits a
     response. Base capability: address a peer by node id or domain. Assumed
     by: the request side of every request/response payload kind. Revoked by:
     request timeout.
   - **Responding Node** — a node that answers a request envelope. Base
     capability: sign a response. Assumed by: the response side of every
     request/response payload kind. Revoked by: request expiry.
   - **Mesh Router** — a node that forwards envelopes between peers.
     Base capability: read the envelope, select a next hop. Assumed by: the
     quota router. Revoked by: route withdrawal.

2. **Authorities**

   - **Announcing a role** — the announce HMAC, keyed by the mesh network
     key derived from the shared secret. Scope: write to the peer cache.
     Expiry: 24 hours. Audit trail: the announce itself.
   - **Answering a request** — the response envelope's signature
     authorization, over the response's own envelope id. Scope: the response
     body. Expiry: the response envelope's TTL. Audit trail: the response
     envelope.
   - **Addressing a domain** — none. A `RecipientRef::Domain` fan-out is
     not an authority grant; the request's own authorizations govern what
     the recipient may do.

3. **Role transitions**

   - A node transitions from _unannounced_ to _announced_ when it broadcasts
     its announce. Deterministic given the shared secret; side effect: peers
     may cache it. No signing requirement beyond the announce HMAC.
   - A cached peer transitions from _known_ to _stale_ 24 hours after its
     announce's timestamp. Deterministic; side effect: the cache entry is
     dropped. No signing requirement.
   - A node transitions from _announced_ to _withdrawn_ when it broadcasts a
     withdraw. Deterministic; side effect: peers drop the cache entry.

4. **Out-of-scope roles**

   - **Identity provider.** This RFC does not define how an identity key is
     provisioned, rotated, or revoked; it defines only which form of a node's
     identity travels in which field. Key lifecycle remains RFC-0009's.
   - **Key custody.** Whether the identity key lives in an HSM, a software
     wallet, or a remote signer is out of scope; the response envelope's
     signature requirement is the same either way.
   - **Domain governance.** Which node may claim a given domain DID is out of
     scope. This RFC defines the _form_ of a domain DID, not who may hold it.

### Role/Authority Coverage Table

| Role             | Identifier                         | Authority Scope  | Lifecycle                                                | Source/Ref                                     |
| ---------------- | ---------------------------------- | ---------------- | -------------------------------------------------------- | ---------------------------------------------- |
| Announcing Node  | `NodeId` (32-byte public key)      | write (announce) | stateless per broadcast; key rotation is a new node id   | RFC-0871 §Node Role, RFC-0872 §Data Structures |
| Discovering Peer | peer-cache entry keyed by `NodeId` | read (cache)     | known → stale after 24h → dropped                        | RFC-0871 §Test Vectors TV5                     |
| Requesting Node  | its own node id (32-byte key)      | request          | stateless per envelope; request TTL bounds the exchange  | RFC-0871 §Data Structures, RFC-0872 A1         |
| Responding Node  | responder's `NodeId`               | answer           | stateless per envelope; response TTL bounds the exchange | RFC-0872 §Algorithms                           |
| Mesh Router      | router node id                     | forward          | stateless per envelope; route withdrawal removes the hop | RFC-0870                                       |

All five roles are stateless per exchange. The only stateful object in scope is
the peer cache entry, whose lifecycle (known → stale → dropped) is specified in
§Lifecycle Requirements.

## Specification

### System Architecture

```mermaid
graph TB
    subgraph Identity["Identity forms (RFC-0872)"]
        PK["public key (32 bytes)"]
        NID["NodeId — raw public key"]
        SID["signature-form DID<br/>did:octo:z base58btc pk"]
        CID["canonical DID<br/>RFC-0010 mint"]
        PK --> NID
        PK --> SID
        PK --> CID
    end

    subgraph Wire["Envelope fields"]
        FD["from_did"]
        SD["signer_did"]
        RD["RecipientRef::Domain"]
        AN["announce node_id"]
        FD --> SID
        SD --> SID
        RD --> CID
        AN --> NID
    end

    NID -.->|"A4: forward join"| CID
    NID -.->|"A4: forward join"| SID
    SID -.->|"A4: reverse (exact inverse of A3)"| NID
```

The diagram is the whole point of this RFC: **one key, three representations,
and a fixed field→form assignment.** The `NID → CID` edge is one-way: the
canonical DID is a hash, so it cannot be inverted to a node id, and therefore
cannot be used to verify a signature. The `SID → NID` edge goes the other way
and _is_ invertible, because the signature form encodes the key itself. That
asymmetry is what makes the response envelope's recipient recoverable (A4
reverse, Rule G5.1) while a canonical DID alone is not.

### Data Structures

The three representations, named. This is a closed set — protocol-level
representations of one identity, not an extension surface — so an enumeration
is the honest representation. Two of the three are DID forms; the first is
the raw key and carries no DID syntax at all, which is why the enum's name is
"form" and not "did form".

```rust
/// The three representations a specialized node's identity takes on the wire.
///
/// Closed set: these are protocol-level representations of one identity, not
/// an extension surface. RFC-0872 §Alternatives Considered records why a
/// typed-discriminator escape hatch is not offered here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdentityForm {
    /// The raw 32-byte public key. **Not a DID** — it carries no `did:octo:z`
    /// prefix and no encoding.
    ///
    /// Carried by the announce body (`node_id`) and by
    /// `RecipientRef::Direct`, both of which are raw `[u8; 32]` slots.
    NodeId,
    /// `did:octo:z<base58btc(public_key)>`.
    ///
    /// Carried by every field whose meaning is "who signed this", because
    /// the verifying key is recovered from these bytes directly.
    SignatureDid,
    /// The RFC-0010 canonical DID (RFC-0010 §Algorithms `mint`).
    ///
    /// Carried by every field whose meaning is "which domain", and by the
    /// operator-facing identity a CLI or log renders.
    CanonicalDid,
}
```

The field→form assignment, normatively. The first column of the "Form"
column names the `IdentityForm` variant; the variant is the machine-readable
form of this table and the two MUST agree.

| Field                                              | Form                                                                                                          | Derivation                                                                                          | Rationale                                                                                                                                           |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `NodeEnvelope.from_did`                            | `IdentityForm::SignatureDid` (default); `IdentityForm::CanonicalDid` for an RFC-0979 operational-key envelope | `base58btc(public_key)`, or RFC-0010 §Algorithms `mint` + `raw_to_wire` in the operational-key case | The signature is verified against the key recovered from `signer_did`; an operational-key envelope names the identity here (Rule G1.2's exception). |
| `Authorization::Signature.signer_did`              | `IdentityForm::SignatureDid`                                                                                  | `base58btc(public_key)`                                                                             | Same: the verifying key is recovered from this field.                                                                                               |
| `RecipientRef::Direct`                             | `IdentityForm::NodeId`                                                                                        | raw 32 bytes                                                                                        | Addressing a specific node needs the key, not a name.                                                                                               |
| `RecipientRef::Domain`                             | `IdentityForm::CanonicalDid`                                                                                  | RFC-0010 §Algorithms `mint` + `raw_to_wire`                                                         | A domain is a _name_. The hash form is the name.                                                                                                    |
| `RouterAnnouncePayload.node_id`                    | `IdentityForm::NodeId`                                                                                        | raw 32 bytes                                                                                        | The announce advertises the key so a peer can verify the peer's signatures.                                                                         |
| `RouterAnnouncePayload.served_payload_kinds`       | —                                                                                                             | —                                                                                                   | Not an identity.                                                                                                                                    |
| Operator-facing identity (CLI, logs, operator UIs) | `IdentityForm::CanonicalDid`                                                                                  | RFC-0010 §Algorithms `mint` + `raw_to_wire`                                                         | The human-facing form.                                                                                                                              |

**Rule G1.1.** A receiver MUST NOT assume that a DID it receives is in the form
the field it appeared in requires; it MUST interpret the bytes according to the
field's rule above. `CanonicalCodec::parse` accepts both DID forms and
therefore cannot distinguish them — the field is the only disambiguator.

**Rule G1.2 (conformance, not detection).** A node MUST NOT put the canonical
DID in `from_did` or in `signer_did`. A node that does produces an envelope
whose signature cannot be verified by any conforming receiver.

**Exception — an operational-key envelope (RFC-0979).** When
`Authorization::Signature.signer_did` names an unrevoked verification method of
the identity named by `from_did` (RFC-0979 R7, RFC-0983), `from_did` names that
identity (its RFC-0010 canonical DID, or the signature-form spelling of the
same root key) and `signer_did` carries the operational key's signature-form
DID. The signature is still verified against the key recovered from
`signer_did`, and the dispatcher binds that key to the identity's document.
Rule G1.2's prohibition is a same-key conformance rule and does not apply to
this case. This is the amendment RFC-0979 Q8 records.

Two consequences follow from the two forms being syntactically identical, and
this RFC is explicit about both:

- **What is detectable.** A DID in `from_did` or `signer_did` that does not
  carry the `did:octo:z` prefix, or whose payload does not decode to exactly
  32 bytes, MUST be rejected with `ProtocolError::InvalidDid`.
- **What is not detectable.** A canonical DID presented where a signature form
  is required is a well-formed 42–44 character `did:octo:z` payload, exactly
  like a signature-form DID. **No implementation can distinguish the two from
  the bytes**, so the failure surfaces as a signature-verification failure,
  not as a form diagnostic. This RFC does not require a diagnostic that
  cannot exist; the wire-format change that would make one possible is
  Future Work F1.

**Rule G1.3 (field binding).** Every identity-bearing field is bound to
exactly one `IdentityForm` variant, as given by the field→form table. A
change to that table is a change to this RFC.

### Algorithms

**A1 — Node id from a public key** (`IdentityForm::NodeId`).

```
node_id = public_key                                     // 32 bytes, verbatim
```

No truncation, no hashing. The node id _is_ the key, so that a peer that
caches a node id can verify that node's signatures without a second round trip.

**A2 — Canonical DID from a public key** (`IdentityForm::CanonicalDid`).

```
canonical_did = CanonicalCodec::raw_to_wire(CanonicalCodec::mint(public_key))
```

RFC-0010 §Algorithms `mint` followed by §Algorithms `raw_to_wire`. `raw_to_wire`
encodes the 32-byte hash only — the 20-byte version discriminator is not on
the wire — so the canonical DID's payload is 32 bytes and its encoding is
42–44 base58btc characters, the same as A3.

**A3 — Signature-form DID from a public key** (`IdentityForm::SignatureDid`).

```
signature_did = "did:octo:z" || base58btc(public_key)
```

**A4 — The join, in both directions.**

Forward (total, deterministic):

```
Given a node_id (32 bytes):
    signature_did = A3(node_id)                          // IdentityForm::SignatureDid
    canonical_did = A2(node_id)                         // IdentityForm::CanonicalDid
```

Reverse:

- **Signature-form DID → node id: defined.** `node_id = base58btc_decode(suffix)`,
  where `suffix` is the `did:octo:z` suffix. This is the exact inverse of A3,
  and it is total: it yields the same 32 bytes A3 encoded.
- **Canonical DID → node id: not defined, and not computable.** The canonical
  DID is a hash, so no inverse exists.

Consequently:

- A peer that learned a node id may address that node by `RecipientRef::Direct(node_id)`
  and may verify that node's signatures.
- A peer that learned a signature-form DID may recover the node id and do
  both of those things. **This is the recovery path A5 depends on.**
- A peer that learned only a canonical DID may **not** verify that node's
  signatures, and MUST NOT treat a canonical DID as a node id.
- A peer MUST key its cache on the node id, not on a DID, so that the cache
  and the signature verifier agree on the same 32 bytes.

**A5 — Response envelope construction.**

A response envelope is built in **two phases**. The phase separation is not
presentational: the envelope id is computed over an envelope whose
`authorization` is cleared (RFC-0871 §Algorithms), so the envelope that is
signed is not the envelope that is hashed. A responder that tries to do this in
one pass produces an id no verifier can reproduce.

_Phase 1 — assemble the unsigned response._

Given a request envelope `req`, a response body `body`, and a response payload
kind `kind` (A6):

```
response.to_node_id         = RecipientRef::Direct(node_id_of(req.from_did))   // A4, reverse
response.from_did           = responder's signature-form DID                  // A3
response.payload_kind       = kind
response.payload            = body
response.nonce              = response_nonce(responder_node_id, req, kind, body)   // below
response.expires_at_unix_ms = responder_clock.now_unix_ms() + ttl_ms
response.authorization      = []                                              // empty in phase 1
response.version_tag        = VERSION_TAG_V2
response.envelope_id        = compute_envelope_id(response)                   // RFC-0871 §Algorithms
```

`compute_envelope_id` zeroes `envelope_id` and clears `authorization` before
hashing, so phase 1's empty `authorization` is what makes the id reproducible.

_Phase 2 — authorize the response._

```
preimage  = signature_preimage(response.envelope_id, response.from_did, response.payload)
signature = responder_signs(preimage)
response.authorization = [Authorization::Signature { signer_did: response.from_did, sig: signature }]
```

The envelope id is **not** recomputed in phase 2. Adding the authorization
does not change the id, because `compute_envelope_id` excludes the
authorization field; the id computed in phase 1 is the id the response
carries, and it is the id the signature covers.

with `ttl_ms` bounded by the responder's dispatcher TTL ceiling
(`DispatcherConfig::max_ttl_secs`, default 3600 seconds).

**Response nonce.** The nonce is a 32-byte value, computed with the
domain-separated keyed hash used elsewhere in the envelope:

```
DOMAIN_RESPONSE_NONCE = "OCTO_NODEENVELOPE_V1_RESPONSE_NONCE"

response_nonce = blake3::derive_key(
    DOMAIN_RESPONSE_NONCE,
    responder_node_id || req.envelope_id || response_payload_kind || response_payload
)
```

The inputs are, in order and without any length prefix or separator (the first
three are fixed-width, and the last is the final input, so the concatenation is
unambiguous):

| Input                   | Width    | Meaning                            |
| ----------------------- | -------- | ---------------------------------- |
| `responder_node_id`     | 32 bytes | The responder's identity key (A1). |
| `req.envelope_id`       | 32 bytes | The request's envelope id.         |
| `response_payload_kind` | 16 bytes | The response kind (A6).            |
| `response_payload`      | variable | The response body.                 |

The payload and the payload kind are in the preimage for a specific reason:
without them the nonce of a response depends only on the request and the
responder, so two _different_ answers to the same request would carry the same
nonce — and the requester's dispatcher keys its nonce-reuse check on
`(from_did, nonce)`, so the second answer would be rejected as a nonce reuse.
Binding the nonce to the response content makes the nonce unique per distinct
answer, which is what a nonce is for.

**Two nonce derivations.** RFC-0871 describes the envelope's `nonce` field as a
per-sender counter, derived by `wallet.next_nonce()` on the request path. This
RFC defines a second, content-derived derivation for the response path. The
two do not conflict, but they are not the same rule, and a field with two
derivations is only safe when each path says which one it uses: a **request**
uses RFC-0871's counter; a **response** uses the derivation in this section.

**Rule G5.1 (recipient).** The response is addressed to `RecipientRef::Direct`
of the requester's node id, recovered from `req.from_did` by the A4 reverse
rule. A responder MUST NOT address the response to a domain: a domain fan-out
would deliver one response to every node serving that domain.

**Rule G5.2 (nonce).** The response nonce MUST be computed as in A5, and it
is distinct from the request's nonce: both are 32-byte hash outputs, so a
conforming responder's nonce equals the request's nonce with probability
2⁻²⁵⁶. This is stated as a property, not as a byte-level MUST, because a
hash collision is not something an implementation can rule out — and it is not
something an implementation needs to rule out, because a colliding nonce is
caught by the envelope-id replay defence (Rule G5.5), not by the nonce.

The nonce is deterministic by design: its purpose is _distinctness_ (per
distinct response) and reproducibility, not unpredictability.

**Rule G5.3 (expiry).** The response expiry MUST be computed from the
responder's wall clock and MUST NOT exceed the responder's dispatcher TTL
ceiling. A response with a zero expiry is expired on arrival; a response with
an unbounded expiry is a replay target.

**Rule G5.4 (authorization).** A response MUST carry at least one
authorization. `Authorization::Signature` over the response's own envelope id
is the default. A response that carries no authorization is not a statement by
the responder, and a receiver MUST reject it. A receiver's rejection error is
`ProtocolError::AuthorizationFailed`.

**Rule G5.5 (envelope id).** The response's `envelope_id` MUST be computed
over the response envelope with `authorization` cleared and `envelope_id`
zeroed, per RFC-0871 §Algorithms — that is, in phase 1 of A5, before the
authorization exists. A responder that computes the envelope id after signing
and expects the id to cover the authorization produces an id no verifier can
reproduce.

**A6 — Response payload kind.**

A response MUST carry a payload kind distinct from the request's kind, in the
same RFC namespace as the request kind. The reason is routing: a receiver that
sees `WALLET_SIGN_ED25519` cannot tell a request from an answer to one.

The table below is normative and covers every request kind the mesh serves. The
"Response kind" column names the kind an answer carries; where the registry
already allocates one, the cell says so, because **three response kinds are
already allocated** and this RFC does not re-allocate them:

| Request kind                  | Response kind                          | Status                |
| ----------------------------- | -------------------------------------- | --------------------- |
| `WALLET_SIGN_ED25519`         | `WALLET_SIGN_RESPONSE`                 | to be allocated       |
| `WALLET_MINT_CAPABILITY`      | `WALLET_MINT_RESPONSE`                 | to be allocated       |
| `WALLET_ATTENUATE_CAPABILITY` | `WALLET_ATTENUATE_RESPONSE`            | to be allocated       |
| `WALLET_RESOLVE_DID`          | `WALLET_RESOLVE_RESPONSE`              | to be allocated       |
| `IDENTITY_RESOLVE`            | `IDENTITY_RESOLVE_RESPONSE`            | to be allocated       |
| `IDENTITY_REGISTER`           | `IDENTITY_REGISTER_RESPONSE`           | to be allocated       |
| `IDENTITY_REVOKE`             | `IDENTITY_REVOKE_RESPONSE`             | to be allocated       |
| `IDENTITY_RESOLVE_CHAIN`      | `IDENTITY_RESOLVE_CHAIN_RESPONSE`      | **already allocated** |
| `IDENTITY_RESOLVE_WITH_CHAIN` | `IDENTITY_RESOLVE_WITH_CHAIN_RESPONSE` | to be allocated       |
| `CAPABILITY_ISSUE`            | `CAPABILITY_ISSUE_RESPONSE`            | to be allocated       |
| `CAPABILITY_REVOKE`           | `CAPABILITY_REVOKE_RESPONSE`           | to be allocated       |
| `CAPABILITY_LOOKUP`           | `CAPABILITY_LOOKUP_RESPONSE`           | to be allocated       |
| `REPUTATION_ANCHOR_QUERY`     | `REPUTATION_ANCHOR_RESPONSE`           | to be allocated       |
| `PAID_QUERY_VERIFY`           | `PAID_QUERY_VERIFY_RESPONSE`           | to be allocated       |
| `QUOTA_CAPACITY_REQUEST`      | `QUOTA_CAPACITY_RESPONSE`              | to be allocated       |
| `QUOTA_FORWARD_REQUEST`       | `QUOTA_FORWARD_RESPONSE`               | **already allocated** |

Several kinds in the registry are announcements or gossip rather than
requests, and have no response kind: `QUOTA_ROUTER_ANNOUNCE`,
`QUOTA_ROUTER_WITHDRAW`, `QUOTA_CAPACITY_GOSSIP`, and the four
per-namespace announce kinds
(`WALLET_ANNOUNCE`, `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`,
`CAPABILITY_ANNOUNCE`). An announce is advertised, never answered.

**Rule G5.6 (the receiver must serve the response kind).** A requester that
sends a request kind MUST also serve the matching response kind. The
dispatcher's served-kinds check fails closed — an envelope whose payload kind
is not served is rejected with `ProtocolError::UnknownPayloadKind` — so a
response kind the requester does not serve is undeliverable, however correct
the response is. The rule binds both ends: the responder picks the response
kind from the table, and the requester declares it.

The registry's per-namespace served-kind lists are where the requester's
declaration lives, and they are not uniform: the quota list serves
`QUOTA_FORWARD_RESPONSE` and `QUOTA_FORWARD_REJECT` alongside its request
kinds, while the identity, wallet, capability, reputation and paid-query lists
serve request kinds only. Every one of those lists MUST gain the matching
response kinds, or the responses they are meant to accept are rejected as
unknown payload kinds.

**Rejections.** An answer is not always a body. The registry already
allocates a third kind of outcome — `QUOTA_FORWARD_REJECT` — for a router
that forwards a request it will not serve. This RFC keeps that precedent: a
refusal is carried by a **distinct payload kind**, not by an empty body in the
response kind, so that a receiver can tell "here is your answer" from "here is
my refusal" by kind alone, without inspecting the body. A refusal MUST still
be a well-formed envelope — recipient, expiry, nonce and authorization as in
A5 — because it is a statement by the responder.

**Allocation procedure.** A response kind's UUID is allocated in the **same
RFC namespace and sub-namespace as its request kind**, in the **next free
slot** of that sub-namespace, and is recorded in the payload-kind registry
(`crates/octo-protocol/src/payload_kind.rs`) next to the request kind it
answers. This is the practice the registry already follows: the identity
sub-namespace holds `RESOLVE` at slot `0001` through `IDENTITY_ANNOUNCE` at
slot `0007`, and the quota sub-namespace holds `WITHDRAW` at `0001`,
`CAPACITY_GOSSIP` at `0002`, `CAPACITY_REQUEST` at `0003`,
`FORWARD_REQUEST` at `0010`, `FORWARD_RESPONSE` at `0011` and
`FORWARD_REJECT` at `0012`.

The registry is the single source of truth for the concrete UUIDs; this table
is the single source of truth for the _pairing_. An implementation MUST NOT
invent a response UUID locally: the response kind is part of the wire
contract, and a responder that answers with a locally-chosen UUID is
unroutable. A request kind added later MUST have its response kind added to
this table in the same change, or the node type that serves it has no way to
answer.

**Rule G5.7 (correlation).** A request and its response are correlated by the
**request's** envelope id, not by the response's. The response carries its own
envelope id, computed over its own content as in Rule G5.5, and that id is
what the receiver's replay defence keys on; the correlation is a separate,
transport-level association. `octo-transport`'s request/response substrate
already works this way: the requester registers a pending handler under the
request's envelope id (`request_response(payload, envelope_id, …)`), and the
responder hands the reply back under the same id (`dispatch_response(envelope_id, …)`).
A responder that correlates on the response's own id instead will never match
a pending request.

### Lifecycle Requirements

Two stateful objects are in scope: the peer cache entry, and the receiver's
dispatcher cache (the nonce cache and the envelope-id dedup set). The peer
cache entry's lifecycle is the announce's; the dispatcher cache's lifecycle is
the envelope's.

```mermaid
stateDiagram-v2
    [*] --> Known: announce verified (HMAC ok)
    Known --> Stale: now_ms - announced_at_ms > 24h
    Stale --> [*]: entry dropped
    Known --> Withdrawn: withdraw envelope verified
    Withdrawn --> [*]: entry dropped
```

| From     | To        | Trigger                          | Deterministic? | Side Effects        | Signing       |
| -------- | --------- | -------------------------------- | -------------- | ------------------- | ------------- |
| (absent) | Known     | announce received, HMAC verified | Yes            | cache entry created | announce HMAC |
| Known    | Stale     | `now_ms - announced_at_ms > 24h` | Yes            | entry marked stale  | n/a           |
| Known    | Withdrawn | withdraw received, HMAC verified | Yes            | entry dropped       | withdraw HMAC |
| Stale    | (absent)  | next cache access                | Yes            | entry dropped       | n/a           |

- **Liveness check:** none. A node's liveness is expressed by announce
  refresh, not by a heartbeat.
- **Recovery semantics:** a peer whose announce went stale is treated as
  absent. Re-announcing restores it. A withdraw is not reversible within the
  24-hour window.
- **Time bounds:** minimum announce interval — none specified; maximum
  cache lifetime — 24 hours.

The dispatcher cache has its own lifecycle, and the response rules are where
it bites:

- **Nonce cache.** A nonce is remembered together with the expiry of the
  envelope that carried it, and is evicted once that expiry passes. A
  response's nonce therefore stays in the cache for exactly the response's
  TTL — bounded by the receiver's TTL ceiling, because the dispatcher refuses
  an envelope whose expiry exceeds the ceiling before it records anything.
- **Envelope-id dedup set.** An envelope id is remembered with **no expiry**:
  a replayed response is rejected for the receiver's lifetime. The set grows
  without bound, which the implementation documents as an accepted Phase-1
  limitation with a periodic sweep deferred to the production wiring. This RFC
  does not change it, and states it here because Rule G5.5's replay defence
  depends on it.
- **Response TTL.** The response's own TTL bounds how long its nonce and its
  id are meaningful; a response that arrives after its expiry is rejected as
  expired before the cache is consulted.

### Determinism Requirements

Every step of A1–A6 is deterministic and depends only on its inputs. The
canonical DID, the signature-form DID, the response nonce, and the response
envelope id are all byte-exact functions of their inputs.

The only non-deterministic input is the responder's wall clock, which appears
solely in `expires_at_unix_ms`. That field **is** covered by the response's
signature, transitively: `compute_envelope_id` hashes the envelope with the
expiry field included, and the signature covers the envelope id. A responder
that changes its expiry reading after signing produces an envelope whose id no
verifier can reproduce.

The response nonce is deterministic _and_ content-bound: the same responder
answering the same request with the same body produces the same nonce, and
answering with a different body produces a different nonce.

### RFC-0008 Execution Class Mapping

| Operation                          | Class | Rationale                                                                                                                |
| ---------------------------------- | ----- | ------------------------------------------------------------------------------------------------------------------------ |
| Node id derivation (A1)            | A     | Pure function of the public key.                                                                                         |
| Canonical DID derivation (A2)      | A     | Pure hash; byte-exact across implementations.                                                                            |
| Signature-form DID derivation (A3) | A     | Pure encoding.                                                                                                           |
| Response nonce derivation (A5)     | A     | Pure keyed hash over the responder node id, the request envelope id, the response payload kind and the response payload. |
| Response envelope id (A5)          | A     | BLAKE3 over the canonical encoding, per RFC-0871 §Algorithms.                                                            |
| Response expiry computation        | C     | Depends on the responder's wall clock.                                                                                   |
| Peer cache staleness (24h)         | C     | Depends on the observer's wall clock.                                                                                    |

### Error Handling

The errors below are the `octo-protocol` `ProtocolError` variants a receiver
raises. Where a variant does not exist yet, the row says so and names the
addition the implementing mission must make — a receiver MUST NOT be asked to
raise an error the substrate cannot express.

| Condition                                                                 | Error                                                                                                                                                        | Recovery                                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `from_did` lacks the `did:octo:z` prefix, or its payload is not 32 bytes  | `ProtocolError::InvalidDid`                                                                                                                                  | Reject the envelope.                                                                                                                                                                                                                                                                                                                        |
| `signer_did` lacks the prefix, or its payload is not 32 bytes             | `ProtocolError::InvalidDid`                                                                                                                                  | Reject the envelope.                                                                                                                                                                                                                                                                                                                        |
| `from_did` is a canonical DID where a signature form is required          | `ProtocolError::AuthorizationFailed` (signature verify)                                                                                                      | Reject. **Not distinguishable** from any other signature failure — see Rule G1.2.                                                                                                                                                                                                                                                           |
| Response addressed to a domain, or to a node id other than the receiver's | `ProtocolError::InvalidRecipient` — **a variant that does not exist today**; the implementing mission adds it                                                | Reject. The dispatcher performs no recipient check today; the implementing mission must add one, or G5.1 is unenforced.                                                                                                                                                                                                                     |
| Response reuses a nonce already seen from that sender                     | `ProtocolError::NonceReuse`                                                                                                                                  | Reject.                                                                                                                                                                                                                                                                                                                                     |
| Response carries no authorization                                         | `ProtocolError::AuthorizationFailed`                                                                                                                         | Reject. The dispatcher MUST reject an empty `authorization` vector; today it does not, and the implementing mission must add the check.                                                                                                                                                                                                     |
| Response payload kind is not one the receiver serves                      | `ProtocolError::UnknownPayloadKind`                                                                                                                          | Reject. This is the dispatcher's fail-closed check, and it is what Rule G5.6 makes the requester's obligation.                                                                                                                                                                                                                              |
| Response payload kind equals the request's kind                           | **No substrate error — the substrate does not detect this.** The request's kind is served, so the dispatcher accepts the envelope and routes it as a request | The request/response distinction is carried by the served-kind configuration (Rule G5.6), not by an envelope field: a node serves a kind as a request or as a response, and an unsolicited envelope of the wrong role is rejected by the receiver's handler. The implementing mission adds an explicit role check if the handlers need one. |
| Response expiry exceeds the receiver's TTL ceiling                        | `ProtocolError::TtlCeilingExceeded`                                                                                                                          | Reject.                                                                                                                                                                                                                                                                                                                                     |
| Response is past its expiry                                               | `ProtocolError::Expired`                                                                                                                                     | Reject.                                                                                                                                                                                                                                                                                                                                     |
| An identical response envelope id was already seen                        | `ProtocolError::ReplayDetected`                                                                                                                              | Reject. This — not the nonce check — is what catches a captured response delivered twice.                                                                                                                                                                                                                                                   |

## Performance Targets

| Metric                      | Target              | Notes                                                                       |
| --------------------------- | ------------------- | --------------------------------------------------------------------------- |
| Identity derivation (A1–A3) | <1µs                | One BLAKE3 hash and two base58 encodings, at most.                          |
| Response envelope build     | <10µs               | One keyed hash, one Ed25519 signature, one BLAKE3 id, one encoding.         |
| Announce → addressable      | 0 extra round trips | The announce already carries the node id; A4 derives the DID forms locally. |

Measurement method: the derivation and construction helpers are pure
functions over fixed-width inputs, so the targets are measured with the
helpers' own microbenchmarks (criterion) in the implementing mission, on the
reference hardware recorded in the mission's pull request. The "0 extra round
trips" row is a count, not a duration: it is the number of network exchanges
a peer must make to turn a cached announce into a usable address, and it is
zero because A4 is a local derivation.

## Implicit Assumptions Audit

| Assumption                                                                         | Where Relied Upon                          | Blast Radius if False                                                                              | Mitigation / Status                                                                                                                                       |
| ---------------------------------------------------------------------------------- | ------------------------------------------ | -------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A node's public key is exactly 32 bytes.                                           | §Algorithms; the announce's `node_id` slot | The announce is refused (a truncated key would collide with a different key)                       | Runtime check in the announce builder: the key length is validated before the announce is built.                                                          |
| The responder's wall clock is within the receiver's TTL tolerance.                 | §Algorithms (`expires_at_unix_ms`)         | A response is rejected as expired or as not-yet-valid                                              | Class C operation, per §RFC-0008 Execution Class Mapping. The receiver's TTL ceiling is the bound.                                                        |
| The mesh shared secret is uniformly distributed and shared by all peers.           | The announce HMAC (RFC-0871)               | A peer outside the secret's scope cannot forge announces; a peer inside it can forge for all peers | ACCEPTED RISK: the secret's distribution is out of scope for this RFC and is a deployment concern.                                                        |
| The requester's `from_did` is the requester's own signature-form DID.              | §Algorithms (`RecipientRef::Direct`)       | The response is addressed to the wrong node, or to nobody                                          | A response is addressed to a node id recovered by A4 from the request's own field; a requester that forges `from_did` sends its own requests into a void. |
| A node's identity key does not rotate within the 24-hour announce cache lifetime.  | §Lifecycle Requirements                    | A rotated node's cache entry still names the old key                                               | The announce carries no key epoch; a rotated node re-announces under the new key, and the old entry ages out.                                             |
| The requester serves the response kind it expects.                                 | §Algorithms (A6), Rule G5.6                | A correct response is rejected as an unknown payload kind                                          | Rule G5.6 makes it an obligation on the requester; both ends of the exchange declare their kinds.                                                         |
| The transport correlates a request with its response by the request's envelope id. | §Algorithms (A6), Rule G5.7                | The requester waits for a reply that arrives under a key it never registered, and times out        | Rule G5.7 states the correlation key; `octo-transport`'s pending-handler map is already keyed by the request's envelope id.                               |

### Categories to Audit (per BLUEPRINT §Implicit Assumptions Audit)

- **Operator trust** — no operator is trusted by this RFC. An operator who
  holds the mesh shared secret can forge announces for every peer; that is a
  property of the secret, not of this RFC.
- **Platform trust** — no platform is trusted. The transport (RFC-0863) is
  assumed to deliver or drop, not to reorder or forge.
- **Time source** — the responder's and the receiver's wall clocks are
  assumed to be within the TTL window of each other. Clock skew beyond the
  TTL makes responses expire; it does not make them forgeable, because the
  envelope id covers the expiry reading.
- **Network partition** — a partitioned responder produces no response; the
  requester times out. A partitioned _peer_ may still hold a stale announce,
  which is why the 24-hour bound exists.
- **Upgrade safety** — a receiver that does not implement this RFC's rules
  cannot tell a canonical DID from a signature-form DID, because the syntax is
  identical. Mixed-version operation is therefore only safe for the
  `SignatureDid` fields, which are unchanged by this RFC.
- **Configuration** — the mesh shared secret is configuration. A
  misconfigured secret means announces are rejected, not accepted.
- **Identity stability** — key rotation changes the node id and therefore the
  announce; the old entry ages out. See the audit table.
- **Resource availability** — the peer cache is bounded; an announce flood is
  bounded by the cache's peer cap.

## Security Considerations

- **Consensus attacks** — none; this RFC defines no consensus.
- **Economic exploits** — none directly. A peer that can forge announces
  could advertise a role it does not serve, which is a routing-quality
  attack rather than an economic one. The forge requires the shared secret,
  so the blast radius is the secret's scope.
- **Proof forgery** — this RFC changes no proof form. It changes which bytes
  the verifying key is recovered from, which is the change that could have
  broken forgery resistance; A1–A3 keep the verifying key equal to the raw
  public key, so signature forgery resistance is unchanged.
- **Replay attacks** — Rule G5.5 binds the response envelope id to the
  response's unsigned content, which includes the body, the recipient and the
  expiry; the receiver's envelope-id dedup set (`ReplayDetected`) is what
  rejects a captured response delivered twice. The nonce plays a different
  role: Rule G5.2 binds it to the response's own content, so it separates two
  _distinct_ answers to one request — it is not the replay defense, and the
  RFC does not claim it is. A captured response delivered to a _different_
  requester is not caught by the envelope id at all: the id is unchanged, and
  the other requester has not seen it. What stops a misdelivery is the
  recipient check of Rule G5.1 — the response's `to_node_id` names one node,
  and the receiver checks that it is the receiver — which the dispatcher does
  not perform today and which the implementing mission must add.
- **Determinism violations** — none introduced; every derivation is a pure
  function.

## Adversary Analysis

### Decision Table

| Decision                                                                            | Q1 Beneficiary                                                          | Q2 Cost to Attacker                                                                                   | Q3 Gain if Successful                                      | Q4 Defense (cost to legit op)                                                                                                                                                                                                                                                                                                                                              | Q5 Residual Risk                                                                                                                                                                                       |
| ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `from_did` / `signer_did` carry the raw public key, not the canonical DID           | A node type that misreads the specification and emits the canonical DID | Zero to try — the canonical form is what the specification said until RFC-0871 version 1.4 amended it | None against others: its envelopes are simply unverifiable | Rule G1.2 makes the emission a conformance violation. The failure is **not** distinguishable from any other signature failure, because the two DID forms are syntactically identical (Rule G1.2). Cost: one error variant at the verify site for the _detectable_ misforms only.                                                                                           | Acceptable, and irreducible without a wire-format break (Future Work F1). The residual is a diagnosability gap, not a security gap: a wrong-form envelope is rejected either way.                      |
| `RecipientRef::Domain` carries the canonical DID                                    | An attacker who wants to impersonate a domain                           | Must produce a canonical DID for a key it holds — i.e. it must hold the key                           | Domain fan-out to the wrong node                           | A domain DID is a hash, so it does **not** yield the key: the recipient cannot verify an envelope against it. The defence is resolution — the domain DID is resolved to a node id (through the announce cache or the identity resolver), and the envelope is verified against that node's key. A forged domain DID names no node id, so it is unroutable and unverifiable. | Low. The residual is that a domain DID is not itself a capability — see the next row.                                                                                                                  |
| The peer cache is keyed on node id, not on DID                                      | An attacker who floods announces                                        | One announce per spoofed node id                                                                      | Cache exhaustion and peer-table pollution                  | The announce HMAC gates admission to the cache; the cache is peer-capped; entries expire in 24h                                                                                                                                                                                                                                                                            | Low, assuming the shared secret is not compromised. ACCEPTED RISK: a peer inside the secret's scope can flood the cache. Deadline: the secret's distribution is a deployment concern outside this RFC. |
| The response carries a signature authorization (Rule G5.4)                          | An attacker who wants an unsigned response accepted                     | Must produce a valid signature — i.e. hold the responder's key                                        | Forging a response body                                    | Rule G5.4 requires the authorization; the receiver rejects a response with none. **This check does not exist in the dispatcher today** and is an implementing-mission obligation.                                                                                                                                                                                          | Low once the check lands.                                                                                                                                                                              |
| The response nonce is derived from the request and the response content (Rule G5.2) | An attacker replaying a captured response                               | Zero — the nonce is deterministic and computable by anyone who sees the request                       | Replaying a response the attacker did not author           | The response envelope id covers the body and the recipient; the receiver's envelope-id replay check rejects a repeated response, and the nonce's content binding keeps two distinct answers from colliding on the nonce                                                                                                                                                    | Low. The derivation's purpose is not unpredictability — it is _distinctness_ from the request's nonce and from other answers to the same request, plus reproducibility.                                |

### Severity Classification

| Finding                                                                         | Severity | Disposition                                                                                                                                                                                                                                         |
| ------------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The documented `signer_did` form is not the form that verifies                  | HIGH     | **Fixed in RFC-0871 version 1.4** — the doc comments now state the signature form — and by Rule G1.2 (a conformance rule) plus the detectable-misform diagnostic. The wrong-form case itself is undetectable without a wire break — Future Work F1. |
| `from_did` / `signer_did` / `Domain` are syntactically indistinguishable        | MEDIUM   | Accepted: the field is the disambiguator, per Rule G1.1. A future wire change could add a form tag; that is an alternative, not a decision.                                                                                                         |
| No response-envelope construction rule                                          | HIGH     | Mitigated by A5 (two phases) and Rules G5.1–G5.5.                                                                                                                                                                                                   |
| The response nonce was not bound to the response content                        | HIGH     | Fixed in this version: A5 binds the nonce to the payload and the payload kind, so two distinct answers to one request cannot collide on the nonce.                                                                                                  |
| The response nonce's domain separator was undefined                             | HIGH     | Fixed in this version: `DOMAIN_RESPONSE_NONCE` is specified, with its exact input layout.                                                                                                                                                           |
| The envelope id and the signature cannot both be computed in one pass           | HIGH     | Fixed in this version: A5 is specified in two phases, and Rule G5.5 says which phase computes the id.                                                                                                                                               |
| The wrong-DID-form diagnostic was required but is not implementable             | HIGH     | Fixed in this version: Rule G1.2 states what is detectable and what is not; no diagnostic is required that no implementation can produce.                                                                                                           |
| The receiver enforces neither the recipient nor the authorization of a response | HIGH     | Open: recorded as implementing-mission obligations (Phase 2 of §Implementation Phases) and in mission 0872a's acceptance criteria.                                                                                                                  |
| Canonical DID cannot be inverted to a node id                                   | LOW      | Structural, and the reason the cache is keyed on node id (A4).                                                                                                                                                                                      |
| The response kinds and their pairing were not derived from the registry         | HIGH     | **Fixed in this version**: A6 lists every request kind the mesh serves, marks the three response kinds the registry already allocates, and states the allocation rule.                                                                              |
| The request/response correlation key was unstated                               | MEDIUM   | **Fixed in this version**: Rule G5.7 states that the request's envelope id correlates the pair, and names the transport calls that do it.                                                                                                           |
| A response kind the requester does not serve is undeliverable                   | MEDIUM   | **Fixed in this version**: Rule G5.6 makes serving the response kind the requester's obligation; the registry's per-namespace lists are extended by the implementing mission.                                                                       |
| A refusal has no place in a request/response model                              | MEDIUM   | **Fixed in this version**: A6 states that a refusal is carried by a distinct payload kind, following the `QUOTA_FORWARD_REJECT` precedent.                                                                                                          |
| The substrate does not detect a response that carries a request's kind          | MEDIUM   | **Accepted**: the request/response distinction is carried by the served-kind configuration, not by an envelope field; the implementing mission adds a role check where the handlers need one.                                                       |

### Multi-Round Review

This RFC touches cryptographic primitives and signature schemes, so the
Multi-Round Review Process applies. The decisions above are the review surface:
the identity-form assignment, the join and its direction, and the response
construction rules.

## Economic Analysis

This RFC has no economic implications: it defines envelope fields and their
forms. It does not touch participation, staking, or governance, so the
dual-stake model is not referenced.

## Compatibility

- **Backward compatible for `SignatureDid` fields.** `from_did` and
  `signer_did` keep carrying the raw public key, which is what every node in
  the tree already does. No envelope on the wire changes.
- **Backward compatible for `RecipientRef::Direct`.** The node id slot is
  unchanged.
- **`RecipientRef::Domain` is affected only in specification.** The form was
  previously unspecified; this RFC names it. A peer that was sending a
  signature-form DID in a `Domain` slot was sending something RFC-0871 never
  defined; conforming now means the canonical form.
- **No wire-format break.** No field is added, removed, or re-encoded. This
  RFC makes existing behaviour explicit and fills in the rules for the parts
  that had none.
- **The kind space grows, additively.** A6 allocates a response payload kind
  for every request kind. That is an addition to the payload-kind space, not
  a change to any envelope: a peer that does not know a response kind rejects
  it as `UnknownPayloadKind`, and a peer that predates this RFC rejects it the
  same way — which is why Rule G5.6 requires the requester to serve the
  response kind it expects.
- **Mixed-version operation** is safe for the `SignatureDid` fields and
  unsafe only for a `Domain` slot, where the two forms are
  indistinguishable on the wire. Receivers that predate this RFC and
  interpret a `Domain` slot as a signature-form DID would mis-route; they
  already had no rule to follow.

## Test Vectors

### TV-0872-1 — The two DID forms are syntactically indistinguishable

```rust
// Same prefix, same length, different meaning.
let pk = [0x11u8; 32];
let signature_form = format!("did:octo:z{}", bs58::encode(pk).into_string());
let canonical_form = CanonicalCodec::raw_to_wire(&CanonicalCodec::mint(&pk)).expect("mint");

assert!(signature_form.starts_with("did:octo:z"));
assert!(canonical_form.starts_with("did:octo:z"));
assert_ne!(signature_form, canonical_form);
// Both parse — the field, not the bytes, disambiguates.
assert!(CanonicalCodec::parse(&signature_form, false).is_ok());
assert!(CanonicalCodec::parse(&canonical_form, false).is_ok());
```

### TV-0872-2 — A signature over a signature-form DID verifies; over a canonical DID it does not

```rust
use octo_wallet::identity::IdentityKey;

let mut id = IdentityKey::from_seed([0x22u8; 32]);
id.activate(1_700_000_000).expect("designated to active");
let pk = id.public_key_bytes_array().expect("32-byte key");

let signing_did = format!("did:octo:z{}", bs58::encode(pk).into_string());
let canonical_did =
    CanonicalCodec::raw_to_wire(&CanonicalCodec::mint(&pk)).expect("mint");

let msg = b"payload";
let mut raw = [0u8; 64];
raw.copy_from_slice(&id.sign(msg).expect("sign"));
let sig = Ed25519SignatureBytes(raw);

// The signature-form DID carries the verifying key: verifies.
assert!(verify_authorization_signature(
    &AlgorithmId::Ed25519,
    &WireDid::new(signing_did.clone()),
    msg,
    &sig,
).is_ok());

// The canonical DID carries a hash of the key: does not verify.
assert!(verify_authorization_signature(
    &AlgorithmId::Ed25519,
    &WireDid::new(canonical_did.clone()),
    msg,
    &sig,
).is_err());
```

### TV-0872-3 — The join and its direction

```rust
let node_id = [0x33u8; 32];
// node id → both DID forms: total.
assert_eq!(signature_did_from(node_id), format!("did:octo:z{}", bs58::encode(node_id).into_string()));
assert_eq!(canonical_did_from(node_id), CanonicalCodec::raw_to_wire(&CanonicalCodec::mint(&node_id)).expect("mint"));

// signature-form DID → node id: the exact inverse of A3.
let signature_did = format!("did:octo:z{}", bs58::encode(node_id).into_string());
assert_eq!(node_id_from_signature_did(&signature_did), node_id);

// canonical DID → node id: NOT defined, and not computable.
let canonical_did = canonical_did_from(node_id);
assert!(node_id_from_canonical_did(&canonical_did).is_none());
```

### TV-0872-4 — A response envelope is constructible from the request alone

The reproduction algorithm, byte-exact. Inputs: a request envelope `req`
built as in RFC-0871 §Test Vectors, the responder's key pair, a body `body`,
and a fixed clock reading `now_ms` and TTL `ttl_ms`.

```
1.  responder_node_id = responder_public_key                       // 32 bytes
2.  response.from_did = "did:octo:z" || base58btc(responder_node_id)
3.  response.to_node_id = RecipientRef::Direct(
        base58btc_decode(strip_prefix("did:octo:z", req.from_did)))  // A4 reverse
4.  response.payload_kind = <the response kind for req.payload_kind>  // A6
5.  response.payload = body
6.  response.nonce = blake3::derive_key(
        "OCTO_NODEENVELOPE_V1_RESPONSE_NONCE",
        responder_node_id || req.envelope_id || response.payload_kind || body)
7.  response.expires_at_unix_ms = now_ms + ttl_ms
8.  response.authorization = []
9.  response.version_tag = VERSION_TAG_V2
10. response.envelope_id = compute_envelope_id(response)          // authorization cleared
11. preimage = signature_preimage(response.envelope_id, response.from_did, body)
12. response.authorization = [Authorization::Signature {
        signer_did: response.from_did, sig: responder_signs(preimage) }]
```

Assertions:

```rust
// The id is reproducible from the final envelope: it excludes the
// authorization, so adding the signature in step 12 does not change it.
let mut recomputed = response.clone();
recomputed.envelope_id = [0u8; 32];
recomputed.authorization = Vec::new();
assert_eq!(compute_envelope_id(&recomputed), response.envelope_id);

// The recipient is the requester, recovered from the request's own field.
assert_eq!(response.to_node_id, RecipientRef::Direct(requester_node_id));

// The nonce is bound to the response content: a different body, a different
// nonce — so the requester does not reject the second answer as a reuse.
let mut other = response.clone();
other.payload = b"different body".to_vec();
assert_ne!(response.nonce, response_nonce_for(responder_node_id, req, other.payload_kind, other.payload));
```

Step 3 is the one step a reader is most likely to get wrong, and it is the
only place the reverse of A4 is used: `req.from_did` is a **signature-form**
DID, so it decodes to the requester's public key, which _is_ the requester's
node id.

### TV-0872-5 — The response nonce differs from the request's, and is content-bound

```rust
let req_nonce = [0x44u8; 32];
let response_nonce = blake3::derive_key(
    "OCTO_NODEENVELOPE_V1_RESPONSE_NONCE",
    responder_node_id || req_envelope_id || response_payload_kind || response_payload,
);
assert_ne!(response_nonce, req_nonce);
```

The assertion is a collision check on one concrete pair, not a proof of the
distinctness property Rule G5.2 states; the property is a collision-resistance
property (2⁻²⁵⁶), which is why Rule G5.2 states it as a property and not as a
byte-level MUST.

## Alternatives Considered

| Approach                                                                                                                                                                              | Pros                                                                                                          | Cons                                                                                                                                                                           |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **A. Name the forms (this RFC)** — keep the raw key in `from_did`/`signer_did`, name the canonical form for `Domain`, state the join and its direction, specify the response envelope | No wire change; every existing envelope stays valid; the documentation stops contradicting the implementation | The two DID forms remain syntactically indistinguishable, so a field's meaning still has to be known out of band                                                               |
| B. Add a form tag byte to every DID-bearing field                                                                                                                                     | Removes the ambiguity entirely; a receiver can tell the forms apart from the bytes                            | A wire-format break on a Layer 1 frozen envelope, requiring a new payload kind namespace and a version tag bump for every field; large blast radius for a documentation defect |
| C. Put the canonical DID in `from_did` and add the verifying key as a separate field                                                                                                  | The documentation becomes true as written                                                                     | A new field on a Layer 1 frozen envelope, and every existing signature stops verifying until every node is upgraded simultaneously                                             |
| D. Carry both forms in `from_did` (canonical first, signature second)                                                                                                                 | No new field; a receiver picks the one it needs                                                               | Doubles the DID field's size; makes the field's shape ambiguous to any parser that does not know the convention                                                                |
| E. Leave it as an implementation convention and document it only in code comments                                                                                                     | Zero churn                                                                                                    | This is the status quo that produced the gap: the comments and the RFC disagreed, and the RFC is what an implementer reads                                                     |

B and C are the alternatives that remove the ambiguity at the root. Both are
wire-format breaks on the Layer 1 stable envelope, which RFC-0871's
`version_tag` mechanism would have to absorb. That is a defensible future
decision, and it is recorded in §Future Work rather than taken here: the
present defect is that the specification is wrong, and correcting a
specification does not require breaking every envelope on the wire to do it.

### Response envelope alternatives

| Approach                                                                                | Pros                                                                       | Cons                                                                                                                                          |
| --------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| **A. Specify construction rules (this RFC)**                                            | Fills the gap without a wire change; the trait's promise becomes buildable | The responder still chooses the response payload kind, and the kind table must be maintained                                                  |
| B. Let the responder return a `HandlerOutput` and have the transport build the envelope | The transport owns envelope construction, in one place                     | The transport does not know the responder's identity, so it cannot build `from_did` or the signature; the rule has to live in the node anyway |
| C. Make responses unsigned and rely on the request's authorization                      | Fewer signatures                                                           | A response is a new statement by the responder; an unsigned response is not attributable, and Rule G5.4 would be violated by construction     |

## Implementation Phases

### Phase 1: Specification and diagnostics

- [x] Amend RFC-0871 §Data Structures (`from_did`'s doc comment), §Algorithms
      (the envelope-building step that names `wallet.canonical_did()`), and
      §Design Goals (the goal row that claims all identities use the canonical
      DID) so they state the form this RFC assigns. **Landed in RFC-0871
      version 1.4.** These three sites were where the contradiction this RFC
      exists to fix lived; RFC-0871 no longer contradicts the implementation.
- [x] On this RFC's acceptance, close the identity-form row of RFC-0871
      §Future Work, so the accepted RFC carries no open pointer to a settled
      question. **Landed in RFC-0871 version 1.7.** (The `nonce` field's two
      derivations landed in RFC-0871 version 1.5.)
- [x] Correct the `from_did` and `signer_did` doc comments in
      `crates/octo-protocol` to state the form each field carries.
      **Landed by mission `0872a`.**
- [x] Correct the `RecipientRef::Domain` doc comment to state the canonical form.
      **Landed by mission `0872a`.**
- [x] Keep the detectable misform diagnostic (`InvalidDid` for a bad prefix
      or a payload that is not 32 bytes). Do **not** attempt a form-mismatch
      diagnostic: the two DID forms are syntactically identical, so no such
      check can exist without a wire-format change (Future Work F1).
      **Already met by the substrate; mission `0872a` kept it.**

### Phase 2: Rules as code

- [x] Add the identity-form helpers (A1–A4) to `crates/octo-protocol/src/node.rs`,
      and the response-envelope construction (A5) beside them, in the two-phase
      form A5 specifies. **Landed by mission `0872a`.**
- [x] Add the `DOMAIN_RESPONSE_NONCE` constant next to `DOMAIN_SIGNATURE` and
      `DOMAIN_ENVELOPE_ID` in `crates/octo-protocol/src/signing.rs`.
      **Landed by mission `0872a`.**
- [x] Allocate the response payload kinds (A6) and add them to the payload-kind
      registry. **Landed by mission `0872a`.**
- [x] Extend the registry's per-namespace served-kind lists with the matching
      response kinds (Rule G5.6), and add the request/response role check
      where a handler needs one. **Landed by mission `0872a`**, through
      `served_kinds_with_responses` at each node's dispatcher config rather
      than in the announce's role list — a response kind is not a role.
- [x] Add the recipient check to the dispatcher, with the
      `ProtocolError::InvalidRecipient` variant it raises.
      **Landed by mission `0872a`.**
- [x] Make the dispatcher reject an envelope with an empty `authorization`
      vector (Rule G5.4). **Landed by mission `0872a`**, scoped to response
      kinds: Rule G5.4 is about responses, and a request's authorization is
      the sender's business.
- [x] Make the `SpecializedNode` trait implementable: implement it for the
      wallet node, the capability issuer, the reputation anchor, and the
      identity resolver. **Landed by mission `0872a`**, with the trait's
      identity accessors reshaped to bind each form explicitly (Rule G1.3).

### Phase 3: Mesh integration

- [x] Key the quota router's peer cache on node id (already the case) and add
      the A4 join helper so a cached peer can be addressed by domain.
      **Landed by mission `0872a`**: `PeerCache::node_id_for_domain` and
      `PeerCache::canonical_did_for`.
- [ ] Add the domain-form check to the router's forward path. **Still open:**
      the router has no domain-addressed forward path today, so there is
      nothing to check yet. The join helper is what such a path would use.

## Key Files to Modify

| File                                             | Change                                                                                                                                                                              |
| ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rfcs/accepted/networking/0871-*.md`             | §Data Structures, §Algorithms and §Design Goals: state the assigned form (Phase 1 — landed in RFC-0871 version 1.4), and close the identity-form row of §Future Work on acceptance. |
| `crates/octo-protocol/src/node.rs`               | Identity-form helpers (A1–A4); response-envelope construction (A5); `IdentityForm`.                                                                                                 |
| `crates/octo-protocol/src/signing.rs`            | `DOMAIN_RESPONSE_NONCE`; the response-nonce derivation.                                                                                                                             |
| `crates/octo-protocol/src/authorization.rs`      | `signer_did` doc comment; keep the detectable misform diagnostic.                                                                                                                   |
| `crates/octo-protocol/src/envelope.rs`           | `from_did` doc comment states the signature-form requirement.                                                                                                                       |
| `crates/octo-protocol/src/recipient.rs`          | `Domain` doc comment states the canonical-form requirement.                                                                                                                         |
| `crates/octo-protocol/src/dispatch.rs`           | Recipient check (`InvalidRecipient`); empty-`authorization` rejection (G5.4).                                                                                                       |
| `crates/octo-protocol/src/error.rs`              | `InvalidRecipient` variant.                                                                                                                                                         |
| `crates/octo-protocol/src/payload_kind.rs`       | Response payload kinds (A6), registered next to their request kinds.                                                                                                                |
| `crates/octo-wallet-node/src/node.rs`            | Implement `SpecializedNode`; build responses by A5.                                                                                                                                 |
| `crates/octo-capability-issuer-node/src/node.rs` | Implement `SpecializedNode`; build responses by A5.                                                                                                                                 |
| `crates/octo-reputation-anchor-node/src/node.rs` | Implement `SpecializedNode`; build responses by A5.                                                                                                                                 |
| `crates/octo-identity-resolver-node/src/node.rs` | Implement `SpecializedNode`; build responses by A5.                                                                                                                                 |
| `crates/quota-router-core/src/node/mod.rs`       | Peer cache keyed on node id; A4 join helper.                                                                                                                                        |

## Future Work

- F1: A wire-format change that makes the two DID forms distinguishable from
  the bytes — a form tag, or the canonical DID in `from_did` with the
  verifying key in a separate field. Deferred because both are Layer 1
  envelope breaks, and the present defect is a specification defect.
- F2: Domain DID governance — which node may claim a given domain, and how a
  domain's key is rotated. Out of scope here (§Roles and Authorities).
- F3: Key rotation epochs in the announce, so a rotated node's old cache entry
  is dropped rather than aged out.
- F4: The DID **string** forms outside the mesh envelope. This RFC names
  three identity representations for the envelope (node id, signature-form
  DID, canonical DID), and the envelope now uses them consistently. The
  wider tree still carries two hex DID forms that the canonical codec does
  not parse, and each was called "canonical" where it lived:
  `octo_cap_macaroon::signer::did_from_pubkey` emits
  `did:octo:0x<hex>` — the form `pubkey_from_did` inverts, and the form the
  role-binding path (`octo-role`) and the committee admin-attestation path
  (`octo-network`) require — while `octo_wallet::IdentityKey::did()` emits
  `did:octo:<hex>` without the marker, and that is the form the governance
  ledger records. **Neither is a live bug**: each is internally consistent,
  each fails closed on a mismatch, and neither reaches an envelope field.
  What they are is a trap: the word "canonical" meant three different
  things, and the fix is a naming and migration story, not a one-line
  change to a default. The misleading claims are corrected in the code
  (mission `0872a`); the migration is not.

## Rationale

The gap is not that the implementation is wrong. The implementation is
consistent: every node carries the raw public key, and every signature
verifies. The gap is that the _specification_ says something else, in two
fields, in a way that an implementer cannot discover from the bytes.

The cheapest correct response is to make the specification true, not to change
the wire. Options B and C in §Alternatives Considered remove the ambiguity at
the root, and both are wire-format breaks on a Layer 1 frozen envelope that
every specialized node already speaks — a large blast radius bought for a
documentation defect. Naming the forms, fixing the two doc comments, and
adding the join rule costs no envelope and no upgrade.

The response envelope is a different kind of gap: it is not a contradiction
but an omission. RFC-0871 sketches a trait whose handler returns an envelope,
and no rule anywhere says how to build one. A5 and Rules G5.1–G5.7 fill that
in, deterministically, so that a responder needs nothing but the request
envelope and its own identity to produce a verifiable answer.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-11-14 | Initial draft. Names the three identity forms and the field→form assignment (Rule G1.1–G1.2); defines the one-way join (A4) — superseded by version 1.1 — and the response-envelope construction rules (A5, G5.1–G5.5) and the response payload-kind table (A6); corrects the `from_did` / `signer_did` / `RecipientRef::Domain` semantics that RFC-0871 leaves contradicted.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.1     | 2026-11-14 | **Round-1 adversarial review fixes.** A5 is split into two phases — the envelope id is computed over the unsigned envelope, then the signature is made over that id — because the one-pass pseudocode was not implementable and `compute_envelope_id` excludes the authorization. The response nonce is now defined (`DOMAIN_RESPONSE_NONCE`, exact input layout) and bound to the response payload and payload kind, so two distinct answers to one request can no longer collide on a nonce and be rejected as a reuse. A4 now defines the reverse join for the signature form (exact inverse of A3) alongside the non-invertibility of the canonical form, and the architecture diagram carries the new edge. Rule G1.2 is restated as a conformance rule plus the _detectable_ misforms only: the two DID forms are syntactically identical, so no form-mismatch diagnostic can exist without a wire-format break. The error table now names the variants the substrate actually has (`TtlCeilingExceeded`, `Expired`, `ReplayDetected`, `NonceReuse`), marks `InvalidRecipient` as a required addition, and records that the dispatcher enforces neither the recipient nor the empty-authorization case today. `IdentityForm` is bound to the field→form table by Rule G1.3; A6 covers every request kind the mesh serves and states the allocation procedure; TV-0872-4 is a byte-exact reproduction algorithm; §Key Files to Modify now includes RFC-0871's three contradictory sites and the dispatcher, error and node crates. |
| 1.2     | 2026-11-14 | **Round-2 and round-3 adversarial review fixes.** The replay argument in §Security Considerations is corrected: the envelope-id dedup set is the replay defence, not the nonce check, and a misdelivery is stopped by the recipient check, which the dispatcher does not perform today. RFC-0871's `nonce` field now records its two derivations (a request uses the per-sender counter, a response uses A5's content-derived nonce) — RFC-0871 version 1.5. §Lifecycle Requirements now covers the dispatcher's two stateful caches (the nonce cache, which expires with the envelope, and the envelope-id set, which never expires) instead of claiming the peer cache is the only stateful object in scope. The RFC's own motivating contradiction is dated: §Motivation quotes RFC-0871 version 1.3 and records that version 1.4 amended the three sites. A6 is rewritten against the payload-kind registry: all sixteen request kinds across the six namespaces, the three response kinds the registry already allocates, the rejection case (`QUOTA_FORWARD_REJECT`'s precedent — a refusal is a distinct kind, not an empty body), the registry's actual allocation rule (same namespace and sub-namespace, next free slot), and Rule G5.6 (the requester must serve the response kind) with the served-kind lists it applies to. Rule G5.7 states the request/response correlation rule: the pair is correlated by the request's envelope id, which is what `octo-transport`'s pending-handler map is keyed by.                 |
| 1.3     | 2026-11-14 | **Round-4 and round-5 adversarial review fixes, and the multi-round review summary.** RFC-0870's retired announce sketch is corrected: the `handle_router_announce` sketch decoded the body with serde, gated admission on a model-overlap test, and read `supported_models` / `capacities` fields that no longer exist on the shared payload (RFC-0870 version 2.3). RFC-0872's execution-class rationale for the response nonce is brought up to date; the error table stops promising an `UnknownPayloadKind` the substrate cannot raise for a response that carries a request's kind, and the adversary table's domain defence is restated as resolution (a domain DID is a hash and yields no key, so the domain is resolved to a node id and the envelope is verified against that node's key). The implementation phases list the served-kind extension and the role check, and the Rationale and Key Files tables name the current state of RFC-0871.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.4     | 2026-11-14 | **Accepted.** Promoted from Draft after 7-round adversarial review per BLUEPRINT §RFC Process (R7 = DRY), 51 findings across rounds 1–6 all closed and the round-7 re-read clean. Cross-RFC Consistency Checklist verified (shared types, execution class mapping, dependency graph, prerequisite alignment, section references, roles and authorities, implicit assumptions, adversary analysis, lifecycle requirements; token economics not applicable — this RFC grants no authority and consumes no stake). Implementation mission `0872a` moved from `missions/deferred/` to `missions/open/`. On promotion, RFC-0871's identity-form Future Work row was closed (RFC-0871 version 1.7).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.5     | 2026-11-14 | **Implementation landed.** Mission `0872a` (claimed 2026-11-14) implemented the rules as code: the identity-form helpers (A1–A4) and the two-phase response-envelope construction (A5) in `crates/octo-protocol/src/node.rs`, `DOMAIN_RESPONSE_NONCE` and the response-nonce derivation in `crates/octo-protocol/src/signing.rs`, the response payload kinds and their pairing (`response_kind_for`, `RESPONSE_PAYLOAD_KINDS`) in the payload-kind registry, the `InvalidRecipient` variant and the dispatcher's recipient check, the empty-authorization rule for response kinds (Rule G5.4), `SpecializedNode` implemented by the wallet node, the capability issuer, the reputation anchor and the identity resolver, and the quota router's peer-cache join helper. §Implementation Phases is updated: Phase 1 and Phase 2 are landed, and Phase 3's domain-form check in the router's forward path stays open because the router has no domain-addressed forward path yet.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| 1.6     | 2026-12-15 | **RFC-0137's amendment set is applied.** §Motivation and §Data Structures no longer state the canonical payload: the formula, the diagram node, the enum comment and algorithm A2 name RFC-0010 §Algorithms `mint` (A2 calls the codec's mint and raw_to_wire); the 32-byte base58btc length range is corrected from 43–44 to 42–44 to match RFC-0873. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.7     | 2026-12-18 | **An operational-key envelope may name its identity in `from_did`.** The field→form table and Rule G1.2 gain the RFC-0979 exception: when `signer_did` names an unrevoked verification method of the identity named by `from_did`, `from_did` names the identity (its canonical DID or the signature-form spelling of the same root key) and `signer_did` carries the operational key's signature-form DID; the signature is verified against the key recovered from `signer_did` and the dispatcher binds it to the identity's document. This resolves RFC-0979 Q8. No wire change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

**Multi-round review summary.** This RFC went through six adversarial review rounds and a seventh dry round (21 + 7 + 8 + 6 + 6 + 3 = 51 findings, all closed; round files recorded under `docs/reviews/rfc-0872-adversarial-review-r1.md` … `r7.md`). The findings fell into four classes: (1) rules that demanded what the substrate cannot do — a wrong-DID-form diagnostic, a one-pass envelope id, a nonce that two distinct answers could share (rounds 1–2); (2) statements about the substrate that the substrate does not honour — the error table, the replay argument, the correlation key, the served-kind lists (rounds 2–4); (3) documents describing a world that no longer exists — RFC-0871's `from_did` doc comment, its `nonce` derivation, and RFC-0870's announce sketch (rounds 1–5); (4) the RFC's own sections drifting from its own rules as the fixes landed — the Motivation, the Goals, the Rationale, the phase list, the adversary table (rounds 2–6). No finding required a wire-format change; the one that would have — making the two DID forms distinguishable from the bytes — is Future Work F1, with the reason recorded. |

## Related RFCs

- RFC-0010 (Process): Canonical DID Codec — the canonical DID form and its derivation
- RFC-0870 (Networking): Distributed Quota Router Network — the mesh that caches announces by node id
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope this RFC refines
- RFC-0863 (Networking): General-Purpose Network Integration — the transport the response envelope travels over

## Related Use Cases

- Wallet as a specialized node — `docs/use-cases/wallet-as-specialized-node.md`
