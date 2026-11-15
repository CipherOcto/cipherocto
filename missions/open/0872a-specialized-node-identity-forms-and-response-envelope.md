---
name: 0872a-specialized-node-identity-forms-and-response-envelope
description: "Implements RFC-0872 (Specialized Node Identity Forms and Response Envelope). The gap: RFC-0871 documented NodeEnvelope.from_did and Authorization::Signature.signer_did as carrying the RFC-0010 canonical DID (corrected in RFC-0871 version 1.4, once this RFC settled it), but verify_authorization_signature decodes those 32 bytes and uses them as the Ed25519 verifying key — and the canonical DID's payload is blake3(BINDING_DOMAIN || pk), a hash, not a key. Every node in the tree therefore carries the raw public key, against its own documentation, in a form that is syntactically indistinguishable from the canonical DID (same did:octo:z prefix, same 43-44 base58btc characters). RFC-0872 names the three identity forms, assigns each to the field it travels in, defines the join between node id and the two DID forms (total in one direction, invertible for the signature form, non-invertible for the canonical form), and specifies the response-envelope construction rules that SpecializedNode::handle_payload needs and that no node type currently implements. Unblocked on 2026-11-14: RFC-0872 was Accepted after a 7-round adversarial review, so the field-to-form assignment and the response rules are settled and this mission can be claimed."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-14T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0872
    - RFC-0010
    - RFC-0871
---

# Mission `0872a-specialized-node-identity-forms-and-response-envelope`

> **OPEN — RFC-0872 accepted 2026-11-14.**
>
> The work below was deferred while the RFC was Draft, because the decisions it
> encodes — which DID form each envelope field carries, and what a response
> envelope is — are wire semantics for a Layer 1 stable envelope, and those
> decisions belong to the RFC review rather than to a mission. RFC-0872 was
> Accepted on 2026-11-14 after a 7-round adversarial review (R7 = DRY), which
> settled them. Per `docs/BLUEPRINT.md` §Mission Lifecycle, a Deferred mission
> returns to Open when its upstream blocker is resolved; this one is now
> claimable.

## Status

Open (2026-11-14) — RFC-0872 Accepted; the deferral trigger is resolved. The
mission is claimable.

## RFC

RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope

## Dependencies

- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — REQUIRED (this mission implements it)
- RFC-0010 (Process): Canonical DID Codec — REQUIRED (the canonical DID form and its derivation)
- RFC-0871 (Networking): Specialized Node Protocol Envelope — REQUIRED (the envelope being refined)

Implementation dependencies (must land before this mission):

- Mission 0871f (announce substrate) — the announce body this RFC's identity
  forms describe. The node id slot the announce carries is one of the three
  forms, so the announce work must be in place before the forms are named in
  code.

## The gap, measured

### The documented form is not the form that verifies

RFC-0871 §Data Structures used to declare `NodeEnvelope.from_did` to be the
_sender canonical DID_ and `Authorization::Signature.signer_did` to be "must
canonical-form per RFC-0010" — RFC-0871 version 1.4 corrected both, once
RFC-0872 settled the form. The implementation never accepted that form:

```rust
// crates/octo-protocol/src/authorization.rs
let pk_bytes = bs58::decode(suffix).into_vec()?;
if pk_bytes.len() != 32 { /* reject */ }
octo_algo_ed25519::verify_dispatch(algorithm, &pk_arr, msg, &sig_bytes.0)
```

The canonical DID's 32 bytes are `blake3(BINDING_DOMAIN || pk)` — a hash. A
node that follows its own documentation produces an envelope whose signature
cannot be verified, and the failure surfaces as "signature verify: …", not as
"wrong DID form".

### The two forms are syntactically identical

| Form                     | Rendering                                     | Length           |
| ------------------------ | --------------------------------------------- | ---------------- |
| Signature-form DID       | `did:octo:z` + base58btc(public_key)          | 43–44 characters |
| Canonical DID (RFC-0010) | `did:octo:z` + base58btc(blake3(domain ‖ pk)) | 43–44 characters |

`CanonicalCodec::parse` accepts any `did:octo:z` suffix of 43–44 characters
and returns it unchanged, so a receiver cannot tell which form it holds from
the bytes. The field is the only disambiguator — and, until RFC-0872 was
accepted, no document said which field means which.

### Discovery and addressing do not join

The announce body advertises `node_id` (the raw 32-byte public key); the quota
router's peer cache is keyed on `node_id`; mesh addressing is
`RecipientRef::Domain(WireDid)` — a DID, in an unspecified form, not derived
from the node id by any stated rule. RFC-0871 §Test Vectors TV5 nonetheless
says a subsequent envelope "can be addressed via `RecipientRef::Domain(wallet_did)`"
after a wallet announces. The join works in one direction only — node id
yields the canonical DID — and the RFCs do not say so.

### The response envelope is promised and never built

`SpecializedNode::handle_payload` returns `Result<NodeEnvelope, ProtocolError>`.
No node type implements the trait, and nothing constructs such an envelope.
The wallet node returns a `HandlerOutput` — a response body, a kind, and a
note — and the transport decides what to do with it. The response's
recipient, nonce, expiry, authorization, and payload kind are all unspecified.

## Acceptance Criteria

- [ ] `crates/octo-protocol/src/authorization.rs`: a DID in `signer_did` that
      lacks the `did:octo:z` prefix, or whose payload does not decode to 32
      bytes, fails with `ProtocolError::InvalidDid` and a message naming the
      misform. **A canonical DID presented where a signature form is required
      is not detectable** — the two DID forms are syntactically identical —
      so no diagnostic is required for it, and none is attempted.
- [ ] `crates/octo-protocol/src/envelope.rs`: the `from_did` doc comment states
      that the field carries the signature-form DID and why.
- [ ] `crates/octo-protocol/src/authorization.rs`: the `signer_did` doc
      comment states the same, replacing "must canonical-form per RFC-0010".
- [ ] `crates/octo-protocol/src/recipient.rs`: the `Domain` doc comment states
      that the field carries the canonical DID.
- [ ] `crates/octo-protocol/src/node.rs`: identity-form helpers exist for the
      three forms and for the join (A1–A4), including the reverse rule —
      signature-form DID → node id by base58btc decode — with tests for each.
- [ ] `crates/octo-protocol/src/signing.rs`: `DOMAIN_RESPONSE_NONCE` exists
      next to `DOMAIN_SIGNATURE` and `DOMAIN_ENVELOPE_ID`, and the response
      nonce is derived from it over
      `responder_node_id || req.envelope_id || response_payload_kind || response_payload`.
- [ ] `crates/octo-protocol/src/node.rs`: a response-envelope construction
      helper exists, implementing A5's **two phases** — the envelope id is
      computed over the unsigned envelope, then the signature is made over that
      id — with tests asserting the recipient, the nonce's distinctness from
      the request's nonce, the nonce's content binding, the expiry bound, and
      the authorization.
- [ ] Response payload kinds are allocated in the same RFC namespace and
      sub-namespace as their request kinds, in the next free slot, and added to
      the payload-kind registry — for every request kind the mesh serves, as
      listed in RFC-0872 A6: the four wallet kinds, the five identity kinds,
      the three capability kinds, `REPUTATION_ANCHOR_QUERY`,
      `PAID_QUERY_VERIFY`, `QUOTA_CAPACITY_REQUEST` and
      `QUOTA_FORWARD_REQUEST`. The three kinds already allocated
      (`IDENTITY_RESOLVE_CHAIN_RESPONSE`, `QUOTA_FORWARD_RESPONSE`,
      `QUOTA_FORWARD_REJECT`) are reused, not re-allocated.
- [ ] Every node that sends a request kind also **serves** the matching
      response kind (Rule G5.6) — the dispatcher's served-kinds check fails
      closed, so a response kind the requester does not serve is undeliverable.
      The registry's per-namespace served-kind lists (`IDENTITY_*`, `WALLET_*`,
      `CAPABILITY_*`, `REPUTATION_*`, `PAID_QUERY_*`) gain the matching
      response kinds; the quota list already serves its two.
- [ ] The request/response distinction is checked where the handlers need it
      (Rule G5.6 and §Error Handling): an envelope that carries a request kind
      where a response is expected is rejected by the receiver's handler.
- [ ] `crates/octo-protocol/src/error.rs` and `crates/octo-protocol/src/dispatch.rs`:
      a `ProtocolError::InvalidRecipient` variant exists, and the dispatcher
      rejects an envelope whose recipient is not this node (including a
      domain-addressed response).
- [ ] `crates/octo-protocol/src/dispatch.rs`: the dispatcher rejects an
      envelope with an empty `authorization` vector (Rule G5.4). Today it
      accepts one — `verify_all` iterates an empty vector and passes.
- [ ] `SpecializedNode` is implemented by the wallet node, the capability
      issuer, the reputation anchor, and the identity resolver.
- [ ] The quota router's peer cache is keyed on node id and the join helper
      lets a cached peer be addressed by domain.
- [ ] `cargo test --workspace --lib` green.

### Type Coverage

| RFC Type / Rule                                 | Implemented By                                                               |
| ----------------------------------------------- | ---------------------------------------------------------------------------- |
| `IdentityForm`                                  | This mission (enum in `octo-protocol/src/node.rs`)                           |
| Identity-form helpers (A1–A4)                   | This mission                                                                 |
| Response-envelope construction (A5, two phases) | This mission                                                                 |
| `DOMAIN_RESPONSE_NONCE`                         | This mission (`octo-protocol/src/signing.rs`)                                |
| Response payload-kind table (A6)                | This mission (kind allocation)                                               |
| Reject kinds (distinct from response kinds)     | This mission (reuse `QUOTA_FORWARD_REJECT`'s precedent)                      |
| Request/response correlation (G5.7)             | No change — `octo-transport` already correlates by the request's envelope id |
| Response-kind service obligation (G5.6)         | This mission (dispatcher config per node type)                               |
| `InvalidDid` form-mismatch diagnostic           | This mission (detectable misforms only)                                      |
| `InvalidRecipient` variant + recipient check    | This mission (`octo-protocol/src/{error,dispatch}.rs`)                       |
| Empty-`authorization` rejection (G5.4)          | This mission (`octo-protocol/src/dispatch.rs`)                               |
| `SpecializedNode` implementations               | This mission (all four node types)                                           |
| Peer-cache keying on node id + domain join      | This mission (`quota-router-core`)                                           |

Every type RFC-0872 defines is accounted for. RFC-0872 defines no other
types; the payload kinds it allocates are listed above as the RFC's A6 table.

## Implementation Guide

The RFC is the specification; this mission's §Acceptance Criteria is the
checklist. No companion guide is required — the change is small enough that
the RFC's §Algorithms and §Key Files to Modify are the guide.

## Claimant

@unclaimed

## Pull Request

#

## Notes

- **What this mission does NOT do.** It does not change the envelope wire
  format. No field is added, removed, or re-encoded. Every envelope already on
  the wire stays valid, because the signature-form DID is what every node
  already sends. The change is that the specification stops contradicting the
  implementation, and that the two places the contradiction was invisible
  (a wrong-form signature and an unbuilt response envelope) become specified
  and testable.
- **Why it was deferred rather than filed open, and why it is open now.** The
  tempting version of this mission is "add the doc comments and the helpers
  now". That part is easy and could be done today. What must not be decided
  before the RFC settles it is the part that only the RFC can settle: whether
  the long-term answer is to make the two DID forms distinguishable on the
  wire (RFC-0872 §Alternatives Considered, options B and C), which is a
  Layer 1 envelope break with a version-tag migration. Implementing the
  helpers before that decision risks encoding the status quo as if it were
  the design. RFC-0872 (Accepted 2026-11-14) took the decision: name the
  forms, keep the wire as it is, and record the wire-format change as Future
  Work F1. The blocker is resolved and the mission is open.
- **What this mission does NOT do.** It does not implement Future Work F1 —
  a form tag on the wire, or the canonical DID in `from_did` with the
  verifying key in a separate field. F1 stays closed until a separate RFC
  takes it up; the helpers this mission adds must keep the two forms
  distinguishable _by field_, because the bytes cannot tell them apart.
- **Related.** The announce wire-contract amendment that this mission's
  dependency (mission 0871f) landed is recorded in RFC-0870 and RFC-0871's
  version histories. The identity-form gap was named there and delegated
  here rather than silently fixed.
