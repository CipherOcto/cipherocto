# RFC-0982 (Networking): The quota router's served kinds are admissible under a broadcast recipient, with bound outcomes

## Status

Accepted (2026-12-18), v0.10.

**This document's rules are implemented in the tree (v0.9).** The addressed-send
carrier D7c requires has landed: `PlatformAdapter::send_message_to_peer`
addresses one named peer, `TcpAdapter` resolves that peer id through the
deployment-configured node-id table to one endpoint and writes to that endpoint
only, and `PlatformAdapterBridge::send_to_peer` surfaces
`TransportError::Unsupported` for an adapter that cannot address one peer so
`NodeTransport` fails closed with `PeerUnbound` rather than falling back to the
fan-out. The addressing decision is that the peer's node id is bound to its
endpoint by deployment configuration at the transport adapter; no address is
published on the wire and no directory is consulted. D1, D1a, D1b, D1c, D2, D3's
read of `broadcast_admitted_kinds`, D7, D7a, D7b, D7c, D8, D8a and D9b are in the
tree, and the two bounds D1c's gate names (FW-0981-7) are closed.

**This document was split out of RFC-0981.** RFC-0981 carries the rules that do
not depend on the addressed-send carrier: the signature requirement, the
signer-derived identity binding, the inbound work bounds, and the legacy-form
deletion. **RFC-0981's ten adversarial review rounds are the review history of
the combined document**; this document inherits the measured facts and the
corrections, not the disposition tables.

**Why the split, stated because a reader will ask.** This document's rules D2 and
D9b are inert without D1: if `Broadcast` is refused at check 6 outright,
`broadcast_admitted_kinds` is never consulted, and no discovery frame ever
reaches the reservation block, because `Broadcast` is refused before it. So D2
and D9b travel with D1 rather than staying behind as rules that would look
implementable and do nothing. D3 splits in the same way: its signature
requirement is independent and load-bearing on its own and stays in RFC-0981,
while its read of `broadcast_admitted_kinds` travels here.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

A quota router's announce **is** its discovery bootstrap: the first frame of the
mesh protocol cannot name a recipient that does not exist yet. RFC-0875's
recipient check refuses `RecipientRef::Broadcast` at check 6, so once the router
runs behind the check set (RFC-0981's D11 wires `admit` into `on_receive`), its
Broadcast frames would be refused there — even the announce that bootstraps
discovery. This document admits the router's own served kinds under `Broadcast`,
and binds the two amplifications that admission would otherwise expose — the
forward outcome and the capacity-request reply — to state the receiver owns.

It admits **nothing** beyond that. No check is relaxed, skipped or reordered.
The admission is gated on an operator flag that defaults unset and that this
document cannot verify. The addressed carrier D7c requires has landed (D7c).

## Motivation

### The blocker is addressing, not authentication

Mission `the-quota-router-receive-path-authenticates-nothing` proves its AC1
cannot land: RFC-0875's recipient check refuses `RecipientRef::Broadcast`, the
router's frames wrap with `Broadcast`, and the router's announce is its
discovery bootstrap. Addressing cannot fix it, because the first frame of the
mesh protocol cannot name a recipient that does not exist yet.

### RFC-0875's own argument against broadcast admission, and why it does not apply here

RFC-0875 §Alternatives Considered, the `Relay` row, clause (iii), argues that a
broadcast-admitting policy "buys nothing".

**The blockquote below is RFC-0875's own wording, reproduced to be answered.** Its
phrase "in production" is RFC-0875's, not this document's: nothing in this tree is
in production, and the tree is pre-production throughout. The quotation is also
an excerpt — it elides RFC-0875's served-kind citation — so it is not the clause
in full.

> (iii) the only Broadcast-addressed envelopes the tree produces in production
> are the announce envelopes (`crates/octo-protocol/src/node.rs:399-408`,
> `crates/quota-router-core/src/node/envelope_v2.rs`) — the Broadcast envelopes in
> `crates/octo-identity-resolver-node/tests/cross_node_chain.rs` and in the quota
> router's own tests are **test-only** fixtures — and no node serves an announce
> kind in its served-kind set […] so an announce is refused by check 5 regardless
> of the recipient rule. A policy that admits a broadcast buys nothing and opens
> the handler to mesh-wide traffic.

**The premise — "no node serves an announce kind in its served-kind set" —
holds today, and is the declaration D2 corrects for the quota router.**
`QuotaRouterHandler`'s `New`-branch dispatch table routes `QUOTA_ROUTER_ANNOUNCE`,
`WALLET_ANNOUNCE`, `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE` and
`CAPABILITY_ANNOUNCE` to `handle_router_announce`, and the router builds its own
announce through `RouterAnnounceBuilder` and `wrap_outbound_envelope`. Its declared
`ROUTER_SERVED_PAYLOAD_KINDS`, however, lists only three service kinds, and its
comment says the announce kind "is not a served kind — it is how the announce
travels". **D2 defines the router's `DispatcherConfig.served_kinds` from the
`New`-branch dispatch table, which includes the five announce kinds** (see §D2,
"What populates the router's `served_kinds`"). Once D2 is applied, the router
serves announce kinds, so RFC-0875's clause (iii) premise does not hold for it
and the "buys nothing" conclusion does not follow.

**The second half of clause (iii) is the real cost and this document pays it.**
"Opens the handler to mesh-wide traffic" is a ground for removing the policy,
not a description. RFC-0981 answered that ground with a signature requirement
and a signer-derived identity binding; this document answers the residual
amplification with D7, D8 and D9b, and states plainly what those rules do not
bound.

## Specification

### System Architecture

```mermaid
graph TD
    IN[inbound frame] --> CHG[D9 budget charge<br/>first statement of on_receive<br/>before classify_envelope<br/>unconditional, pre-signature]
    CHG --> C1[check 1b envelope id]
    C1 --> C5[check 5 serves]
    C5 --> C6[check 6 check_recipient<br/>D1 arm + D1c flag<br/>operator assertion, requires RFC-0981's D3, D4 (gated on D4b), D4a, D5, D6, D9, D9a, D10 and D11, D7, D8 and D9b, FW-0981-4's carrier<br/>and FW-0981-7's two bounds]
    C6 --> AD[admit]
    AD --> C8[check 8 reservation<br/>D9b fenced set for the 7 discovery kinds]
    C8 --> C9[check 9 nonce window]
    C9 --> C10[check 10 authorization<br/>D3 signature arm<br/>reads broadcast_admitted_kinds]
    C10 --> H[handler]
    H --> OUT[outcome: D7 token binding]
    H --> REP[capacity reply: D8 budget]
```

### Rule D1 — the router's served kinds may be broadcast-addressed

> **Rule D1.** An inbound envelope whose `payload_kind` is a member of the
> **router served-kind set** (Rule D2) MAY carry `RecipientRef::Broadcast`. Such
> an envelope MUST be admitted under the complete check set of RFC-0875 Rule
> G5.9, with no check relaxed, skipped or reordered. Every other `payload_kind`
> MUST be refused under `Broadcast`. D1 forbids reordering the checks.

**Which variant a refused Broadcast frame produces depends on the receiver.**
Check 5 (`serves`) runs **before** check 6 (`check_recipient`), so the variant
turns on whether the receiver serves the kind at all:

| Receiver's `served_kinds` contains the frame's kind? | Is the kind in D2?                          | Refusal variant                                       |
| ---------------------------------------------------- | ------------------------------------------- | ----------------------------------------------------- |
| no — at any receiver                                 | either                                      | `UnknownPayloadKind` at check 5                       |
| yes — the quota router                               | yes, D2's eleven                            | reaches check 6; D1's arm admits or refuses there     |
| yes — wallet, identity-resolver, anchor, issuer      | no, their served kinds are disjoint from D2 | passes check 5, refused `InvalidRecipient` at check 6 |

**The key is whether the receiver serves the kind, not whether the kind is in
D2.** A Broadcast `QUOTA_FORWARD_REQUEST` — a **D2** kind — is refused
`UnknownPayloadKind` at check 5 by the wallet node, because the wallet does not
serve it. **D1's check-6 admission claim is scoped to a receiver whose
`served_kinds` is D2's set.** TV-0982-4, TV-0982-5 and TV-0982-6 are keyed to
match.

> **Rule D1a (served kinds, a precondition of D1).** A receiver admitting a Rule
> D1 envelope MUST have a **non-empty** `DispatcherConfig::served_kinds` that
> contains the envelope's kind. An empty list is treated as permissive by the
> dispatcher and would make check 5 vacuous, so D1 does not apply to a receiver
> whose list is empty.

> **Rule D1b (unset node id).** A receiver whose `DispatcherConfig::node_id` is
> unset MUST refuse a Rule D1 envelope with `ProtocolError::InvalidRecipient`,
> exactly as RFC-0875 Rule G5.12 requires for every other inbound envelope.

> **Rule D1c (the gate on D1).** D1 MUST NOT be enabled on a receiver until
> RFC-0981's D3, D4, D4a, D5, D6, D9, D9a, D10 and D11 are enabled on that
> receiver, and D4 is itself gated on D4b. D1 MUST NOT be enabled until D7, D8
> and D9b below are enabled.
> **D1 MUST NOT be enabled until FW-0981-4's addressed carrier exists and
> confines delivery to one peer**, because D7 cannot be enabled before it and D1
> admits the very frames D7 exists to bind.
>
> **D1c is an operator assertion, not a derived predicate.** `DispatcherConfig`
> MUST carry a `broadcast_admission_enabled` flag, **defaulting to unset**, that
> the D1 arm requires. The flag gives the gate a representation, but **nothing
> derives it from the presence of the rules it gates** — those rules live in
> `quota-router-core`, and `DispatcherConfig` cannot see them. Setting the flag is
> an operator act that this document cannot verify.
>
> **D1c's gate enumeration is incomplete by construction.** FW-0981-7's two
> bounds — the uncapped `seen_nonces` map and the fenced reservation set's
> unstated bound — are also preconditions of D1, because D1 is what makes
> broadcast frames reach checks 8 and 9 for the first time. **A deployment MUST
> NOT set the flag until they are closed as well**, and the flag cannot represent
> that, for the same reason it cannot represent the rules above. This document
> declines to add a second flag.

### Rule D2 — the router served-kind set

> **Rule D2.** The router served-kind set is exactly the eleven kinds
> `QuotaRouterHandler`'s `New`-branch dispatches: `QUOTA_FORWARD_REQUEST`,
> `QUOTA_FORWARD_RESPONSE`, `QUOTA_FORWARD_REJECT`, `QUOTA_CAPACITY_GOSSIP`,
> `QUOTA_CAPACITY_REQUEST`, `QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
> `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`,
> `QUOTA_ROUTER_WITHDRAW`.
>
> The set is the router's `New`-branch dispatch table. **Closure is not enforced
> by any mechanism in this document, and no rule here claims it is.** Adding a
> kind is an amendment to this document; a deployment that widens the set by
> construction is outside this document's contract and is recorded as an open
> item, not defended against.

**The normative anchor is the `on_receive` `New`-branch match, and nothing
else.** An implementer MUST NOT anchor on `QUOTA_PAYLOAD_KINDS` or
`is_quota_payload_kind`, which is a **different, narrower** list of seven kinds
that contains only one of the five announce kinds.

**D2's carrier, stated at the strength it actually has.** D1's arm tests
`payload_kind ∈ D2`, and D2's set must reach `check_recipient` in
`octo-protocol`. Hardcoding the eleven kinds in `octo-protocol` is the Layer A/B
dependency on Layer C that RFC-0981's D3 forbids. **The carrier is a per-receiver
set supplied at construction, held in `DispatcherConfig.broadcast_admitted_kinds`.**

**Closure is not enforced, and three attempts to enforce it failed.** Each was
measured as not delivering an enforcement point:

- A `pub Vec` with a public setter is widenable by an operator (settled as accepted: FW-0981-6 withdrawn).
- A **private** field removes the setter but not the argument: the constructor
  must take the set from its caller, so a public constructor with a
  caller-supplied parameter is a public setter by another name. Privacy also
  makes struct-literal construction outside the defining module impossible, which
  breaks eight external sites — the four specialized node crates, the
  router's own construction and three integration-test files — for no security
  gain, since those nodes need an **empty** broadcast set that D2's router
  constructor cannot supply.
- A const assertion against a sealed type is **not adopted**: it would require a
  new type in `octo-protocol` whose only constructor lives in
  `quota-router-core`, which is the Layer A/B dependency on Layer C that
  RFC-0981's D3 forbids, expressed as a type instead of a constant.

**D2 therefore claims the anchor and the set, and does not claim closure.** The
security property that survives is narrower: D1's arm admits only kinds present
in the receiver's `broadcast_admitted_kinds` field, and D3's arm reads the same
field, so a receiver admits a broadcast kind only when that field contains it —
and, because the field is `pub`, only until some holder mutates it. What a
deployment can do is build itself with a wider set, or write the field after
construction. **Bounding either is settled as not claimed: FW-0981-6 is
withdrawn.** A deployment that widens the set is outside this document's
contract, and no enforcement mechanism is owed at this layer.

**Round 10 measured a further consequence of the adopted carrier.**
`DispatcherConfig` is an exhaustively-literal struct whose fields are all `pub`,
so a `pub` field is writable after construction. D2's surviving property — that
the set is _supplied at construction_ — is therefore false for the carrier this
document adopts. D2 claims the anchor and the set, and claims nothing about
immutability.

**D3's arm names its field.** D3's authorization arm reads
`broadcast_admitted_kinds`, **not** `served_kinds`. No section named which field
D3 reads, leaving an implementer free to read `served_kinds` and re-open the
finding at the four specialized nodes.

**The eleven kinds need a construction mechanism, and the obvious test is not
constructible.** The `New`-branch dispatch table is a `match`, not a `const`.
An implementer MUST declare the eleven kinds as a `pub const` in
`quota-router-core`. **A test asserting set-equality between that const and the
`New`-branch match arms is not constructible**: Rust has no reflection over match
arms, and the arms cannot be lifted into a `const`. The achievable test is a
behavioural probe from the const into the match, plus an explicit negative list —
which detects a kind in the const that the match does not dispatch, but **not** a
twelfth arm added to the match. That residual drift is detectable only by review,
and this document says so rather than claiming a test that cannot be written.

**What populates the router's `served_kinds`.** The router advertises a
three-kind `ROUTER_SERVED_PAYLOAD_KINDS`, and its own comment records that the
announce kind is not a served kind but how the announce travels — yet D2 includes
all five announce kinds. The `DispatcherConfig` the router builds MUST therefore be
derived from the `New`-branch dispatch table, not from
`announce.served_payload_kinds`, and the two sets MUST NOT be assumed equal.

**Why the set is all eleven.** A narrower seven-kind set with the other four
required to be addressed was measured as unimplementable. Every kind the router
dispatches must be admissible for its inbound path to run the check set at all, so
the set is the dispatch table. What admission would otherwise expose is closed by
D7 and D8 rather than by removing kinds.

### Rule D3 — the authorization arm reads the broadcast set

> **Rule D3 (the part of RFC-0981's D3 that travels here).** For an envelope
> admitted under D1, the authorization arm MUST read
> `DispatcherConfig.broadcast_admitted_kinds` and MUST NOT read `served_kinds`.
> RFC-0981's D3 — exactly one `Authorization::Signature` and no other entry —
> applies unchanged and is not restated here.

### Rule D7 — an outcome completes only on an unguessable token

> **Rule D7.** An **originating** node MUST derive
> `ForwardRequestPayload.request_id` from a **CSPRNG**, as 32 bytes, at
> `QuotaRouterNode::route()`. It MUST NOT derive it from caller-supplied
> material or from a coarse clock. A receiver completes, rejects, or releases a
> relay slot **on `request_id` alone**, and MUST refuse an outcome whose
> `request_id` matches no live entry.
>
> **Rule D7a (the emit-side constraint that makes the token a secret).** A node
> MUST NOT emit `QUOTA_FORWARD_REQUEST` under `RecipientRef::Broadcast`. The
> request is emitted addressed — `route()` and `relay_forward()` both wrap with
> `RecipientRef::Named` — so the token is disclosed to the mesh only by the
> **outcome**, which `send_forward_response` and `send_forward_reject` broadcast
> through `send_best`, and only once the legitimate outcome has already been
> produced. A receiver MAY still admit a Broadcast-addressed forward request
> under D1; D7a constrains emission, not admission.
>
> **Rule D7b (hop invariance).** A relay MUST preserve `request_id` unchanged
> and MUST NOT re-derive it. It already does: `relay_forward` clones the request
> and re-wraps it, changing only `ttl` and `hop_count`. **D7's derivation MUST
> therefore bind the originating node only** — read as binding every node, it
> would contradict D7b.
>
> **Rule D7c (the precondition D7 rests on, stated as a precondition).** D7's
> secrecy argument requires that an addressed send reaches **exactly one peer**.
> **D7 MUST NOT be enabled on a node until a transport adapter provides the
> addressed carrier and confines delivery to one peer.** The carrier is
> `PlatformAdapter::send_message_to_peer`, overridden by `PlatformAdapterBridge`
> as `NetworkSender::send_to_peer` and implemented by `TcpAdapter`, which binds
> a peer's node id to one endpoint from deployment configuration and writes only
> to that endpoint. The addressing decision is that binding: no address is
> published on the wire and no directory is consulted. A sender that cannot
> address one peer answers `Unsupported`, which `NodeTransport` skips, and the
> send fails closed with `PeerUnbound` rather than falling back to the fan-out
> that D7a forbids for the request.

**Two harness senders do confine delivery, and neither discharges D7c.**
`crates/quota-router-integration-tests/src/lib.rs` and
`quota-router-e2e-tests/src/lib.rs` each override `send_to_peer` in a `src/lib.rs`
with no `#[cfg(test)]` gate, and each selects exactly one inbox by peer id. They
differ in the error: the integration sender returns `PeerUnbound` for any other
peer, while the e2e sender returns `Unsupported` for an unknown peer **and** for
self-delivery. Both still fail closed with `PeerUnbound` from
`NodeTransport::send_to_peer`: the loop skips `Unsupported`, records any other
error such as `PeerUnbound`, and returns `PeerUnbound` when no sender was
attempted or when the recorded error is `PeerUnbound`. They are **not transport adapters**: they exist to make
forwarding testable in-process, they are not a Layer D carrier, and D7c's gate is
about the adapter a deployment would ship.

**D7 is a bearer-token binding, and it is the only one the topology supports.**
Three candidates were measured and two are defeated:

| Candidate binding                | Verdict                                                                                                                                                                                                                              |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| the request's `envelope_id`      | **Defeated.** `relay_forward` re-wraps the cloned request in a new envelope, so the responder's id is never the origin's; and `pending.insert` precedes `wrap_outbound_envelope_to`, so no id exists at the only non-test write site |
| the responder's signing identity | **Defeated.** Across a relay hop the origin does not know the final responder, and outcomes are broadcast, so the identity that signs is not one the origin recorded                                                                 |
| an unguessable `request_id`      | **Sound in principle, conditional in practice** — hop-invariant, and not disclosed before the legitimate outcome, **but only once D7c's carrier precondition holds**                                                                 |

**Why the current `request_id` is not a token.** It is
`blake3(consumer_id ‖ monotonic_now())` at `QuotaRouterNode::route()`, where
`monotonic_now()` is `elapsed().as_secs()` — **one-second granularity** — and
`consumer_id` is caller-supplied. It is also sent in cleartext. So any mesh
member can guess or replay it and complete or deny an in-flight forward.

**D7 also closes the relay-slot release.** `handle_forward_response` and
`handle_forward_reject` call `release_relay_forward` **before** `pending.complete`
and `pending.reject`, and `release_relay_forward` removes by `request_id` alone.
That lets a peer naming a guessable `request_id` free a live relay slot and so
defeat `max_concurrent_forwards`. Under D7 the `request_id` comparison **is** the
check, so the ordering is no longer a hole.

**What D7 does not deliver, stated plainly.** It does not authenticate the
responder. A node that receives the addressed request — or that observes the
outcome broadcast — learns the token and can answer a request it was not asked.
The attacker must therefore be a mesh member holding a key, the effect is
confined to the requester's own in-flight forward, and no third-party state is
mutated. **AC3 of the receive-path mission remains open**: AC3 asks that
`complete` refuse a response whose **origin** differs from the recorded
`origin_node`, and D7 does not compare origins.

### Rule D8 — a reply must not be an unbounded amplification

> **Rule D8.** `handle_capacity_request` MUST NOT emit a mesh-wide broadcast as
> its reply unless **both** of the following hold:
>
> 1. the reply's `known_peers` list is capped at a **stated constant** the
>    handler does not read from the payload; and
> 2. the receiver's **own** global outbound reply budget has a remaining
>    allowance, and the reply decrements it.
>
> A receiver that cannot satisfy both MUST refuse the request rather than emit
> the reply. **D8 does not delegate its bound to RFC-0981's D9** — D9 bounds
> admitted **inbound** frames, and has no outbound dimension. **D8 owns its own
> budget state.**

**D8 is scoped to `QUOTA_CAPACITY_REQUEST`, deliberately.** A wider rule text —
"a handler that answers a request" — also covered the forward outcome, and
`ForwardResponsePayload` and `ForwardRejectPayload` have **no `known_peers`
field**, so clause 1 was unsatisfiable for them and D8 as written forbade the
very outcome broadcast D7's design depends on.

`handle_capacity_request` ignores its payload and answers through `send_best`
with a gossip frame carrying up to 32 `known_peers` and full capacity lists.
**No tree path sends `QUOTA_CAPACITY_REQUEST`** — it is receiver-only and
`request_capacity_from` is a no-op — so the amplifying frame is the **reply**,
not the request.

### Rule D8a — the forward outcome's amplification is bounded

> **Rule D8a.** A receiver MUST gate the local-dispatch branch of
> `handle_forward_request` by the same `max_concurrent_forwards` slot admission
> the relay branch uses (`try_admit_relay_forward`, released when the outcome is
> sent or the provider call fails), so a Broadcast-admitted
> `QUOTA_FORWARD_REQUEST` cannot force unbounded concurrent
> `provider.completion` work. A receiver MUST NOT emit a `ForwardResponsePayload`
> whose `response` field exceeds a stated constant of 1 MiB; an over-ceiling
> completion is answered with `ForwardRejectReason::PayloadTooLarge` instead of
> a broadcast outcome. A `ForwardRejectPayload` is a fixed-size frame (request
> id, peer id, reason) and is bounded by its shape. Both bounds are
> receiver-owned and are enforced where the local-dispatch branch runs; neither
> delegates to RFC-0981's D9, whose budget bounds admitted inbound frames and
> not outbound work.

### Rule D9b — the discovery-kind reservation fence

> **Rule D9b.** The discovery kinds are exactly these **seven**: the five announce
> kinds (`QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
> `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`),
> `QUOTA_CAPACITY_GOSSIP` and `QUOTA_ROUTER_WITHDRAW`. The **four** non-discovery
> kinds are `QUOTA_FORWARD_REQUEST`, `QUOTA_FORWARD_RESPONSE`,
> `QUOTA_FORWARD_REJECT` and `QUOTA_CAPACITY_REQUEST`. **D9b governs the fenced
> reservation set only: the seven discovery kinds go into the fenced set and the
> four non-discovery kinds stay in the general seen-id set. D9b does not scope
> the budget, which RFC-0981's D9 charges unconditionally.**

**The fence is populated where the kind exists, not at the budget's charge site.**
The fenced reservation set is written inside `admit`, where `envelope.payload_kind`
is in scope. That is why D9b can enumerate seven kinds while D9 charges
unconditionally.

**The fence covers seven kinds, not eleven, and the four non-discovery kinds stay
in the general set.** A flood of `QUOTA_FORWARD_REQUEST` therefore evicts
**general** reservations. The fence's guarantee is narrow: it stops a discovery
flood from evicting a general reservation, and nothing more. TV-0982-13 is scoped
to match.

**The fence needs a kind parameter that the cache does not have.**
`has_envelope_id`, `record_envelope_id` and the crate-private
`release_envelope_id` each take only an envelope id. Populating a second set
requires all three to become kind-aware, and `release_envelope_id` runs on
authorization failure — so without it a refused discovery frame leaves a stale
reservation in the wrong set. An implementer MUST make all three kind-aware, and
the external caller in the admission test must be updated with them.

**The lookup MUST consult both sets, not the kind's set alone.** A kind-aware
`has_envelope_id` that consults only the set the frame's kind maps to would break
the guarantee across the partition: an envelope id recorded in the general set
would not be seen by a lookup routed to the fenced set, and RFC-0875's Rule G5.16
("at most one delivery of a given envelope id reaches a handler") would no longer
hold for any id that can be presented under two kinds. **The reservation is
therefore partitioned by which set a frame _enters_, never by which set a lookup
_searches_.** `has_envelope_id` MUST return true if the id is present in **either**
set; `record_envelope_id` MUST write to the set the kind selects; and
`release_envelope_id` MUST remove the id from **both** sets, because it runs on
authorization failure and cannot know which set a later replay would consult.

**This is a displacement of RFC-0875's Rules G5.15 and G5.16, and it is
declared in §Dependencies.** G5.15 requires an atomic reservation with rollback and
G5.16 requires at most one delivery of a given envelope id. Partitioning the
reservation into two sets makes both rules depend on the both-sets lookup above;
§Dependencies declares that displacement; §Promotion Path condition 9 carries it.
`has_envelope_id` consults both sets, `record_envelope_id` writes to the kind's
set, and `release_envelope_id` removes from both.

**The fence is a fence, not a replay defence.** A bounded discovery reservation
set stops a flood from evicting a **general** reservation. It does **not** stop
replay of a captured announce: the set is bounded, so a flood can evict a captured
announce's id inside it, and `announce_is_fresh` then admits the replay inside its
freshness window, re-entering the peer cache as `PeerTrust::Verified`. Closing that
needs a per-sender sequence or an authenticated sender key.

**The fence must not invert the layer model.** `ValidationCache` holds a single
seen-id set in `octo-protocol`, while D2's normative anchor is
`QuotaRouterHandler`'s `New`-branch in `quota-router-core`. D9b therefore MUST NOT
require `admit` to classify the seven discovery kinds from a hardcoded copy of the
router's dispatch table — that would be a Layer A/B dependency on Layer C.

**The set reaches `admit` through a `ValidationCache` builder, and through nothing
else.** `ReferenceDispatcher::new` takes the cache **by value**, so a
`ValidationCache` builder injects the set with no signature change at all. The
builder is therefore the carrier, the constructor-argument change is withdrawn,
and no `ReferenceDispatcher::new` call site changes. An implementer MUST NOT
satisfy D9b by passing the discovery-kind set through `DispatcherConfig`.

## Dependencies

**Requires.**

- **RFC-0981** — D9b depends on D9's global budget existing, and D1c gates D1 on
  RFC-0981's D3, D4, D4a, D5, D6, D9, D9a, D10 and D11. RFC-0981 must be
  promoted first.
- RFC-0870, RFC-0871, RFC-0872, RFC-0875, RFC-0876, RFC-0979 — as RFC-0981
  requires them.

**Amends.**

- **RFC-0876 Rule G5.20** — the recipient rule, which restates RFC-0875's Rule
  G5.11 and itself refuses `Broadcast`. D1 amends G5.20, and RFC-0875's G5.11 as
  the rule G5.20 restates. **G5.20's sentence "The rule has no policy dimension"
  is qualified**: D1 introduces a kind-scoped exception, and the admitted set is
  a caller-supplied `pub` field on `DispatcherConfig` that is writable after
  construction (FW-0981-6 withdrawn: widening is outside the contract), so a
  deployment can widen the admitted set without amending this document. The exception is therefore deployment-controlled in
  substance, and this document declares it as a policy dimension rather than
  claiming otherwise.
- **RFC-0872 Rule G5.1, for the two outcome kinds.** A conforming RFC-0872
  responder addresses its response `RecipientRef::Direct` to the requester. D7's
  design broadcasts the outcome.
- **RFC-0872 Rule G5.7, for the two outcome kinds.** G5.7 correlates a request
  and its response by the **request's** envelope id. That binding is defeated —
  `relay_forward` re-wraps the cloned request into a new envelope, and
  `pending.insert` precedes the wrap at the only non-test write site — and D7
  correlates outcomes by `request_id` instead.
- **RFC-0871 §Node Role, for the five announce kinds.** That section makes a
  node's role the set of payload kinds it serves, and states that an announce MUST
  NOT travel under a _service_ kind. D2 puts all five announce kinds into the
  router's `served_kinds`, so an announce now travels under a served kind.

- **RFC-0875 Rules G5.15 and G5.16, declared as displaced.** D9b partitions the
  envelope-id reservation into a fenced discovery set and a general set, so
  G5.15's atomic reservation with rollback and G5.16's at-most-one delivery
  depend on a lookup that consults **both** sets. D9b requires that both-sets
  lookup and a release that removes from both, which restores both rules; the
  displacement is declared here and carried by §Promotion Path condition 9.

**RFC-0872's G5.2 and RFC-0871's announce nonce are not amended here.** RFC-0982
requires RFC-0981, whose D12 displaces both for the two outcome kinds and the
five announce kinds respectively; RFC-0982's D7 does not touch the nonce.

## Security Considerations

**D1 admits a broadcast recipient for the router's own served kinds, and nothing
else.** No check is relaxed, skipped or reordered. The admission is gated on an
operator flag that defaults unset and that this document cannot verify.

**The forward outcome's amplification is bounded (D8a).** A Broadcast-admitted
`QUOTA_FORWARD_REQUEST` can still make a mesh node run a real
`provider.completion`, but the local-dispatch branch is gated by the same
`max_concurrent_forwards` slot admission as the relay branch, and a completion
over the stated 1 MiB ceiling is answered with `PayloadTooLarge` rather than
broadcast. The inbound payload-size ceiling is RFC-0981 v0.19's 1 MiB
`MAX_INBOUND_PAYLOAD_BYTES` check (FW-0981-8 closed).

**The fence stops eviction, not replay.** A flood can evict a captured announce's
id from the bounded fenced set, and `announce_is_fresh` then admits the replay
inside its freshness window, re-entering the peer cache as `PeerTrust::Verified`.

**D7 does not authenticate the responder.** It binds an outcome to an unguessable
token. A mesh member holding a key that observes the outcome broadcast learns the
token and can answer a request it was not asked; the effect is confined to the
requester's own in-flight forward.

**D2's closure is not enforced and not claimed.** The carrier is a caller-supplied
`pub` field on an exhaustively-literal struct, so it is writable after
construction. What survives is that D1's arm and D3's arm read that field and
nothing else — but a holder of the config can write the field after construction
and widen the admitted set (FW-0981-6 withdrawn).

## Adversary Analysis

| id  | adversary                 | primitive                                                    | defense                                                                                                                                                                                                                            |
| --- | ------------------------- | ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1  | mesh member without a key | send a Broadcast frame of a served kind                      | refused at check 10 — RFC-0981's D3 requires exactly one verifying signature                                                                                                                                                       |
| A2  | mesh member with a key    | complete or deny an in-flight forward                        | D7 — the outcome must name a live CSPRNG `request_id`; the token is not disclosed before the legitimate outcome                                                                                                                    |
| A3  | mesh member with a key    | free a live relay slot to defeat `max_concurrent_forwards`   | D7 — `release_relay_forward` removes by `request_id` alone, and the comparison is the check                                                                                                                                        |
| A4  | flooder                   | evict a general reservation with a discovery flood           | D9b — the seven discovery kinds enter the fenced set and cannot evict the general set                                                                                                                                              |
| A5  | flooder                   | exhaust the receiver's inbound budget                        | RFC-0981's D9 — a receiver-owned global budget charged as the first statement of `on_receive`, unconditional and pre-signature. No per-sender key exists, so exhaustion denies the inbound path                                    |
| A6  | flooder                   | amplify a capacity request into a mesh-wide reply            | D8 — the reply's `known_peers` is capped at a stated constant and the reply decrements the receiver's own outbound budget                                                                                                          |
| A7  | flooder                   | grow `seen_nonces` without bound                             | `seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES` (65536) (FW-0981-7 closed)                                                                                                                                              |
| A8  | Sybil key minter          | evict honest peers from the peer table and gossip cache      | **bounded per key** — RFC-0981 v0.19 bounds `known_peers` per gossip frame at 32, discovered entries per sender at 16 and gossip-cache entries at 128; a Sybil fleet of distinct keys can still churn the cache (FW-0981-2 closed) |
| A9  | flooder                   | replay a captured announce inside its freshness window       | **not defended** — the fenced set is bounded, so a flood can evict the captured id and `announce_is_fresh` then admits the replay                                                                                                  |
| A10 | flooder                   | force unbounded local provider work from a broadcast request | D8a — local dispatch is slot-gated at `max_concurrent_forwards` and responses are capped at 1 MiB; an over-ceiling completion is rejected                                                                                          |

### The 5-Question Adversary Test

| #   | Question                                                                        | D1                                                                                                                                                                                                                                                                                           | D2                                                                                                                                                                                             | D7                                                                                                                                                                                                                                         | D8                                                                                                                                                                                                       |
| --- | ------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Who benefits?                                                                   | the router's discovery bootstrap, which cannot name a recipient that does not exist yet                                                                                                                                                                                                      | the router's own dispatch table, which is the only set that admits every inbound kind                                                                                                          | the requester, whose in-flight forward cannot be completed or denied by a guess                                                                                                                                                            | the mesh, which is not asked to carry an unbounded reply                                                                                                                                                 |
| 2   | What's the cost?                                                                | an operator flag that defaults unset, and a kind-scoped exception to G5.20                                                                                                                                                                                                                   | a caller-supplied `pub` field on `DispatcherConfig`, which breaks eight external struct-literal sites                                                                                          | one CSPRNG read per forward, and a carrier that confines delivery to one peer                                                                                                                                                              | a cap constant and a receiver-owned outbound budget                                                                                                                                                      |
| 3   | What do we gain?                                                                | the router's inbound path can run the check set at all                                                                                                                                                                                                                                       | an anchor that cannot drift from the dispatch table without an amendment                                                                                                                       | the outcome is bound to a value an attacker cannot name before the legitimate answer exists                                                                                                                                                | the reply stops being a free amplification primitive                                                                                                                                                     |
| 4   | What's our defense? — type, cost to a legitimate operation, false-positive rate | **Type:** kind-scoped admission plus RFC-0981's D3/D4/D5/D6. **Cost:** the check set the four specialized nodes already pay. **False positives:** a legitimate frame refused only if its kind is outside D2, its authorization vector is malformed, or its asserted id is not signer-derived | **Type:** the dispatch-table anchor. **Cost:** one const in `quota-router-core`. **False positives:** a twelfth arm added to the match is not detected by any constructible test — review only | **Type:** a CSPRNG bearer token, gated on D7c's carrier. **Cost:** one CSPRNG read per forward. **False positives:** an outcome whose `request_id` has already been cancelled or timed out is refused — correct, since the request is over | **Type:** a stated cap plus a receiver-owned budget. **Cost:** one budget decrement per reply. **False positives:** a reply refused when the budget is exhausted — correct, since the bound is the point |
| 5   | What's the residual?                                                            | the addressed carrier has landed and the broadcast flag remains an operator assertion                                                                                                                                                                                                        | closure is not enforced and not claimed (FW-0981-6 withdrawn)                                                                                                                                  | the responder is not authenticated, and AC3 of the receive-path mission stays open                                                                                                                                                         | the forward outcome is bounded by D8a and the inbound payload-size ceiling is RFC-0981 v0.19's 1 MiB check                                                                                               |

## Implicit Assumptions Audit

### Code preconditions

| Assumption                                       | Rules    | If it fails                                              | Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------ | -------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| An addressed send reaches exactly one peer       | D7a, D7c | high — the token is public and D7 buys nothing           | **verified** — `PlatformAdapter::send_message_to_peer` is overridden by `TcpAdapter`, which binds a node id to one endpoint from deployment configuration and writes to that endpoint only (`addressed_send_reaches_only_the_named_peer`); `PlatformAdapterBridge::send_to_peer` maps an adapter that cannot address one peer to `Unsupported`, so `NodeTransport` fails closed with `PeerUnbound`. The two in-process harness senders also confine delivery to one inbox |
| A reply can be bounded                           | D8       | medium — the amplification survives                      | **verified implementable** — D8 owns its own budget state and a `known_peers` cap                                                                                                                                                                                                                                                                                                                                                                                         |
| The reservation partition holds across both sets | D9b      | high — G5.16's at-most-one-delivery guarantee breaks     | **declared and carried** — D9b requires the both-sets lookup; §Dependencies declares the G5.15/G5.16 displacement; §Promotion Path condition 9 carries it; `has_envelope_id` consults both sets and `release_envelope_id` removes from both                                                                                                                                                                                                                               |
| The fenced set's bound is stated                 | D9b      | medium — an unbounded fence is the primitive it prevents | **verified** — the fenced set is bounded at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS` (4096), stated in `dispatch.rs`                                                                                                                                                                                                                                                                                                                                                             |
| `seen_nonces` is bounded                         | D1, D9b  | high — one keypair plus N nonces grows it unbounded      | **verified** — `seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES` (65536)                                                                                                                                                                                                                                                                                                                                                                                         |

### BLUEPRINT's eight categories

| Category              | Assumption                                                               | Status                                                                                                                                                                                             |
| --------------------- | ------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Operator trust        | the operator sets `broadcast_admission_enabled` only when the gate holds | **assumed, and this document cannot verify it** — the flag is an assertion, not a derived predicate                                                                                                |
| Platform trust        | the transport's `sender_id` identifies the sender                        | **false** — `sender_id` is `envelope.source_peer`, verified only against itself. No rule here keys on it                                                                                           |
| Time source           | `monotonic_now()` is fine for a token                                    | **false for D7** — it is `elapsed().as_secs()`, one-second granularity, and `consumer_id` is caller-supplied. D7 requires a CSPRNG                                                                 |
| Network partition     | a partitioned node cannot be reached                                     | **assumed** — an announce is the discovery bootstrap, so a partitioned node rejoining is the normal case                                                                                           |
| Upgrade safety        | old-code peers are refused by new-code receivers                         | **assumed and true** — the tree is pre-production, so there is no compatibility window and no dual-write period                                                                                    |
| Configuration         | the served-kind set is not operator-widenable                            | **false** — the carrier is a caller-supplied `pub` field, writable after construction. Closure is not enforced and not claimed; the widening surface is outside the contract (FW-0981-6 withdrawn) |
| Identity stability    | a node's key does not rotate                                             | **assumed** — RFC-0981's D4b derives the node id from the signing key, so a rotated key is a new identity until peers re-derive                                                                    |
| Resource availability | Disk, memory and bandwidth are available                                 | **verified** — every budget D8 adds is bounded: `seen_nonces` and the fenced set carry stated bounds, the reply budget is a node-scoped token bucket, and D8a states the response ceiling          |

## Test Vectors

| id         | vector                                                                                                                                                                                                                                  |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0982-1  | a receiver with an empty `served_kinds` does not admit a D1 envelope (D1a)                                                                                                                                                              |
| TV-0982-2  | a receiver with an unset `node_id` refuses a D1 envelope `InvalidRecipient` (D1b)                                                                                                                                                       |
| TV-0982-3  | a receiver with `broadcast_admission_enabled` unset refuses a D1 envelope (D1c)                                                                                                                                                         |
| TV-0982-4  | a Broadcast frame of a kind the receiver serves and D2 contains is admitted (D1)                                                                                                                                                        |
| TV-0982-5  | a Broadcast frame of a kind the receiver does not serve is refused `UnknownPayloadKind` at check 5 (D1)                                                                                                                                 |
| TV-0982-6  | a Broadcast D2 kind at the wallet node is refused `UnknownPayloadKind` at check 5, because the wallet does not serve it (D1)                                                                                                            |
| TV-0982-7  | a behavioural probe from D2's const into the `New`-branch match detects a kind in the const the match does not dispatch (D2). **A twelfth arm added to the match is not detectable by any constructible test**                          |
| TV-0982-8  | an outcome naming a `request_id` that matches no live entry does not complete or reject anything (D7)                                                                                                                                   |
| TV-0982-9  | two forwards issued in the same second carry distinct, CSPRNG-derived `request_id`s (D7)                                                                                                                                                |
| TV-0982-10 | a relayed forward request preserving the origin's `request_id` is admitted (D7b)                                                                                                                                                        |
| TV-0982-11 | a node MUST NOT emit `QUOTA_FORWARD_REQUEST` under `Broadcast` (D7a)                                                                                                                                                                    |
| TV-0982-12 | a capacity-request reply is capped and charged to the global reply budget, and refused when that budget is exhausted (D8)                                                                                                               |
| TV-0982-13 | a **discovery** flood does not evict a general reservation, while a **forward-request** flood does evict general reservations — the fence covers the seven discovery kinds only (D9b)                                                   |
| TV-0982-14 | `has_envelope_id` returns true for an id present in **either** set, and `release_envelope_id` removes the id from **both** (D9b)                                                                                                        |
| TV-0982-15 | `has_envelope_id` / `record_envelope_id` / `release_envelope_id` take a kind, and the fence is populated and released — an in-crate `#[cfg(test)]` unit test inside `dispatch.rs`, because `release_envelope_id` is crate-private (D9b) |
| TV-0982-16 | the local-dispatch branch is slot-gated at `max_concurrent_forwards`, and a completion over the stated response ceiling is answered `PayloadTooLarge` (D8a)                                                                             |

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — D1's `Broadcast` arm in
  `check_recipient`, D3's arm in the authorization rule (**reading
  `broadcast_admitted_kinds`, not `served_kinds`**), **D2's
  `broadcast_admitted_kinds` field and D1c's `broadcast_admission_enabled`
  field**, and D9b's second bounded reservation set added by a `ValidationCache`
  builder. `DispatcherConfig` currently holds `max_ttl_secs`, `served_kinds`,
  `authorization_signature_only_kinds` (RFC-0981 D3) and `node_id`, all `pub`;
  adding a field breaks every struct-literal site outside this file. **Making the fence work also requires `has_envelope_id`,
  `record_envelope_id` and the crate-private `release_envelope_id` to take a
  kind**. **`ReferenceDispatcher::new` does not change**: it takes the cache by
  value, so the builder injects the set with no signature change and no call site
  is touched.
- `crates/quota-router-core/src/node/handler.rs` — D7's `request_id` comparison
  at the outcome handlers, and D8's reply refusal and cap.
- `crates/quota-router-core/src/node/mod.rs` — the router's `DispatcherConfig`
  construction with `served_kinds` derived from the `New`-branch dispatch table
  (D1a, D2), and D7's CSPRNG `request_id` at `route()` (the only non-test
  `pending.insert` site, which is also where D7a's emit-side constraint applies).
- `crates/octo-identity-resolver-node/src/node.rs`,
  `crates/octo-reputation-anchor-node/src/node.rs`,
  `crates/octo-capability-issuer-node/src/node.rs`,
  `crates/octo-wallet-node/src/node.rs` — **struct-literal `DispatcherConfig`
  sites that break when `broadcast_admitted_kinds` and
  `broadcast_admission_enabled` are added**, plus
  `crates/quota-router-core/src/node/mod.rs` (also named above) and the three
  protocol integration-test files
  `crates/octo-protocol/tests/tv5_router_announce.rs`,
  `tv_0875_admission_check_set.rs` and
  `tv_0981_signature_authorization.rs`. `record_envelope_id` and `has_envelope_id`
  are `pub` with an external caller in `tv_0875_admission_check_set.rs`.

## Implementation

Path from RFC to missions. **The addressed carrier Promotion Path condition 3
requires has landed** (`PlatformAdapter::send_message_to_peer`, `TcpAdapter`'s
node-id endpoint binding and `PlatformAdapterBridge::send_to_peer`), and the
four missions are implemented in the tree:

- **Mission 1 — the broadcast recipient form.** D1, D1a, D1b, D1c, D2, with
  TV-0982-1 through -7 — implemented.
- **Mission 2 — the outcome token.** D7, D7a, D7b, D7c, with TV-0982-8 through
  -11 — implemented.
- **Mission 3 — the reply bound.** D8, with TV-0982-12, and D8a with
  TV-0982-16 — implemented.
- **Mission 4 — the discovery fence.** D9b, with TV-0982-13 through -15 —
  implemented.

## Impact

**Tree changes: seven.** (1) D1's `Broadcast` arm in `check_recipient`; (2) D3's
authorization arm reading `broadcast_admitted_kinds`; (3) D2's `pub`
`broadcast_admitted_kinds` field and D1c's `pub broadcast_admission_enabled`
field on `DispatcherConfig` — the eight external struct-literal sites break
because a field is added, not because of visibility, and **no closure is
enforced or claimed** (FW-0981-6 withdrawn); (4) the router's `DispatcherConfig` construction, with
`served_kinds` derived from the `New`-branch dispatch table (D1a, D2); (5) D7's
CSPRNG `request_id` in `route()` and the `request_id` comparison at the outcome
handlers; (6) D8's reply cap, refusal and receiver-owned outbound budget state;
and (7) D9b's second bounded reservation set, the kind-aware `has_envelope_id` /
`record_envelope_id` / `release_envelope_id` triple, the `ValidationCache`
builder that carries the discovery-kind set, and the external caller in
`tv_0875_admission_check_set.rs`.

**RFC-0872 is amended, and this section says so.** G5.1 and G5.7 are displaced
for the two outcome kinds. §Dependencies declares both and §Promotion Path
carries the re-certification condition. G5.2 and RFC-0871's announce nonce are
RFC-0981's D12 displacement, not this document's.

**Behaviour change.** A router behind `admit` refuses every frame it accepts
today that does not carry exactly one valid signature authorization and no other
authorization entry, and every legacy-discriminator frame. Those refusals come
from RFC-0981; this document adds the broadcast admission that makes the router's
inbound path runnable at all.

## Compatibility

**This document breaks wire values.** A receiver carrying these rules refuses a
pre-change sender's outcome naming a `request_id` it did not issue. The tree is
pre-production, so the disposition is a clean break with no window, no dual-write
period and no dated retirement, per `docs/BLUEPRINT.md` §Compatibility.

**RFC-0872's response rules G5.1 and G5.7 are displaced for the two outcome
kinds.** A conforming RFC-0872 responder addresses its response `Direct` to the
requester (G5.1); a router carrying these rules broadcasts the outcome. **G5.7
is displaced as well**: it correlates a request and its response by the
**request's** envelope id, and D7 correlates by `request_id` instead. The
response nonce is not touched here: RFC-0981's D12, which this document requires,
displaces G5.2 for the two outcome kinds and requires a CSPRNG or per-emission
counter rather than the payload body. A receiver that implements RFC-0872 as
written will refuse the router's outcome frames.

## Promotion Path

Promotion requires:

1. An author and maintainer named in §Authors and §Maintainers — **met**.
2. An independent adversarial review reaching no open CRITICAL or HIGH finding.
3. **FW-0981-4's addressed carrier exists and confines delivery to one peer** —
   **met in v0.9** by `PlatformAdapter::send_message_to_peer`, implemented by
   `TcpAdapter` with a deployment-configured node-id-to-endpoint binding and
   surfaced as `NetworkSender::send_to_peer` by `PlatformAdapterBridge`.
4. RFC-0981 is promoted, since D1c gates D1 on its rules and D9b depends on D9's
   budget.
5. RFC-0875 and RFC-0876 re-version and re-certify together, and RFC-0875's
   §Status sentence "No other RFC is amended by this document" is corrected.
6. RFC-0872 re-versions and re-certifies G5.1 and G5.7 for the two outcome
   kinds, and its own maintainer accepts the displacement.
7. RFC-0871 re-versions and re-certifies §Node Role, and its own maintainer
   accepts the displacement. RFC-0872's G5.2 and RFC-0871's announce nonce are
   RFC-0981's D12 displacement and are carried by RFC-0981's Promotion Path.
8. RFC-0979 is accepted, or RFC-0981's D4b is re-specified to not depend on it.
9. **FW-0982-1 is closed** — **met in v0.9**: the G5.15/G5.16 displacement is
   declared in §Dependencies; this condition carries it, and D9b requires the
   both-sets lookup and a release that removes from both.
10. Acceptance by the RFC-0875 / RFC-0876 maintainer board.

## Future Work

None. Every open item registered here is closed or settled: FW-0981-2 is closed
by RFC-0981 v0.19's per-sender peer bounds, FW-0981-6 is withdrawn as a
settled no-closure decision, FW-0981-8 is closed by RFC-0981 v0.19's 1 MiB
inbound ceiling, and FW-0981-9 is withdrawn as the settled deployment-controlled
amendment scope.

## Related RFCs

- RFC-0870 — NodeEnvelope adoption, whose transitional acceptance RFC-0981's D10
  amends away.
- RFC-0871 — Node Role, displaced here; the announce nonce is displaced by
  RFC-0981's D12.
- RFC-0872 — the response rules G5.1 and G5.7, displaced here; G5.2 is
  displaced by RFC-0981's D12.
- RFC-0875 — the admission check set this document runs behind.
- RFC-0876 — the recipient rule G5.20 this document amends.
- RFC-0981 — the carrier-independent half: signature requirement, signer-derived
  identity binding, inbound work bounds, legacy-form deletion. **This document
  requires it.**

## References

- `crates/octo-protocol/src/dispatch.rs` — `DispatcherConfig`, `ValidationCache`,
  `ReferenceDispatcher::new`, `admit`, `check_recipient`, `verify_all`.
- `crates/quota-router-core/src/node/handler.rs` — `on_receive`, the `New`-branch
  dispatch table, the announce handlers.
- `crates/quota-router-core/src/node/mod.rs` — `route()`, `relay_forward`,
  `pending.insert`.
- `docs/BLUEPRINT.md` — §Compatibility, §Lifecycle Requirements, §Implicit
  Assumptions Audit, the 5-Question Test.
- `docs/reviews/2026-12-04-the-staleness-gate-fault-tolerance.md`
- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`

## Round-1 Findings and Disposition

The first independent lens on the standalone draft returned **FAIL**:
CRITICAL=0, HIGH=2, MEDIUM=8, LOW=4 (10 Substantive). Every finding is
dispositioned here.

| Finding                                                                                                                                   | Severity | Disposition                                                                                                                                                                       |
| ----------------------------------------------------------------------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Amends, Impact, Compatibility, Promotion Path and Related RFCs claimed RFC-0872 G5.2 and the announce nonce, which RFC-0981 D12 displaces | HIGH     | **Fixed** — this document claims only G5.1 and G5.7; G5.2 and the announce nonce are re-attributed to RFC-0981 D12, and Compatibility no longer says the nonce is payload-derived |
| "A receiver cannot admit a broadcast kind it was not built to admit" contradicted the mutable `pub` field stated two paragraphs later     | HIGH     | **Fixed** — both sentences restated to the field's contents and post-construction mutation                                                                                        |
| `TV-0981-2` and `TV-0981-20` no longer exist in RFC-0981 after the split                                                                  | MEDIUM   | **Fixed** — repointed to TV-0982-4, TV-0982-5, TV-0982-6 and TV-0982-13                                                                                                           |
| The no-hardcode-in-`octo-protocol` rule was attributed to RFC-0981's D9 instead of D3                                                     | MEDIUM   | **Fixed** — both citations name RFC-0981's D3                                                                                                                                     |
| D1c's enablement gate omitted RFC-0981's D3, D4a and D11                                                                                  | MEDIUM   | **Fixed** — the gate, diagram, Dependencies and Mission 1 name D3, D4a and D11                                                                                                    |
| "The router does serve announce kinds" was false of the declared `ROUTER_SERVED_PAYLOAD_KINDS`                                            | MEDIUM   | **Fixed** — the premise is restated: the handler dispatches announce kinds and D2 defines the router's `served_kinds` from that dispatch table                                    |
| The architecture diagram labelled check 1 as envelope id and check 9 as ttl                                                               | MEDIUM   | **Fixed** — relabelled check 1b envelope id and check 9 nonce window                                                                                                              |
| "Tree changes: four" did not match the changes enumerated in Key Files                                                                    | MEDIUM   | **Fixed** — seven tree changes enumerated and aligned with Key Files                                                                                                              |
| G5.20's "not a policy dimension" was contradicted by the mutable caller-supplied carrier                                                  | MEDIUM   | **Fixed** — the exception is declared deployment-controlled in substance                                                                                                          |
| Summary said the router's frames are refused today although `admit` is not wired until RFC-0981 D11                                       | MEDIUM   | **Fixed** — restated as conditional on running behind the check set                                                                                                               |
| "RFC-0981's rules D2 and D9b" named rules that live in this document                                                                      | LOW      | **Fixed** — says this document's rules                                                                                                                                            |
| D7c said the only working carrier under the default `LocalProviderSender` is broadcast `send()`                                           | LOW      | **Fixed** — `LocalProviderSender::send` also returns `Unsupported`; an adapter-backed sender is named and D7a forbids it for the request                                          |
| Implementation said every mission is blocked on FW-0981-4 although Promotion Path condition 3 already requires it                         | LOW      | **Fixed** — the sequencing is aligned between condition 3, the mission list and Mission 2's enablement gate                                                                       |
| FW-0981-9 cited Promotion Path condition 5, which is not the D3/G5.10 condition                                                           | LOW      | **Fixed** — cites the RFC-0875 G5.10 re-certification instead of a condition number                                                                                               |

## Round-2 Findings and Disposition

The second independent lens on v0.2 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=4 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                           | Severity | Disposition                                                                                              |
| --------------------------------------------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------- |
| §Motivation said the router builds its own announce through `build_announce_envelope`, which is only a test helper for the router | MEDIUM   | **Fixed** — the sentence names the production path, `RouterAnnounceBuilder` and `wrap_outbound_envelope` |
| §Key Files to Modify placed D1's refusal variants in `handler.rs`, but they are produced in `dispatch.rs`                         | LOW      | **Fixed** — the clause is removed from the `handler.rs` bullet; `dispatch.rs` already carries D1's arm   |
| Rule D1's scoping sentence said the refusal-variant claim was scoped to a D2 receiver while its own table covers non-D2 receivers | LOW      | **Fixed** — the sentence scopes the check-6 admission claim                                              |
| §Security Considerations said no `max_payload_bytes` ceiling exists anywhere, though unenforced fields of that name exist         | LOW      | **Fixed** — says no enforced `max_payload_bytes` ceiling exists on the inbound dispatch path             |
| FW-0981-9's "D3's arm" could be read as this document's D3 rather than RFC-0981's D3                                              | LOW      | **Fixed** — names RFC-0981's D3 and its `authorization_signature_only_kinds` field                       |

## Round-3 Findings and Disposition

The third independent lens on v0.3 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=2 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                      | Severity | Disposition                                                                                        |
| ---------------------------------------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------- |
| D1c's gate named only D7 and D8 while §Implementation's mission list also blocks D1 on D9b                                   | MEDIUM   | **Fixed** — D1c names D7, D8 and D9b; the architecture diagram's check-6 label adds D7, D8 and D9b |
| The Round-2 table prefixed Rule D1's possessive with a section sign, which the anchor linter parses as a new dangling anchor | LOW      | **Fixed** — the cell now says "Rule D1's" without an anchor prefix                                 |
| The fix record's `object` and `acceptance` still named v0.2 after the round-2 and round-3 extensions                         | LOW      | **Fixed** — the record names v0.4 and the round-3 edits                                            |

## Round-4 Findings and Disposition

The fourth independent lens on v0.4 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=3 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                             | Severity | Disposition                                                                                                                                                         |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The CLAUDE.md round-three rule quoted a section sign and anchor token that the anchor linter parses, failing the lint and falsifying the record's clean-lint claims | MEDIUM   | **Fixed** — the rule describes the section sign without a literal anchor token, and the anchor lint is re-run clean before the record's tooling claims are restored |
| The fix record's sweep entries for Status and Version History still said v0.3                                                                                       | LOW      | **Fixed** — the record names v0.5                                                                                                                                   |
| The fix record's acceptance named an Implementation mission-list anchor reword that the RFC's v0.4 row did not record                                               | LOW      | **Fixed** — the record attributes the reword to the Round-3 table cell where it happened                                                                            |
| D9b called its seven discovery kinds "non-outcome" although QUOTA_CAPACITY_REQUEST is also non-outcome                                                              | LOW      | **Fixed** — D9b now defines its seven discovery kinds by enumeration                                                                                                |

## Round-5 Findings and Disposition

The fifth independent lens on v0.5 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=3 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                                                     | Severity | Disposition                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------------- |
| D9b's gloss said "neither the forward outcomes nor a capacity request", which left QUOTA_FORWARD_REQUEST unexcluded because outcome names the two response and reject kinds | MEDIUM   | **Fixed** — D9b defines its seven discovery kinds by enumeration                              |
| D7c's "load-bearing" claim about `NodeTransport::send_to_peer` did not match the loop, where both harness senders converge to `PeerUnbound`                                 | LOW      | **Fixed** — D7c describes the loop's actual error handling and both senders' converged result |
| §Dependencies carried a status and version pin in a cross-reference ("it is Accepted at v0.16")                                                                             | LOW      | **Fixed** — the parenthetical is removed                                                      |
| The fix record's CLAUDE.md sweep assertion and method did not name the round-four rule                                                                                      | LOW      | **Fixed** — the assertion and method cover the round-one through round-five protocol rules    |

## Round-6 Findings and Disposition

The sixth independent lens on v0.6 returned **FAIL**: CRITICAL=0, HIGH=0,
MEDIUM=1, LOW=3 (1 Substantive). Every finding is dispositioned here.

| Finding                                                                                                                                     | Severity | Disposition                                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------- |
| The fix record's round-4 case rule and falsification witness still carried the retired D9b gloss that left QUOTA_FORWARD_REQUEST unexcluded | MEDIUM   | **Fixed** — the case rule and witness state the enumerated seven discovery kinds and the four non-discovery kinds |
| The architecture diagram's check-6 label omitted FW-0981-4's carrier and D4b that D1c's text requires                                       | LOW      | **Fixed** — the label adds D4b and FW-0981-4's carrier                                                            |
| D7a said the token is disclosed only once the legitimate answer is produced, although reject outcomes are emitted with no answer            | LOW      | **Fixed** — the sentence says legitimate outcome                                                                  |
| The fix record's Status and Version History sweep assertions still said v0.5 after the v0.6 extension                                       | LOW      | **Fixed** — the assertions name v0.7                                                                              |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.10   | 2026-12-18 | **Future Work is closed and the remaining items are settled.** FW-0981-6 and FW-0981-9 are withdrawn as settled deployment-controlled kind-set decisions with no claimed closure or immutability; FW-0981-2 and FW-0981-8 are closed by RFC-0981 v0.19's per-sender peer bounds and 1 MiB inbound frame ceiling. D2, §Amends, §Security Considerations, §Adversary Analysis A8, the 5-Question residual, §Implicit Assumptions Audit Configuration and §Impact are swept; §Future Work is None.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| v0.9    | 2026-12-18 | **The addressed carrier lands and the rules are implemented (v0.9).** The addressed-send carrier is `PlatformAdapter::send_message_to_peer`, implemented by `TcpAdapter` with a deployment-configured node-id-to-endpoint binding and surfaced as `NetworkSender::send_to_peer` by `PlatformAdapterBridge`; the addressing decision is that binding (no wire publication, no directory). D1, D1a, D1b, D1c, D2, D3 read of `broadcast_admitted_kinds`, D7, D7a, D7b, D7c, D8 and D9b are implemented with TV-0982-1 through -15. Rule D8a is added and implemented with TV-0982-16, bounding the forward outcome local-dispatch concurrency and response size. FW-0981-7 closes (`seen_nonces` bounded oldest-first at `MAX_SEEN_NONCES`, fenced set bounded at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS`). The RFC-0875 G5.15/G5.16 displacement is declared in §Dependencies; Promotion Path condition 9 carries it (FW-0982-1 closed). FW-0981-4, FW-0981-7, FW-0982-1 and the forward-outcome amplification item are removed from §Future Work; Status, Summary, D7c, D8, D9b, Promotion Path, Implementation, Security, Adversary Analysis, Implicit Assumptions Audit and Test Vectors are swept. |
| v0.8    | 2026-12-18 | **External struct-literal count re-measured after RFC-0981's implementation.** The tree now has eight external `DispatcherConfig` struct-literal files (the four specialized node crates, `crates/quota-router-core/src/node/mod.rs` and three protocol integration-test files, adding `tv_0981_signature_authorization.rs`), up from six; the prose is restated and `DispatcherConfig`'s current field list adds `authorization_signature_only_kinds`. The block on the addressed-send carrier is unchanged.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| v0.7    | 2026-12-16 | **Round-6 FAIL**, 1 MEDIUM and 3 LOW. The record's round-4 case and witness state the enumerated seven discovery kinds; the check-6 label adds D4b and FW-0981-4's carrier; D7a says legitimate outcome; the record's sweep assertions name v0.7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| v0.6    | 2026-12-16 | **Round-5 FAIL**, 1 MEDIUM and 3 LOW. D9b defines its seven discovery kinds by enumeration; D7c describes `send_to_peer`'s actual loop and both harness senders' converged `PeerUnbound` result; the Dependencies status pin is removed; the fix record's CLAUDE.md sweep covers the round-four and round-five rules.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| v0.5    | 2026-12-16 | **Round-4 FAIL**, 1 MEDIUM and 3 LOW. D9b's discovery-kind membership is stated by enumeration; the CLAUDE.md round-three rule and the fix record's tooling claims are reworded after the anchor lint caught the rule's own example token; the record names v0.5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| v0.4    | 2026-12-16 | **Round-3 FAIL**, 1 MEDIUM and 2 LOW. D1c's gate adds D9b and the diagram's check-6 label names D7, D8 and D9b; the Round-2 table's dangling possessive anchor is reworded; the fix record names v0.4.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| v0.3    | 2026-12-16 | **Round-2 FAIL**, 1 MEDIUM and 4 LOW. The announce build path now names `RouterAnnounceBuilder` and `wrap_outbound_envelope`; D1's refusal variants are removed from the `handler.rs` key-file bullet; D1's scoping sentence is narrowed to check-6 admission; the payload-ceiling wording says enforced on inbound dispatch; FW-0981-9 names RFC-0981's D3 and its field.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| v0.2    | 2026-12-16 | **Round-1 FAIL**, 2 HIGH and 8 MEDIUM. RFC-0872 G5.2 and the announce nonce are re-attributed to RFC-0981 D12 and removed from this document's Amends, Impact, Compatibility, Promotion Path and Related RFCs; D2's surviving-property sentences and G5.20's policy-dimension claim restated to match the mutable `pub` carrier; D1c's gate adds RFC-0981's D3, D4a and D11; the announce premise, the diagram's check labels, the seven tree changes and the Summary's D11 condition corrected; stale TV identifiers repointed; the four LOW findings fixed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| v0.1    | 2026-12-10 | Split out of RFC-0981. Carries D1, D1a, D1b, D1c, D2, D3's read of `broadcast_admitted_kinds`, D7, D7a, D7b, D7c, D8 and D9b — the rules that depend on FW-0981-4's addressed carrier. Recorded blocked on that carrier, and Requires RFC-0981.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
