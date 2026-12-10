# RFC-0981 (Networking): A discovery kind may be admitted under a broadcast recipient

## Status

Draft.

This document is a **Draft** and is not Accepted. Nothing in it may be
implemented until it is promoted; per `docs/BLUEPRINT.md` a mission requires an
approved RFC. It is written to answer a measured blocker, not to pre-empt the
review that RFC-0875 and RFC-0876 both require.

## Summary

RFC-0875's Rule G5.11 admits exactly one recipient form — `Direct(the receiver's
node id)` — and RFC-0876's Rule G5.20 adds `Named(the receiver's own canonical
DID)` on a request. Every other form, including `Broadcast`, is refused. The
quota router's announce and capacity gossip are `Broadcast`-addressed **and are
the mesh's discovery bootstrap**, so a node with no configured peers and none
yet discovered has no recipient it may address its first frame to, and its
inbound path cannot be put behind the check set.

This document specifies a narrow third form: an envelope whose `payload_kind` is
in a **normative discovery set** MAY carry `RecipientRef::Broadcast`, and is then
admitted under the **complete** check set, unchanged. It is not a per-node
policy, it does not relax any check, and it does not re-introduce the `Relay`
policy RFC-0875 v1.1 removed.

## Motivation

### The blocker is addressing, not authentication

Mission `the-quota-router-receive-path-authenticates-nothing` proves its AC1
cannot land: RFC-0875's recipient check refuses `RecipientRef::Broadcast`, every
outbound site in the router except the forward-request hop wraps with `Broadcast`,
and the router's announce **is** its discovery bootstrap — so addressing cannot
fix it, because the first frame of the mesh protocol cannot name a recipient that
does not exist yet. Admitting with the node's own id refuses every inbound
announce, gossip, withdraw, response and reject (41 of 63 integration tests).

Four further criteria across three missions are blocked on the same absence:

| Criterion                                                                         | Blocked on                                                     |
| --------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `the-quota-router-receive-path-authenticates-nothing` AC1, and AC2–AC7 through it | an admitted envelope                                           |
| same mission, AC3                                                                 | an origin on the wire — see §What this document does not solve |
| same mission, AC4                                                                 | an authenticated sender identity at the receive site           |
| `the-trust-default-means-no-sender-is-ever-authenticated` AC4                     | an authenticated identity to key the rate limit on             |

### What an admitted envelope already provides

The check set's check 10 is **already an authentication step**, and this is the
observation the blocked criteria were missing. `ReferenceDispatcher::verify_all`
verifies every `Authorization::Signature` over
`signature_preimage(envelope_id, from_did, payload)`, and then binds `from_did` to
the signing key — by `check_key_binding` when a key registry is wired, and
otherwise by refusing `SenderSignerMismatch`. So an envelope that passes the
check set yields **an authenticated signer key**, and `from_did` is bound to it.

RFC-0875's recipient rule is about **addressing** — which node may act on an
envelope — and not about **authentication**. The blocked criteria need the latter.
That is why a narrow recipient amendment unlocks them: it is the only thing
standing between the router and a check set that already authenticates.

### The review that removed broadcast admission asked for exactly this

RFC-0875 v1.0 carried a per-node recipient policy, `Strict` versus `Relay`, so a
relay node could accept a broadcast. Review finding R1-4 (`docs/reviews/rfc-0875-adversarial-review-r1.md`)
removed it, on the measured ground that the motivating case did not exist: the
identity resolver's chain response is correlated by the transport's pending map
and never reaches `handle_envelope`. Its concrete fix states the condition for
re-opening the question:

> Delete `RecipientPolicy::Relay` from this RFC and keep `Strict` as the only
> policy; **if a future protocol genuinely needs broadcast admission, specify it
> then with the concrete inbound path that would carry it.**

The quota router is that concrete inbound path: `QuotaRouterHandler::on_receive`
is a registered `NetworkReceiver`, and `NodeTransport::dispatch` hands it every
inbound payload. This document specifies the admission that R1-4's condition
names, and nothing wider.

## Specification

### Rule D1 — the discovery recipient form

> **Rule D1.** An inbound envelope whose `payload_kind` is a member of the
> **discovery kind set** MAY carry `RecipientRef::Broadcast`. Such an envelope
> MUST be admitted under the complete check set of RFC-0875 Rule G5.9, with no
> check relaxed, skipped or reordered. Every other `payload_kind` MUST be refused
> under `Broadcast` with `ProtocolError::InvalidRecipient`, exactly as Rule G5.11
> requires today.

### Rule D2 — the discovery kind set

> **Rule D2.** The discovery kind set is exactly:
>
> | Kind            | Constant                |
> | --------------- | ----------------------- |
> | router announce | `QUOTA_ROUTER_ANNOUNCE` |
> | router withdraw | `QUOTA_ROUTER_WITHDRAW` |
> | capacity gossip | `QUOTA_CAPACITY_GOSSIP` |
>
> The set is **normative and closed**. A deployment MUST NOT extend it by
> configuration. Adding a kind is an amendment to this document, because each
> addition widens what an unauthenticated observer of the mesh can cause a node
> to do.

A `Broadcast` envelope carrying a kind **outside** this set is refused at the
recipient check, before any handler is selected. This is what keeps D1 from
becoming the `Relay` policy: `Relay` admitted **every** broadcast at a node's
handler, subject only to the served-kind list and the authorization check, and
R1-4 measured that as a policy hole opened for a benefit that did not exist.

### Rule D3 — admission still yields an authenticated sender

> **Rule D3.** A discovery-kind envelope admitted under Rule D1 MUST satisfy
> RFC-0875's authorization rule unchanged. An envelope whose `authorization`
> vector contains no `Authorization::Signature` MUST be refused, because a
> `Capability`, a `Proof` or a `ThresholdSignature` vector binds nothing to
> `from_did` and would make the admitted sender anonymous.

This is the rule that makes D1 worth having. RFC-0875's check 10 is
signature-only by design and states that a `Capability`, a `Proof` or a
`ThresholdSignature` is **not** verified by it, leaving that to the consuming
handler. For the four specialized nodes that is a deliberate delegation. For a
discovery kind it would be a hole: the whole purpose of admitting the envelope is
to learn who sent it. Rule D3 therefore refuses the empty and non-signature
vectors on discovery kinds, and RFC-0875's own reasoning supports it — an
envelope with no authorization has nothing to verify, and admitting it "is what
makes an authorization-stripped copy of a captured envelope admissible".

### Rule D4 — a node id is bound to a key by an admitted announce

> **Rule D4.** A receiver that admits a discovery-kind envelope under Rule D1
> MUST record the binding `(envelope.from_did → signer key)` the check set
> established, together with the `node_id` the payload asserts. A later
> envelope from that `node_id` MUST NOT be treated as authenticated unless its
> signing key is the one the binding recorded.

This rule exists because the router's `node_id` and its signing key are
**different values today**: `QuotaRouterNodeBuilder::build` draws `identity_key`
from `rand::thread_rng()`, while `node_id` is separately configured. So an
authenticated signer key does not by itself name a `RouterNodeId`, and the
binding has to be recorded rather than derived. The admitted announce is what
carries it, which is why D1 and D4 are one change and not two.

### Rule D5 — a forward response carries its origin

> **Rule D5.** `ForwardResponsePayload` MUST carry the `origin_node` of the
> request it answers, as a `RouterNodeId`. A receiver that holds a pending
> entry for `request_id` MUST refuse a response whose `origin_node` does not
> equal the recorded entry's, and MUST NOT complete the entry.

**This rule amends RFC-0870's `ForwardResponsePayload`, and it is the only
change to it.** RFC-0981 therefore amends two accepted documents: RFC-0875's
recipient rule (D1–D3) and RFC-0870's response payload (D5).

**Why this is a section here and not its own RFC.** The criterion applied is
whether the change has an independent normative surface — whether it can be
specified without reference to the rest of this document. D5's field cannot. An
origin is only worth comparing if it is **authenticated**, and what
authenticates a sender at this receive site is D3 and D4. A standalone document
would either restate D3/D4 or depend on this one, and in both cases the origin
check's meaning would be defined elsewhere. Measured, the alternative is not
hypothetical: `ForwardRejectPayload` already carries `peer_id`, and
`handle_forward_reject` already reads it — into `request_capacity_from`, whose
body is `let _ = peer_id;`. The field is on the wire, is read, and changes
nothing, because nothing binds it to an identity. D5 without D3/D4 would be
that same shape a second time.

**What D5 does not claim.** The comparison is against an origin the responder
asserts, authenticated only insofar as D3 and D4 bind the responder's key to a
node id. This document does not claim that D5 alone stops a peer that is not the
addressed hop from completing an entry it observed: forward requests are
addressed to the one peer the name resolved to, while outcomes are broadcast, so
whether a non-addressed peer can learn `origin_node` and `request_id` depends on
what the transport exposes — which this document does not measure. D5 raises the
bar and is worth specifying; it is not proven to be a boundary, and a claimant
must not record it as one.

## Rationale

### Why a kind-scoped rule rather than a node-scoped policy

RFC-0875 v1.1's stated reason for removing the policy is that "the recipient rule
is single and fail-closed, so there is nothing to configure". A per-node policy
makes the rule configurable, and a configurable recipient rule is what R1-4
measured as a hole. A **kind-scoped** rule keeps the rule single: there is still
no per-node dimension, the admissible set is normative and closed, and a
deployment cannot widen it. The discriminator is the envelope's own
`payload_kind`, which is authenticated by the same signature that authenticates
the sender.

### Why not address the discovery bootstrap instead

The measured alternative is to stop broadcasting and address each frame. The
mechanism exists — `wrap_outbound_envelope_to` takes a `RecipientRef` and
`PeerCache::canonical_did_for` derives a canonical DID from a node id. It cannot
work for the bootstrap, and the reason is structural rather than an implementation
gap: the router's announce **is** how peers are learned, so a node with no
configured peers and none yet discovered has no recipient to name. Discovery
needs an admissible recipient form, or it cannot exist.

### Why not re-introduce `Relay`

`Relay` made every broadcast admissible at a node's handler. D1 admits three
named kinds, at one rule, with the authorization rule strengthened by D3 rather
than weakened. The two differ in what an attacker who can inject a frame can
cause: under `Relay`, any broadcast kind reaches a handler; under D1, an injected
discovery frame must still carry a valid signature from a key that names its own
`from_did`.

### What this document does not solve

**AC3 of the receive-path mission is answered by Rule D5**, and only in part —
see §Rule D5's "What D5 does not claim".

**The rate-limit criteria need D4 to hold, not just D1.** Keying a limiter on an
authenticated identity requires the binding D4 records. D1 alone admits the
envelope; D3 makes the sender authenticated; D4 is what turns an authenticated
key into an identity a limiter can charge. A claimant should treat the three as
one unit.

## Implementation

Path from RFC to missions, once this document is Accepted:

- **Mission 1 — the discovery recipient form.** Add the Rule D1/D2 arm to the
  recipient check in `crates/octo-protocol/src/dispatch.rs`, with a test per
  discovery kind admitted and a test per non-discovery kind refused under
  `Broadcast`. The rule is single and fail-closed; no configuration is added.
- **Mission 2 — the discovery authorization rule.** Rule D3's refusal of an
  empty or non-signature authorization vector on discovery kinds, with tests
  covering `Capability`, `Proof`, `ThresholdSignature` and the empty vector.
- **Mission 3 — the key binding.** Rule D4's `(from_did → signer key, node_id)`
  record, and the refusal of a later envelope from that `node_id` under a
  different key.
- **Mission 4 — the response origin.** Rule D5's `origin_node` field on
  `ForwardResponsePayload`, the comparison in `PendingRequests::complete`, and a
  test per direction. This amends RFC-0870's payload and is a wire change.
- **Mission 5 — the router's inbound path behind `admit`.** With Missions 1–3
  landed, `the-quota-router-receive-path-authenticates-nothing` AC1 becomes
  satisfiable, and AC2, AC4, AC5, AC6 and AC7 land with it. That mission's
  implementation is preserved at `stash@{0}` and was written against a
  check set that did not yet admit discovery kinds. Mission 4 lands AC3.

## Impact

**Breaking changes.** None on the wire: `RecipientRef::Broadcast` already exists
and is already produced; this document makes it admissible for three kinds. No
field is added, removed or retyped, and no envelope changes shape. The tree is
pre-production, so there is no compatibility window and no dual-write period.

**Behaviour change.** A router that puts its inbound path behind `admit` will
refuse discovery frames it currently accepts. Any frame that does not carry a
valid `Authorization::Signature` will be refused where it is accepted today —
that is Rule D3 doing its work, and it is the point.

**Dependencies.** RFC-0875 (the check set, Rule G5.9 and the recipient rule this
document amends), RFC-0876 (Rule G5.20, the `Named` form). RFC-0875 lists
RFC-0876 as required for Phase 2 on the identity resolver, and RFC-0875's own
ordering rule requires the pair to reach Accepted in the same cycle or both stay
at Draft; a third document amending the same rule should be promoted atomically
with them.

## Related RFCs

- RFC-0871
- RFC-0872
- RFC-0875
- RFC-0876

## References

- `docs/reviews/rfc-0875-adversarial-review-r1.md` — R1-4, the removal of the
  `Relay` policy and the condition for re-opening broadcast admission.
- `docs/reviews/rfc-0875-adversarial-review-r2.md` — R2-11, the quota router as
  a fifth receiver, and R2-13 on the strength of the evidence for the removal.
- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R-5,
  R-13, R3-G.
- `missions/open/the-quota-router-receive-path-authenticates-nothing.md` — the
  proof this document answers.
- `missions/open/the-trust-default-means-no-sender-is-ever-authenticated.md` —
  AC4, blocked on the same absence.

## Version History

| Version | Date       | Changes                                                                                                                                                                                     |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.1    | 2026-12-10 | Initial draft. Specifies the discovery recipient form (D1), the closed kind set (D2), the discovery authorization rule (D3) and the key binding (D4).                                       |
| v0.2    | 2026-12-10 | Adds Rule D5, the `origin_node` field on `ForwardResponsePayload` and the comparison in `PendingRequests::complete`, with the measured reason it is a section here rather than its own RFC. |
