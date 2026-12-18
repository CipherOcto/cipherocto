# RFC-0981 (Networking): The quota router binds sender identity to the signing key, bounds inbound work, and removes the legacy form

## Status

Accepted (2026-12-18), v0.19.

**This document was split in v0.13.** Rounds 1 through 10 reviewed a combined
document whose central rule — admitting the router's served kinds under a
broadcast recipient — cannot be enabled until a transport adapter provides an
addressed send that confines delivery to one peer. That carrier has since
landed (RFC-0982 v0.9): `PlatformAdapter::send_message_to_peer`, implemented by
`TcpAdapter` with a deployment-configured node-id-to-endpoint binding and
surfaced as `NetworkSender::send_to_peer` by `PlatformAdapterBridge`. **The rules
that do not depend on that carrier are here. The rules that do are in RFC-0982,
which Requires this document.**

**What moved and why.** RFC-0982 carries D1, D1a, D1b, D1c, D2, D3's read of
`broadcast_admitted_kinds`, D7, D7a, D7b, D7c, D8 and D9b. Two of those moves are
not obvious and are recorded here. **D2 is inert without D1**: if `Broadcast` is
refused at check 6 outright, `broadcast_admitted_kinds` is never consulted, so D2
would have looked implementable and done nothing. **D9b's fence has no purpose
without D1**: `Broadcast` is refused before the reservation block, so without D1
no discovery frame ever reaches the fenced set. D3 splits — its signature
requirement is independent and load-bearing and stays here, carried by the
construction-supplied kind set declared in §Rule D3, which is not RFC-0982's
broadcast set; its read of `broadcast_admitted_kinds` travels.

**What this document still cannot do.** It does not discharge the mission
acceptance criteria it was written to unblock. **AC3** of
`the-quota-router-receive-path-authenticates-nothing`
asks that `complete` refuse a response whose origin differs from the recorded
`origin_node`; RFC-0982's D7 does not deliver that binding — it binds an outcome
to an unguessable token, a smaller property, and does not compare origins.
**AC4** of
`the-trust-default-means-no-sender-is-ever-authenticated` is unsatisfiable as
written: RFC-0875 states the check set does not deliver authentication, and
without a key registry check 10 only requires `from_did` to name the signing
key. This document does not claim it. **AC6** is reachable and discharged — D10 gives the legacy frame a disposition
(`TransportError::Unsupported` for a `Legacy`-classified frame) — and the
implementation's TV-0981-17 test asserts the refusal of every legacy
discriminator. The earlier statement that D10 "leaves the error mapping to the
implementer" predates the landing.

**The remaining Future Work items were closed in v0.19.** FW-0981-1 is settled by D4b's persistent node identity key (a root identity key, not RFC-0979's operational key). FW-0981-2 bounds per-sender peer insertions (32 `known_peers` per gossip frame, 16 discovered entries per sender, 128 gossip-cache entries). FW-0981-3, FW-0981-5, FW-0981-6 and FW-0981-9 are settled as stated decisions rather than mechanisms: no addressed request is visible to a non-addressed peer, no responder identity binding is required, and the two kind sets are deployment-supplied configuration without a claimed closure or immutability property. FW-0981-8 lands a 1 MiB inbound frame ceiling in `NodeTransport::dispatch` and `on_receive`; FW-0981-10 maps refusals to `BudgetExhausted`, `LegacyFormRemoved` and `ProtocolRefusal`; FW-0981-11 and FW-0981-13 state the budgets and their intervals.

**The rules in this document are implemented in the tree (v0.18).** D3's
construction-supplied `authorization_signature_only_kinds` set, D4a's
`admit_with_signer`, D4/D5/D6's handler-level sender binding, D4b's persistent
derived identity key, D9/D9a's inbound budget and two node-scoped buckets,
D10's deleted legacy branch, D11's `admit_with_signer` call on the `New`
branch, and D12's CSPRNG envelope nonce all landed. RFC-0982's rules are
implemented in the tree (RFC-0982 v0.9), including D1, D7, D8, D8a and D9b;
`ValidationCache::seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES`
(65 536) and the fenced discovery reservation set at
`MAX_SEEN_DISCOVERY_ENVELOPE_IDS` (4 096), closing FW-0981-7.

**The round-1 to round-10 findings tables below are the review history of the
combined document.** They reference rules that have since moved. They are
retained as history and are not a specification of this document's current
surface; the disposition cells that name a moved rule describe the state of the
combined document at that round.

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

The RFC-0875 / RFC-0876 pair's maintainer board owns the RFC-0875 G5.10
amendment, and that board's acceptance is a separate condition in §Promotion
Path.

## Summary

The quota router's inbound path did not run the RFC-0875 admission check set:
`on_receive` decoded a `NodeEnvelope` and dispatched it by `payload_kind` with
no call to `admit`, and the legacy discriminator branch reached the same
handlers with no envelope id, no recipient and no authorization at all. **D11
wires `admit` into the `New` branch and D10 deletes the legacy branch; both
landed.** Three further gaps were reachable once the check set runs, and this
document closes all three without depending on anything outside the tree; all
three landed.

1. **The authorization vector is not required to be a single signature.**
   `verify_all` derives a signer key per entry, so "the verified signing key" is
   undefined when more than one signature is present, and `Capability` and
   `Proof` entries are accepted without verification. D3 makes the vector
   exactly one `Signature` and nothing else, for the kinds in the
   construction-supplied set §Rule D3 declares.
2. **The node id a payload asserts for the sender is never compared to the
   signing key.** `handle_router_announce` verifies only the group network key
   and then calls `add_direct` / `add_announced`, which set
   `PeerTrust::Verified`; `handle_router_withdraw` removes `withdraw.node_id` on
   a group HMAC alone. D4, D5 and D6 bind those ids to the signing key.
3. **The envelope nonce was derived from the payload body.** Two emissions inside
   one second with unchanged state produced identical nonces, and the second was
   refused `NonceReuse`. D12 requires a CSPRNG or a per-emission counter for
   every kind the `New` branch dispatches; it is implemented.

D9 and D9a bound the work the receiver does, on state the receiver owns, because
no authenticated sender identity exists at this layer to key a limit on.

**This document admits no broadcast recipient.** That is RFC-0982.

## Motivation

### The check set is not running, and the reason is not addressing alone

RFC-0875's admission check set is what makes an inbound frame accountable: an
envelope id that can be replayed, a recipient that is checked, a TTL, an
authorization that is verified. The router's inbound path reaches it for neither
form before D10 and D11 landed: `on_receive` decoded a `NodeEnvelope` on the
`New` branch and dispatched straight to a handler with no call to `admit`, and
the legacy discriminator branch reached the same handlers with no envelope id,
no recipient and no authorization at all. D11 wired the `New` branch through
`admit` (`admit_with_signer`); D10 deleted the legacy branch. The legacy bypass
is independent of the addressing
question RFC-0982 exists to answer, and it is the larger hole: a one-byte frame
reaches `handle_forward_request` with no envelope id, no recipient and no
authorization at all.

### The announce path is HMAC-only and payload-asserted

`handle_router_announce` verifies the group network key — which every mesh member
holds — and then calls `add_direct` / `add_announced`, both of which set
`PeerTrust::Verified`. `handle_router_withdraw` removes `withdraw.node_id` from
the peer cache on the same group HMAC alone. A mesh member that can produce a
valid group HMAC can therefore insert itself as a verified peer and remove any
other node. **No key registry is consulted and no signing key is compared.**

### A limit keyed on a self-asserted key moves the bypass, not removes it

`ReceiveContext.sender_id` is `envelope.source_peer` as set by
`PlatformAdapterPoller::dispatch_one`, and that function's own comment records
that the guarantee is "**NOT local** — it is the `PlatformAdapter` contract".
`canonicalize` verifies the envelope's signature against the envelope's **own**
`source_peer`, so an attacker who generates a keypair and signs a frame obtains a
fresh, valid `sender_id` for the cost of one keygen. Keying a rate limit on that
value would move the bypass rather than remove it. D9 therefore rests on
receiver-owned global state only.

## Specification

### System Architecture

```mermaid
graph TD
    IN[inbound frame] --> CHG[D9 budget charge<br/>first statement of on_receive<br/>before classify_envelope<br/>unconditional, pre-signature]
    CHG --> CLS[classify_envelope]
    CLS -->|Legacy form| D10[D10 deleted branch<br/>every kind refused]
    CLS -->|New form| DEC[NodeEnvelope borsh decode]
    DEC --> AD[D11: admit]
    AD --> C5[check 5 serves]
    C5 --> C6[check 6 check_recipient]
    C6 --> C8[check 8 reservation]
    C8 --> C9[check 9 nonce window]
    C9 --> C10[check 10 authorization<br/>D3: exactly one Signature]
    C10 --> SIG[D4a: signer key returned to handler]
    SIG --> H[handler: D4 / D5 / D6 binding]
    H --> SP[D9a inbound spend bucket]
```

### Data Structures

| State                         | Owner               | Rule | Purpose                                                                                                                                                                                                                                                                 |
| ----------------------------- | ------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| global inbound budget         | `quota-router-core` | D9   | charged as the **first statement** of `on_receive`, before `classify_envelope`, and therefore **pre-signature** — an invalid frame still consumes it. Unconditional, not scoped to any kind                                                                             |
| two node-scoped spend buckets | `quota-router-core` | D9a  | **an inbound spend bound and a separate outbound `route()` limiter, both node-scoped.** Not a map, and **not one shared bucket** — a single bucket lets an inbound flood rate-limit the node's own `route()`. Replaces both never-evicted `BTreeMap`s in `ratelimit.rs` |
| signer-returning `admit`      | `octo-protocol`     | D4a  | `admit_with_signer(&NodeEnvelope) -> Result<VerifiedSigner, ProtocolError>` — the dispatcher treats `payload` as opaque bytes, so the signer must be surfaced for a handler-level rule                                                                                  |
| persistent identity key       | `quota-router-core` | D4b  | derived node id replaces the operator-supplied `config.node_id`; **gates D4**                                                                                                                                                                                           |
| authorization-strict kind set | `octo-protocol`     | D3   | `DispatcherConfig.authorization_signature_only_kinds: Vec<PayloadKindId>` — supplied at construction; the router supplies the kinds its `New` branch dispatches. **No UUID list is hardcoded in `octo-protocol`**                                                       |
| per-emission nonce source     | `quota-router-core` | D12  | a CSPRNG read or a per-emission counter at the outbound builder; replaces `blake3(payload_body)`                                                                                                                                                                        |
| dispatcher field              | `quota-router-core` | D11  | a `ReferenceDispatcher` on `QuotaRouterNode` holding the `ValidationCache`, `WallClock` and `DispatcherConfig`; `on_receive` calls `admit` on it                                                                                                                        |

### Algorithms

1. **Authorization (D3).** For a `payload_kind` in
   `authorization_signature_only_kinds`, require the vector to be exactly one
   `Signature` and nothing else. An empty vector, any `Capability`, `Proof` or
   `ThresholdSignature`, and more than one `Signature` are all refused
   `AuthorizationFailed`; a kind outside the set keeps G5.10's delegation.
2. **Sender binding (D4, D5, D6).** At each handler, compare the payload's
   sender-bound id against the node id derived from the verified signing key. A
   payload-asserted id that D4 does not bind MUST NOT become a `Verified` peer
   and MUST NOT address an outbound action.
3. **Budget charge (D9).** The first statement of `on_receive`, before
   `classify_envelope`, unconditional and pre-signature.
4. **Legacy form (D10).** No payload kind is dispatched from the legacy
   discriminator branch. The branch is deleted.
5. **Admission wiring (D11).** `on_receive`'s `New` branch calls `admit` after
   `NodeEnvelope::try_from_slice` and before dispatching to any handler, and
   refuses a frame `admit` rejects.
6. **Sender nonce (D12).** Every kind the `New` branch dispatches carries a
   `nonce` drawn from a CSPRNG or a per-emission counter, not from the payload
   hash.

### Rule D3 — a signature authorization is required

> **Rule D3.** An envelope whose `payload_kind` is in the receiving dispatcher's
> `authorization_signature_only_kinds` MUST carry **exactly one**
> `Authorization::Signature` that verifies under check 10, and MUST carry **no
> other authorization entry of any kind**. An envelope whose `authorization`
> vector is empty, contains any `Capability`, `Proof` or `ThresholdSignature`,
> or contains more than one `Signature`, MUST be refused with
> `ProtocolError::AuthorizationFailed`.

**D3's kind set is supplied at construction and is not hardcoded.**
`DispatcherConfig` carries `authorization_signature_only_kinds: Vec<PayloadKindId>`,
a per-receiver set supplied by the receiver's constructor. The router's dispatcher
MUST populate it with the kinds its `New` branch dispatches — the eleven kinds
RFC-0982's D2 also anchors on that match; RFC-0982 does not declare
`authorization_signature_only_kinds`.
The set MUST NOT be built into `octo-protocol` and MUST NOT be populated from
`ROUTER_SERVED_PAYLOAD_KINDS`. The four specialized nodes MUST supply an empty
set, which leaves RFC-0875 Rule G5.10's delegation for their kinds unchanged.
**D3's set is not RFC-0982's `broadcast_admitted_kinds`**: that field gates
broadcast admission, and RFC-0982's D3 reads it only for a Broadcast envelope
admitted under its D1, while D3 applies to every envelope of a listed kind
regardless of recipient form. The two sets hold the same eleven kinds at the
router, and neither is read in place of the other. **Closure of D3's set is not
enforced and is not claimed**: the field is `pub` on an exhaustively-literal
struct, so a deployment that supplies a wider set is outside the contract. This
is settled, not deferred: FW-0981-9 is withdrawn, and an implementation MUST NOT
claim that the deployment's set is derived from the dispatch table.

**D3 amends RFC-0875's Rule G5.10 (the authorization rule), not the recipient
rule.** G5.10 rejects failing closed on unverified authorization **kinds** on the
ground that it "would refuse envelopes the owning specifications have not yet
taught the substrate to verify — a decision that belongs to the specifications
that own those authorization kinds", and tracks it as **FW-0875-6**.

**No served kind is specified to carry a `Capability`, a `Proof` or a
`ThresholdSignature`.** Every outbound builder in the router attaches an
`Authorization::Signature`, and no construction site for those kinds was found in
the crate. **D3 therefore displaces FW-0875-6 for a kind in
`authorization_signature_only_kinds` and for no other kind**; the four
specialized nodes keep G5.10's delegation unchanged.

**"Exactly one" is load-bearing, and so is "no other entry".** `verify_all` loops
over every authorization and derives a signer key per entry, so "the verified
signing key" is undefined when more than one signature is present. D3 makes it
singular, which is what D4 needs. The no-other-entry clause is what makes D3
fail-closed rather than merely signature-requiring: `Authorization::Capability(_)`
and `Authorization::Proof(_)` are **accepted without verification** by the
dispatcher, so a vector carrying one valid `Signature` plus a `Capability` would
otherwise pass D3 while smuggling an entry that nothing checks.

D3 is a delta over check 10: the empty vector is already refused, so the
non-signature arm and the cardinality arm are new. **D3 applies regardless of
recipient form**, and a kind outside the set keeps G5.10's delegation unchanged.

**The broadcast-field read is not in this document.** RFC-0982's D3 arm reads
`DispatcherConfig.broadcast_admitted_kinds` for an envelope admitted under its
D1. That read belongs to RFC-0982 because the field is never consulted unless a
broadcast frame is admitted. D3 crosses no field with it: this rule's set is
`authorization_signature_only_kinds`.

### Rule D4 — a sender-bound node id is checked per kind, at the handler

> **Rule D4.** For each dispatched kind, the node id the payload asserts for
> **the sender** MUST equal the node id derived from the envelope's verified
> signing key by `node_id_from_signature_did`. A receiver MUST refuse a mismatch
> with `ProtocolError::SenderSignerMismatch`.
>
> **`node_id_from_signature_did` takes a `WireDid`, not a raw key.** The derivation
> applies it to the verifying authorization's `signer_did`; D4a's
> `VerifiedSigner` therefore carries that DID, and `verify_all` has already
> checked the `from_did` comparison against the signing key.
>
> | Kind                      | Sender-bound field               |
> | ------------------------- | -------------------------------- |
> | announce (all five)       | `announce.node_id`               |
> | capacity gossip           | `gossip.sender_id`               |
> | router withdraw           | `withdraw.node_id`               |
> | forward request           | none — see below                 |
> | forward response / reject | none — no sender-bound id exists |
> | capacity request          | none                             |

**The `none` rows are deliberate and are not an omission.** `ForwardResponsePayload`
carries `request_id`, `response`, `executed_by` and `latency_ms`; it carries no
node id for the sender, and none can be added without a wire change this
document does not make. Binding an outcome to a responder **identity** is
unimplementable: across a relay hop the origin does not know the final responder,
and outcomes are broadcast, so no responder identity the origin could record is
the one that signs. RFC-0982's D7 binds an outcome to an unguessable token
instead, and that rule is not here. **FW-0981-5 is settled as a no**: responder
identity binding is not required, AC3 of `the-quota-router-receive-path-authenticates-nothing`
is withdrawn, and D7's bearer token plus the signer-derived sender binding of
every sender-bound field is the whole contract.

**`ForwardRejectPayload.peer_id` does exist, and the `none` row must say why it
is still unbound.** The field is a `RouterNodeId`, and `handle_forward_reject`
reads it and passes it to `request_capacity_from` — whose body is
`let _ = peer_id;`. It is **read and discarded today**. D4 leaves it unbound
because binding a field whose only consumer is a no-op would forbid nothing;
**D5 governs it instead**, and D5 MUST be read to forbid using a payload-asserted
id to address an outbound action, not only to record an authenticated peer. If
`request_capacity_from` is ever implemented, binding `reject.peer_id` under D4
becomes mandatory and this row must change.

> **Rule D4a (the plumbing this requires).** `admit` MUST expose the verified
> signer to the receiver — a variant returning it, such as
> `admit_with_signer(&NodeEnvelope) -> Result<VerifiedSigner, ProtocolError>`,
> where `VerifiedSigner` carries the verifying `signer_did` — and `on_receive`
> MUST pass the `NodeEnvelope`, not only `&envelope.payload`, to each handler.
> **D4 is a handler-level rule and not a check-set rule**, because the dispatcher
> treats `payload` as opaque bytes.

> **Rule D4b (persistence, and the gate on D4).** The signing key MUST be
> persistent across restarts. A node MUST NOT draw a fresh identity key per
> process. **D4 MUST NOT be enabled on a node whose key is not persistent**: it
> would refuse every announce, gossip and withdraw the node itself emits, because
> `announce.node_id` is `config.node_id` while the signing key would differ.
>
> **D4b changes `config.node_id` from an operator-supplied value to a derived
> one**, namely the node id derived from the persistent signing key. Every place
> that reads `config.node_id` therefore changes meaning — it is `origin_node` on
> the forward request, `sender_id` on gossip, `node_id` on the announce, and the
> key under which the node addresses its peers. **An operator-configured peer
> entry naming this node by its old id MUST be re-derived**, and `PeerConfig` /
> the peer table's `node_id` values that name a node whose key has changed MUST
> be re-derived with it.

**`ForwardRequestPayload.origin_node` is deliberately not sender-bound.** A relay
clones `req` — preserving `origin_node` as the **origin's** id — and re-signs it
with **its own** key. Binding it would refuse every relayed hop. It is governed
by D5 instead.

**D4b is implemented.** Before it landed, the builder drew `identity_key` from
`rand::thread_rng()` inside `build` and exposed no identity-key parameter, so no
persistent-key path existed. The builder now accepts an explicit
`QuotaRouterNodeBuilder::identity_key`, and when none is supplied derives a
persistent key seed from the configured node id and network id; the derived
public key replaces `config.node_id`. D4b's dependency on RFC-0979's operational
key derivation is recorded in §Dependencies; it is why RFC-0979 is in the
Requires list rather than Optional.

**FW-0981-1 is settled: the router's persistent key is a node identity root key,
not an RFC-0979 operational key.** The node identity key signs the router's own
envelopes and its public key is the node id; RFC-0979 derives short-lived
operational keys from a cold root for an identity's DID document and requires a
publication route (Q5/Q7/Q10) that this key does not use. The two are reconciled
by keeping them distinct: D4b's key is supplied or derived persistently from
configuration, and the router does not derive an operational key from it.

### Rule D5 — an id learned from a payload is not an authenticated peer

> **Rule D5.** A `RouterNodeId` read from an admitted envelope's payload, other
> than a field Rule D4 binds to the sender, MUST NOT be recorded as an
> authenticated peer. No path that consumes a payload-asserted id MUST set
> `PeerTrust::Verified`. **A payload-asserted id MUST NOT be used to address an
> outbound action either** — the prohibition covers use, not only recording.

**The paths that set `Verified` are `add_direct` and `add_announced`, on the
announce path; `try_add` — which `handle_capacity_gossip` uses for
`known_peers` — inserts `PeerTrust::Untrusted`.** An earlier revision of this
document cited `try_add` as setting `Verified`; that was wrong, and the rule is
retargeted at the announce path, which was where a payload-asserted id became
`Verified`. D4 now binds `announce.node_id` before it is recorded.

**Per-sender insertions are bounded (FW-0981-2 closed).** `handle_capacity_gossip`
MUST process at most `MAX_GOSSIP_KNOWN_PEERS_PER_FRAME` (32) `known_peers` ids per
frame and attribute each inserted discovered peer to the signer-derived sender
id. `PeerCache` MUST hold at most `MAX_DISCOVERED_PEERS_PER_SENDER` (16)
discovered entries per sender, evicting that sender's own oldest entry before
inserting another. `GossipCache` holds at most `MAX_GOSSIP_ENTRIES` (128) entries,
one per sender, evicted oldest-first. A Sybil key minter is still bounded only
per key — a flood of distinct keys can fill and churn the cache — and that
residual is stated: the bound limits one key's insertion budget, not a Sybil
fleet.

### Rule D6 — a withdraw may only withdraw its sender

> **Rule D6.** A receiver handling `QUOTA_ROUTER_WITHDRAW` MUST refuse the frame
> unless `withdraw.node_id` equals the node id derived from the envelope's
> verified signing key under Rule D4.

`handle_router_withdraw` removes `withdraw.node_id` from the peer cache, and its
only authentication is a group HMAC every mesh member holds.

### Rule D9 — inbound work is bounded by state the receiver owns

> **Rule D9.** A receiver MUST bound inbound frames with **receiver-owned global
> state**: a global inbound budget. **The budget charge runs as the first
> statement of `QuotaRouterHandler::on_receive`, before `classify_envelope` is
> called** — and therefore before the borsh decode, before check 5, before check
> 10, and before any `payload_kind` exists. **The charge is unconditional: it is
> not scoped to any kind, and a receiver MUST NOT scope it to one.** A receiver
> MUST NOT defer the charge to a point after classification or after check 10.
>
> **D9 keys on no sender identity at all, because none is available.** D9 MUST
> NOT key on `from_did` (self-asserted), MUST NOT key on
> `ReceiveContext.sender_id`, and MUST NOT key on `source_transport` alone.
>
> **Rule D9a (the spend bound).** Where an admitted frame causes the receiver to
> spend on a sender's behalf, the bound MUST key on a **node-scoped bucket** —
> the receiver itself — and MUST be bounded. A per-sender spend bucket MUST NOT
> be introduced, because no authenticated sender identity exists at this layer to
> key it on. **D9a requires exactly two node-scoped buckets, not one: an inbound
> spend bound and a separate outbound `route()` limiter.** Both are node-scoped;
> neither is keyed on a sender. A single bucket shared by the inbound and
> outbound paths MUST NOT be used.

**The charge site is the top of `on_receive`, and an earlier named site was
unsatisfiable.** The site "before the `New`-branch dispatch" is _downstream_ of
both `classify_envelope` and `NodeEnvelope::try_from_slice`, which return early
on failure. At that site no `payload_kind` exists to scope on, and a `Legacy`-form
frame has none at all. The cheapest CPU primitive an attacker has —
attacker-authored bytes fed through classify and decode — was therefore uncharged
and unbounded. **The site is the first statement of `on_receive` and the kind
scoping is deleted.** The cost of that choice is stated: every byte string that
reaches the handler consumes budget, so the budget bounds the handler's whole
inbound surface rather than a kind subset.

**Two buckets, because one bucket is a self-inflicted denial of service.**
Before D9a, `QuotaRouterNode.rate_limiter` was a **single** field, charged
outbound by `route()` and inbound by `handle_forward_request`. Re-keying both
onto one node-scoped bucket would make an inbound flood of forward requests
return `RateLimited` from the node's **own outbound** `route()` — a regression
against the earlier per-`consumer_id` keying, and an attacker would gain the
ability to deny the node's local forwarding by sending it frames. D9a replaces
it with two node-scoped buckets, an inbound spend bucket and a separate
outbound `route()` limiter, preserving D9a's no-per-sender-keying property
while removing that primitive. A node-scoped bucket needs no eviction policy,
so D9a does not require one.

**D9a also re-keyed the limiter that already existed.** `handle_forward_request`
charged `check_peer(&sender)` where `sender` is `RouterNodeId(ctx.sender_id)` —
the same self-asserted material D9 forbids — and that call gates the real
`provider.completion`. `check_consumer(&req.context.consumer_id)` was keyed on a
sender-chosen payload field. **Both inbound call sites are re-keyed onto the
inbound node-scoped bucket, and `route()`'s own `check_consumer` onto the
separate outbound bucket**; `ratelimit.rs`'s two never-evicted `BTreeMap`s —
`consumer_buckets` and `peer_buckets` — are gone.

**What that costs, stated rather than hidden.** A single shared global budget
with no reservation lets a flooder convert the bound into a denial of the
router's inbound path. D9 does not claim otherwise. Reserving an allowance that
attacker traffic cannot consume requires an authenticated per-peer key, which
this layer does not have; it is recorded as future work, not asserted as a
property.

**D9a closes a measured hole, and only that.** Before D9a the only bound on
provider spend was `check_consumer(&req.context.consumer_id)` — keyed on a
**sender-chosen payload field** — and its bucket map was a `BTreeMap` that was
**never evicted**. D9a requires a receiver-owned key and two bounded node-scoped
buckets, and replaces both never-evicted maps.

**A frame larger than the transport ceiling is refused (FW-0981-8 closed).**
`NodeTransport::dispatch` refuses a payload over `MAX_INBOUND_PAYLOAD_BYTES`
(1 048 576 bytes) with `TransportError::PayloadTooLarge` before any receiver
sees it. `QuotaRouterHandler::on_receive` applies the same ceiling after the D9
charge and before `classify_envelope`, so a router reached by any other dispatch
path still refuses an over-ceiling frame. D9's charge remains the first
statement, so an over-ceiling frame still consumes one budget unit and cannot be
used to probe the ceiling for free.

**The discovery-kind reservation fence is not in this document.** It is RFC-0982's
D9b, and it travels there because without RFC-0982's D1 no discovery frame ever
reaches the reservation block — `Broadcast` is refused before it.

### Rule D10 — the legacy discriminator form is removed

> **Rule D10.** A receiver MUST NOT dispatch **any** payload kind from the legacy
> discriminator form. The legacy branch MUST be deleted.

`on_receive`'s `EnvelopeForm::Legacy { disc, body }` branch **routed seven**
discriminators — `0xC3`, `0xC4`, `0xC5`, `0xC6`, `0xC7`, `0xCA`, `0xCB` — to the
same handlers with **no envelope id, no recipient and no authorization**, and
never reached `admit`. Four of those were the forward request, response, reject
and capacity request. An earlier revision of D10 refused "every discovery kind",
which left four discriminators live and made D3 bypassable by a one-byte frame.
`0xC8` and `0xC9` were not dispatched and fell to the default arm. **The branch
is now deleted:** the only `EnvelopeForm::Legacy` arm in `on_receive` is a
refusal with `TransportError::Unsupported`, and TV-0981-17 asserts that every
legacy discriminator is refused.

**D10 is valuable independently of any broadcast question.** It is what makes the
check set apply to those seven kinds at all. It does not wait for RFC-0982.

**D10 amends RFC-0870, and that amendment was undeclared until round 4.**
RFC-0870's NodeEnvelope-adoption row states that the transitional phase "accepts
BOTH legacy discriminant-byte envelopes AND new `NodeEnvelope` envelopes", with
a deprecation window for the legacy form, and its §NodeEnvelope Version Tag
(whose Migration paragraph is inline) carries the same window. D10 deletes the
receiving half of that acceptance. Because the tree is pre-production, the
correct disposition is a **clean break with no window** — but it is still an
amendment to RFC-0870, and it must be declared as one.

**D10 closes the third component of RFC-0875's FW-0875-3** — the legacy dual-form
classifier — by removing it. It does not discharge FW-0875-3, whose HMAC regime
is untouched.

**Two residual details D10 left to the implementer, now decided.**
`classify_envelope`'s `Legacy` classification and `legacy_disc_to_payload_kind`
are not deleted — only the dispatch branch is — and the implementation refuses a
Legacy-classified frame with `TransportError::LegacyFormRemoved`. The
`TransportError` mapping gap is closed (FW-0981-10): `on_receive` returns
`Result<(), TransportError>`, and `TransportError` now carries
`BudgetExhausted` for D9, `LegacyFormRemoved` for D10, and
`ProtocolRefusal { class, detail }` naming the refusing `ProtocolError` class for
D4, D6, D11 and every other `admit` refusal.

### Rule D11 — the `New` form reaches the check set

> **Rule D11.** `QuotaRouterHandler::on_receive` MUST call `admit` on an
> `EnvelopeForm::New` frame after `NodeEnvelope::try_from_slice` succeeds and
> before dispatching to any handler, and MUST refuse a frame `admit` rejects
> rather than passing its payload to a handler.

**D11 is implemented.** `on_receive`'s `New` branch borsh-decodes the envelope,
calls `admit_with_signer` (D4a's signer-returning variant of `admit`), and
refuses a frame the check set rejects before dispatching to any handler; each
handler receives the `NodeEnvelope` and the `VerifiedSigner`. The earlier
records that no committed path in `quota-router-core` ran the check set, that
the wiring lived only in a stash, and that an earlier revision of this document
wrongly said the `New` form reached `admit`, predate the landing. `admit`
returns `Result<(), ProtocolError>` while `on_receive` returns
`Result<(), TransportError>`, so the refusal is mapped to
`TransportError::ProtocolRefusal { class, detail }` (FW-0981-10 closed).

**What D11 does not do.** It does not decide the legacy form; D10 deletes that
branch. It does not change `admit`'s check order; it calls the check set as
RFC-0875 and RFC-0876 define it.

**D11 added state that `quota-router-core` did not hold.** `admit` is a method
on `ReferenceDispatcher`, which owns the `ValidationCache`, a `WallClock` and a
`DispatcherConfig`; before D11, `quota-router-core` contained no
`ReferenceDispatcher` and `QuotaRouterNode` had no dispatcher field. D11 added a
`ReferenceDispatcher` field to `QuotaRouterNode`, its construction site (which
supplies the router's derived node id, its eleven served kinds and the same
eleven as `authorization_signature_only_kinds`), and the `admit_with_signer`
call on the `New` branch — recorded in §Data Structures, §Key Files and
§Impact, and D11 is class B in §RFC-0008 Execution Class Mapping.

### Rule D12 — the envelope nonce is not content-derived

> **Rule D12.** A sender MUST derive the envelope `nonce` for every kind the
> router's `New` branch dispatches from a CSPRNG or a per-emission counter, and
> MUST NOT derive it from the payload hash. A receiver MUST refuse a reused
> `(from_did, nonce)` pair with `ProtocolError::NonceReuse`.

**The old derivation collided.** `CapacityGossipPayload::timestamp` is
`monotonic_now()`, which is `elapsed().as_secs()` — one-second, process-relative
granularity — and `build_node_envelope_to` in
`crates/quota-router-core/src/node/envelope_v2.rs` used to derive the envelope
`nonce` as `blake3(payload_body)`. Two emissions inside one second with
unchanged state therefore produced byte-identical bodies and identical nonces,
and the second was refused `NonceReuse` by the `(from_did, nonce)` replay check.
The nonce is derived by the sender at the outbound builder, so D12 is an
outbound builder change; the builder now draws a CSPRNG nonce, and TV-0981-19
asserts two same-second emissions carry distinct nonces not equal to the old
`blake3(payload_body)` derivation.

**D12 displaces two recorded derivations, and §Dependencies declares both.**
`QUOTA_FORWARD_RESPONSE` and `QUOTA_FORWARD_REJECT` are response kinds
(`RESPONSE_PAYLOAD_KINDS`), so RFC-0872 Rule G5.2 binds them and requires the
response nonce to be computed as in A5; the router's outcome frames are built by
`wrap_outbound_envelope` with the payload-hash nonce and emitted through
`send_best`. D12's MUST therefore displaces G5.2 for those two kinds. RFC-0871
requires the announce envelope to carry a content-derived nonce; D12 displaces
that derivation for the five announce kinds. There is no rule here that asks an
outcome kind to carry a content-derived nonce, so the rule is uniform across all
eleven kinds.

## Withdrawn rules

- **D7's origin field.** An earlier revision bound an outcome to a recorded
  `origin_node`. Withdrawn: across a relay hop the origin does not know the final
  responder, and outcomes are broadcast, so no responder identity the origin
  could record is the one that signs. RFC-0982's D7 binds to a CSPRNG bearer
  token instead.
- **D8's `sender_id` clause.** Withdrawn as self-asserted: `ReceiveContext.sender_id`
  is `envelope.source_peer` verified only against itself, so requiring it to be
  `Some` is free for an attacker.
- **D9's per-`sender_id` keying.** Withdrawn for the same reason.
- **D9b's budget scope.** Withdrawn: D9b never scoped the budget. It governs
  which reservation set a frame enters, and it is RFC-0982's rule.
- **A `ReferenceDispatcher::new` constructor argument for the fence.** Withdrawn:
  the cache is taken **by value**, so a `ValidationCache` builder injects the set
  with no signature change and no call site changes. The tree has 32
  `ReferenceDispatcher::new` call sites today; the constructor signature is
  unchanged and the builder changes none of them.
- **A private `broadcast_admitted_kinds` field.** Withdrawn and moved: privacy
  removes the setter but not the caller-supplied constructor argument, and it
  breaks eight external struct-literal sites for no security gain.

## Rationale

### Why identity binding rather than a key registry

RFC-0875 states plainly that its check set "does not deliver authentication".
This document does not claim to change that. What it claims is narrower and is
checkable: **the node id a payload asserts for the sender must be the node id
derived from the key that signed the envelope.** That closes the group-HMAC path
— where any mesh member can insert itself as `Verified` or withdraw any other
node — without pretending a key registry exists.

### Why receiver-owned state rather than a per-sender limit

No authenticated sender identity exists at this layer. `from_did` is
self-asserted, `ReceiveContext.sender_id` is `envelope.source_peer` verified
against itself, and `source_transport` alone identifies a transport, not a
sender. A limit keyed on any of those moves the bypass rather than removing it.
D9 therefore rests on state the receiver owns, and states what that costs: a
flooder can convert the bound into a denial of the inbound path.

## Roles and Authorities

| Role            | Authority                                                          | Out of scope                                                                                                                                            |
| --------------- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Receiver        | refuses an envelope whose asserted sender id is not signer-derived | cannot authenticate the sender; RFC-0875's check set does not deliver it                                                                                |
| Signing key     | derives the node id every sender-bound field must equal            | cannot be rotated without re-derivation under D4b                                                                                                       |
| Operator        | supplies the persistent identity key                               | cannot widen the check set; there is no operator configuration surface in D3–D12 — D3's kind set is a constructor argument the receiver's code supplies |
| `octo-protocol` | surfaces the verified signer under D4a                             | must not hardcode the router's dispatch table — a Layer A/B dependency on Layer C; D3's kind set is carried by construction, not as a UUID list         |

### Out-of-scope roles

The peer table's eviction policy and the gossip cache's merge policy are bounded
per sender and per cache (FW-0981-2): 32 `known_peers` per gossip frame, 16
discovered entries per sender, and 128 gossip-cache entries evicted oldest-first.
No further eviction policy is specified here.

## Dependencies

**Requires.**

- **RFC-0870** — NodeEnvelope adoption, whose transitional acceptance D10 amends.
- **RFC-0871** — the announce kinds D4 binds, and the announce envelope's
  content-derived nonce D12 displaces for the five announce kinds.
- **RFC-0872** — the response rules, whose G5.2 D12 displaces for the two outcome
  kinds.
- **RFC-0875** — the admission check set this document runs behind.
- **RFC-0876** — the recipient rule G5.20.
- **RFC-0979** — operational key derivation. **Required, not Optional**: D4b gates
  D4, and a document that calls RFC-0979 optional cannot enable D4 without it.

**Amends.**

- **RFC-0875 Rule G5.10** — the authorization rule. D3 displaces FW-0875-6 for a
  kind in `authorization_signature_only_kinds` and for no other kind.
- **RFC-0872 Rule G5.2, for the two outcome kinds** — G5.2 binds the response
  nonce as in A5; D12 requires a CSPRNG or per-emission counter for every kind
  the `New` branch dispatches, and the router's outbound builder derives the
  nonce from the payload body.
- **RFC-0871, the announce envelope's content-derived nonce** — D12 displaces the
  derivation for the five announce kinds.
- **RFC-0870, the NodeEnvelope-adoption transitional acceptance.** Its adoption
  row requires a receiver to accept **both** the legacy discriminant-byte form
  and the `NodeEnvelope` form, with a deprecation window for the legacy form;
  §NodeEnvelope Version Tag (whose Migration paragraph is inline) carries the
  same window. **D10 deletes the legacy form's dispatch branch, so that
  acceptance is amended away.**

**Not amended here.** RFC-0876 G5.20, RFC-0872 G5.1 and G5.7, and RFC-0871
§Node Role are displaced by **RFC-0982's** rules, and are declared there. This
document displaces none of those; its own amendments are the four bullets in
§Amends above. **RFC-0982's Amends list also names RFC-0872 G5.2 and the
announce nonce**; the rule that displaces them is D12 here, and RFC-0982's D7
does not touch the nonce.

## Design Goals

| Goal                             | How this document meets it                                                                                                                       |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| The check set actually runs      | D11 calls `admit_with_signer` on the `New` branch and D10 deleted the legacy branch that bypassed it for seven kinds                             |
| A signature means one signer     | D3 requires exactly one `Signature` and no other entry, so `verify_all`'s per-entry signer derivation is singular                                |
| A claimed id is not a credential | D4, D5 and D6 bind the sender-bound fields to the signing key and forbid payload-asserted ids from addressing outbound actions                   |
| The bound is not attacker-chosen | D9 and D9a key on receiver-owned state only, and D9a uses two node-scoped buckets so an inbound flood cannot deny `route()`                      |
| No new configuration surface     | none of D3 through D12 adds an operator flag; D3's kind set is a constructor argument and the only operator input is the persistent identity key |

## RFC-0008 Execution Class Mapping

| Rule | Class | Rationale                                                                                             |
| ---- | ----- | ----------------------------------------------------------------------------------------------------- |
| D3   | A     | a pure predicate over the authorization vector                                                        |
| D4   | B     | compares a payload field against a key-derived value at the handler                                   |
| D4a  | A     | a signature change to `admit`, no new state                                                           |
| D4b  | B     | introduces persistent state and a derived identity                                                    |
| D5   | A     | a prohibition on two code paths                                                                       |
| D6   | B     | compares a payload field against a key-derived value at the handler, as D4                            |
| D9   | B     | receiver-owned mutable budget, charged unconditionally                                                |
| D9a  | B     | two node-scoped buckets replacing two never-evicted maps                                              |
| D10  | A     | deletes a dispatch branch                                                                             |
| D11  | B     | adds a `ReferenceDispatcher` field and its construction site, and wires `admit` into the `New` branch |
| D12  | B     | replaces a content-derived nonce with a CSPRNG read or a per-emission counter at the outbound builder |

## Lifecycle, Determinism and Error Handling

**Determinism.** D3 and D10 are pure functions of the envelope and the
receiver's configuration. D11 calls `admit`, which reads and writes the replay
caches (`seen_envelope_ids` and `seen_nonces`), so whether a frame is admitted
depends on prior traffic; D9 and D9a likewise read and update receiver-owned
budgets. D4b's persistent key and D12's per-emission counter are state, and a
CSPRNG read makes each emission differ by construction.

**Stateful actors.** Five: the D9 inbound budget, the D9a inbound spend bucket,
the D9a outbound limiter, and the two replay caches `octo-protocol` already owns
— the `seen_envelope_ids` reservation set and `seen_nonces`.

**State machine.** The three budget actors share the machine below; each has its
own allowance and its own refill window.

```mermaid
stateDiagram-v2
    [*] --> Available
    Available --> Charging: frame arrives at on_receive
    Charging --> Available: budget remains
    Charging --> Exhausted: budget reaches zero
    Exhausted --> Available: refill window elapses
    Exhausted --> Refusing: frame arrives
    Refusing --> Exhausted: frame refused before classify_envelope
```

| From      | To        | Trigger                                         | Deterministic? | Side Effects                                         |
| --------- | --------- | ----------------------------------------------- | -------------- | ---------------------------------------------------- |
| Available | Charging  | a frame reaches `on_receive`                    | yes            | the budget is read                                   |
| Charging  | Available | the budget still has allowance                  | yes            | the budget is decremented                            |
| Charging  | Exhausted | the budget reaches zero                         | yes            | the next frame is refused at the top of `on_receive` |
| Exhausted | Available | the refill window elapses                       | yes            | no frame is admitted during the window               |
| Exhausted | Refusing  | a frame arrives while exhausted                 | yes            | the frame is refused before `classify_envelope`      |
| Refusing  | Exhausted | the frame is refused before `classify_envelope` | yes            | the budget is unchanged; no handler runs             |

**The diagram and the table carry the same six transitions.** The two replay
caches are not budgets and not these actors: `seen_envelope_ids` is a
fixed-capacity set evicted oldest-first at `MAX_SEEN_ENVELOPE_IDS` (65 536)
with no refill transition, and `seen_nonces` is bounded oldest-first at
`MAX_SEEN_NONCES` (65 536).

**Error variants.**

| Rule | Refusal                              | Variant and mapping                                                                                                                                                                                                  |
| ---- | ------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D3   | not exactly one `Signature`          | `ProtocolError::AuthorizationFailed`, mapped by `on_receive` to `TransportError::ProtocolRefusal { class: "AuthorizationFailed", .. }`                                                                               |
| D4   | asserted id is not signer-derived    | `ProtocolError::SenderSignerMismatch`, mapped to `TransportError::ProtocolRefusal { class: "SenderSignerMismatch", .. }`                                                                                             |
| D5   | payload-asserted id used as a peer   | the path MUST NOT exist; `known_peers` insertions are bounded per sender (FW-0981-2)                                                                                                                                 |
| D6   | withdraw names another node          | `ProtocolError::SenderSignerMismatch`, mapped to `TransportError::ProtocolRefusal { class: "SenderSignerMismatch", .. }`                                                                                             |
| D9   | budget exhausted                     | `TransportError::BudgetExhausted`, refused at the first statement of `on_receive` before `classify_envelope`                                                                                                         |
| D9   | frame over the size ceiling          | `TransportError::PayloadTooLarge { measured, ceiling: MAX_INBOUND_PAYLOAD_BYTES }`, after the budget charge and before classification                                                                                |
| D9a  | inbound or outbound bucket exhausted | the existing refusal is retained: a `ForwardReject` with reason `RateLimited` on the inbound path, `RouterNodeError::RateLimited` from `route()` on the outbound path; D9a re-keys the bucket and changes no refusal |
| D10  | legacy-form frame                    | `TransportError::LegacyFormRemoved`                                                                                                                                                                                  |
| D11  | `admit` rejects a `New`-form frame   | the frame MUST NOT reach a handler; `on_receive` maps the `ProtocolError` to `TransportError::ProtocolRefusal { class, detail }`                                                                                     |
| D12  | reused `(from_did, nonce)` pair      | `ProtocolError::NonceReuse`, mapped to `TransportError::ProtocolRefusal { class: "NonceReuse", .. }`                                                                                                                 |

**Liveness.** Each budget refills on a window, and the intervals are stated
(FW-0981-13 closed): the D9 inbound budget has a burst of 1 000 tokens and
refills at 100 tokens per second (`INBOUND_BUDGET_MAX_BURST` and
`INBOUND_BUDGET_REFILL_PER_SEC`); the two D9a node-scoped buckets have a burst of
500 tokens and refill at 100 tokens per second (`RateLimiter::new(100, 500)`);
and RFC-0982's D8 capacity-reply budget has a burst of 32 tokens and refills at
1 token per second (`CAPACITY_REPLY_BUDGET_MAX_BURST` and
`CAPACITY_REPLY_BUDGET_REFILL_PER_SEC`). A token unspent beyond the burst is
discarded.

**Recovery.** Every budget this document adds MUST be bounded, and every bound
is stated (FW-0981-11 closed): the D9 inbound budget (1 000 burst, 100/s), the
D9a inbound spend bucket (500 burst, 100/s), the D9a outbound limiter (500
burst, 100/s), `seen_nonces` at `MAX_SEEN_NONCES` (65 536), and the fenced
discovery reservation set RFC-0982's D9b adds at
`MAX_SEEN_DISCOVERY_ENVELOPE_IDS` (4 096). FW-0981-7 is closed. An unbounded map
is the memory-exhaustion primitive this rule prevents, and no bound in this
document is left unstated.

## Security Considerations

**D3 makes the authorization vector singular.** `Capability` and `Proof` entries
are accepted without verification by the dispatcher, so a vector carrying one
valid `Signature` plus a `Capability` would otherwise pass while smuggling an
entry nothing checks.

**D4, D5 and D6 close the group-HMAC path.** `handle_router_announce` verifies
only the group network key before setting `PeerTrust::Verified`, and
`handle_router_withdraw` removes a peer on the same HMAC alone. After D4 and D6,
both require the asserted id to be signer-derived.

**D10 and D11 closed the largest bypass.** Seven discriminators reached
handlers with no envelope id, no recipient and no authorization, and never
reached `admit`; D10 deleted that branch. The `New` branch also reached handlers
without calling `admit`; D11 wired it in. A one-byte legacy frame was sufficient
to bypass the check set entirely.

**D9 bounds frame count, and the transport ceiling bounds frame size.** The
charge is taken before the borsh decode, so a frame of any length costs the same
one budget unit; `NodeTransport::dispatch` refuses a payload over
`MAX_INBOUND_PAYLOAD_BYTES` (1 MiB) with `PayloadTooLarge` before any receiver
sees it, and `on_receive` applies the same ceiling after the charge and before
classification. FW-0981-8 is closed. A broadcast token is disclosed only to the
peers that observe a broadcast frame: an addressed request reaches one peer
(D7c) and every other peer sees only announces, gossip and the outcome, which is
the answer to FW-0981-3.

**The bound is a denial-of-service surface, and this document says so.** A
flooder can exhaust the shared budget and deny the inbound path, because no
authenticated per-peer key exists to reserve against.

## Adversary Analysis

| id  | adversary                     | primitive                                               | defense                                                                                                                                                                                                                              |
| --- | ----------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A1  | mesh member without a key     | send a frame of a dispatched kind                       | refused at check 10 — D3 requires exactly one verifying signature                                                                                                                                                                    |
| A2  | mesh member with a group HMAC | insert itself as a `Verified` peer                      | D4 — `announce.node_id` must equal the node id derived from the signing key                                                                                                                                                          |
| A3  | mesh member with a group HMAC | withdraw any other node from the peer cache             | D6 — `withdraw.node_id` must equal the node id derived from the signing key                                                                                                                                                          |
| A4  | mesh member with a key        | address an outbound action to a payload-asserted id     | D5 — the prohibition covers use, not only recording                                                                                                                                                                                  |
| A5  | flooder                       | exhaust the receiver's inbound budget                   | D9 — a receiver-owned global budget charged as the first statement of `on_receive`, unconditional and pre-signature. No per-sender key exists, so exhaustion denies the inbound path                                                 |
| A6  | flooder                       | drive provider spend through a sender-chosen field      | D9a — two node-scoped buckets replace both never-evicted maps                                                                                                                                                                        |
| A7  | attacker with one keypair     | send a one-byte legacy frame to bypass `admit`          | D10 — the legacy branch is deleted                                                                                                                                                                                                   |
| A8  | Sybil key minter              | evict honest peers from the peer table and gossip cache | **bounded per key** — 32 `known_peers` per gossip frame, 16 discovered entries per sender, 128 gossip-cache entries; a Sybil fleet of distinct keys can still churn the cache, which is stated rather than hidden (FW-0981-2 closed) |
| A9  | flooder                       | grow `seen_nonces` without bound                        | `seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES` (65 536) (FW-0981-7 closed)                                                                                                                                               |

### The 5-Question Adversary Test

| #   | Question                                                                        | D3                                                                                                                                                                                                                                       | D4                                                                                                                                                                                                                                    | D9                                                                                                                                                                                                                                   | D10                                                                                                                                                                                    |
| --- | ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Who benefits?                                                                   | every receiver, which can name one signer                                                                                                                                                                                                | every peer, which can no longer be impersonated by a group-HMAC holder                                                                                                                                                                | the receiver, whose inbound work is bounded by state it owns                                                                                                                                                                         | every receiver, which no longer has an unauthenticated path into a handler                                                                                                             |
| 2   | What's the cost?                                                                | the check the four specialized nodes already pay                                                                                                                                                                                         | a signer-returning `admit` variant and envelope-passing handlers                                                                                                                                                                      | one budget charge per frame, taken pre-signature                                                                                                                                                                                     | deleting a dispatch branch                                                                                                                                                             |
| 3   | What do we gain?                                                                | "the verified signing key" becomes singular, which is what D4 needs                                                                                                                                                                      | a claimed id is no longer a credential                                                                                                                                                                                                | the cheapest attacker primitive — attacker-authored bytes through classify and decode — is charged                                                                                                                                   | the check set applies to seven kinds that bypassed it entirely                                                                                                                         |
| 4   | What's our defense? — type, cost to a legitimate operation, false-positive rate | **Type:** a predicate over the authorization vector. **Cost:** none beyond check 10. **False positives:** a legitimate frame carrying a `Capability` or `Proof` is refused — correct, since no dispatched kind is specified to carry one | **Type:** signer-derived id comparison. **Cost:** a persistent key and re-derived peer entries. **False positives:** a node whose key rotates is refused until its peers re-derive — the D4b consequence, and a real operational cost | **Type:** receiver-owned global budget. **Cost:** a budget charge per frame. **False positives:** a flooder can exhaust the shared budget and deny the inbound path, because no authenticated per-peer key exists to reserve against | **Type:** branch deletion. **Cost:** the legacy form's senders must move to `NodeEnvelope`. **False positives:** none — the tree is pre-production and no compatibility window is owed |
| 5   | What's the residual?                                                            | D3 does not verify a `Capability` or a `Proof`; it refuses them                                                                                                                                                                          | D4b derives the node id from the configured seed and network id; a rotated key is a new identity until peers re-derive                                                                                                                | the bound is a denial-of-service surface, and D9 says so                                                                                                                                                                             | every refusal has a named transport variant: `ProtocolRefusal`, `BudgetExhausted`, `LegacyFormRemoved` or `PayloadTooLarge` (FW-0981-10 closed)                                        |

## Implicit Assumptions Audit

### Code preconditions

| Assumption                                       | Rules   | If it fails                                             | Status                                                                                                                                                                                           |
| ------------------------------------------------ | ------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A persistent identity key exists                 | D4b, D4 | high — D4 would refuse the node's own announces         | **implemented** — the builder accepts an explicit `identity_key` or derives a persistent key seed from the configured node id and network id; the derived public key becomes `config.node_id`    |
| `admit` can surface the signer                   | D4a, D4 | high — D4 has nothing to compare against                | **verified implementable** — a variant returning `VerifiedSigner`, with `on_receive` passing `&NodeEnvelope`                                                                                     |
| `verify_all` derives one signer per entry        | D3      | high — "exactly one" would be unmotivated               | **verified** — it loops over every authorization and derives a signer key per entry                                                                                                              |
| The `New` branch reaches `admit`                 | D11     | high — D3, D4, D9 and D10 do not run until it does      | **verified** — `on_receive`'s `New` branch calls `admit_with_signer` after decode and before any handler                                                                                         |
| The legacy branch is the other `admit` bypass    | D10     | high — a second bypass would leave D3 bypassable        | **verified and closed** — seven discriminators `0xC3`–`0xC7`, `0xCA`, `0xCB` were routed; `0xC8`/`0xC9` fell to the default arm; D10 deleted the branch and `on_receive` refuses the Legacy form |
| `ReceiveContext` exposes an authenticated sender | D9, D9a | high — D9 names a key an attacker can mint              | **false** — `sender_id` is `envelope.source_peer`, verified only against itself. D9 and D9a therefore key on no sender identity at all                                                           |
| Resource availability                            | D9, D9a | high — an unbounded bucket is the primitive it prevents | **verified** — the two D9a buckets are node-scoped and need no eviction; `seen_nonces` is bounded at `MAX_SEEN_NONCES` and the fenced discovery set at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS`         |

### BLUEPRINT's eight categories

| Category              | Assumption                                        | Status                                                                                                                                                                                                                  |
| --------------------- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Operator trust        | the operator supplies a persistent identity key   | **implemented path; operator responsibility remains** — D4b's builder key is supplied or derived from the configured node id and network id, and the operator remains responsible for a durable configured key          |
| Platform trust        | the transport's `sender_id` identifies the sender | **false** — `sender_id` is `envelope.source_peer`, verified only against itself. No rule here keys on it                                                                                                                |
| Time source           | a coarse clock is fine for a budget               | **stated** — D9's budget refills at 100 tokens/s (burst 1 000), D9a at 100 tokens/s (burst 500) and D8 at 1 token/s (burst 32); the intervals are in §Lifecycle Requirements (FW-0981-13 closed).                       |
| Network partition     | a partitioned node cannot be reached              | **assumed**                                                                                                                                                                                                             |
| Upgrade safety        | old-code peers are refused by new-code receivers  | **assumed and true** — the tree is pre-production, so there is no compatibility window and no dual-write period                                                                                                         |
| Configuration         | the check set has no configuration surface        | **true for D3 through D12** — no rule here adds an operator flag; D3's kind set is a constructor argument. The broadcast-admission flag is RFC-0982's, and its tension with G3's metric is recorded there as FW-0981-12 |
| Identity stability    | a node's key does not rotate                      | **assumed** — D4b derives the node id from the signing key, so a rotated key is a new identity until peers re-derive                                                                                                    |
| Resource availability | Disk, memory and bandwidth are available          | **verified** — every budget D9 and D9a add MUST be bounded; `seen_nonces` is bounded at `MAX_SEEN_NONCES` and the fenced discovery set at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS`                                             |

## Performance Targets

The added per-frame cost is one budget charge (D9) and one predicate over the
authorization vector (D3). **D9's budget bounds frame count, and the transport
ceiling bounds frame size**: a frame over 1 MiB is refused `PayloadTooLarge`
before classification, so no receiver parses it.

## Test Vectors

| id         | vector                                                                                                                                                                                                  |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0981-3  | an envelope of a listed kind whose authorization vector is empty is refused `AuthorizationFailed` (D3)                                                                                                  |
| TV-0981-4  | an envelope carrying one `Signature` plus a `Capability` is refused `AuthorizationFailed` (D3)                                                                                                          |
| TV-0981-5  | an envelope carrying two `Signature` entries is refused `AuthorizationFailed` (D3)                                                                                                                      |
| TV-0981-6  | an envelope carrying only a `Proof` is refused `AuthorizationFailed` (D3)                                                                                                                               |
| TV-0981-7  | an announce whose `node_id` is not derived from the signing key is refused `SenderSignerMismatch` (D4)                                                                                                  |
| TV-0981-8  | a gossip whose `sender_id` is not derived from the signing key is refused `SenderSignerMismatch` (D4)                                                                                                   |
| TV-0981-9  | a peer id carried in gossip's `known_peers`, which D4 does not bind, does not enter the peer cache as `Verified`; an announce whose `node_id` equals the signer-derived id may enter as `Verified` (D5) |
| TV-0981-10 | a withdraw naming another node is refused `SenderSignerMismatch` (D6)                                                                                                                                   |
| TV-0981-13 | a node that restarts presents the same derived node id (D4b)                                                                                                                                            |
| TV-0981-17 | a legacy-discriminator frame of any kind is refused (D10)                                                                                                                                               |
| TV-0981-19 | two gossip emissions in one second produce distinct, CSPRNG- or counter-derived nonces (D12)                                                                                                            |
| TV-0981-21 | an envelope of a listed kind whose authorization vector is exactly one verifying `Signature` and nothing else is admitted (D3)                                                                          |
| TV-0981-22 | an empty payload, a frame that fails borsh decode, and a frame of an unknown kind each still consume the global budget, because the charge is the first statement of `on_receive` (D9)                  |
| TV-0981-24 | an inbound flood does not rate-limit the node's own `route()`, because D9a's inbound and outbound buckets are separate (D9a)                                                                            |
| TV-0981-29 | the two node-scoped spend buckets do not grow without bound, and `consumer_buckets` and `peer_buckets` are both removed (D9a)                                                                           |
| TV-0981-30 | a `New`-form frame whose `admit` fails never reaches a handler, because `on_receive` calls `admit` before dispatch (D11)                                                                                |
| TV-0981-31 | a payload over `MAX_INBOUND_PAYLOAD_BYTES` is refused `PayloadTooLarge` by `NodeTransport::dispatch` and by `on_receive` after the D9 charge, and reaches no handler (FW-0981-8)                        |
| TV-0981-32 | one gossip sender processes at most 32 `known_peers`, and one sender holds at most 16 discovered entries in `PeerCache` (FW-0981-2)                                                                     |
| TV-0981-33 | D9, D10 and handler-level protocol refusals map to `BudgetExhausted`, `LegacyFormRemoved` and `ProtocolRefusal { class, .. }` (FW-0981-10)                                                              |

**Withdrawn.** TV-0981-25 asserted a closure property D2 does not deliver; D2 has
moved to RFC-0982 and the vector is withdrawn.

**Moved to RFC-0982.** TV-0981-1, -2, -11, -12, -14, -15, -16, -18, -20, -23,
-26 and -28 exercise rules that now live there, and are carried as TV-0982-1
through TV-0982-15. **v0.12's TV-0981-27 is not among them**: it is the D9 budget
vector, which stays here and is carried as TV-0981-22 in this revision.
**TV-0981-29 restores v0.12's TV-0981-22**, the D9a bucket vector v0.13 dropped.
**TV-0981-30 is new** and covers D11.

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — D4a's signer-returning `admit`
  variant, D3's arm in the authorization rule, and D3's construction-supplied
  `authorization_signature_only_kinds` field on `DispatcherConfig`.
- **The eight external `DispatcherConfig` struct-literal sites**, which an
  exhaustively-literal struct breaks when a field is added: D3 requires the four
  specialized nodes to supply an empty set at
  `crates/octo-capability-issuer-node/src/node.rs`,
  `crates/octo-identity-resolver-node/src/node.rs`,
  `crates/octo-wallet-node/src/node.rs` and
  `crates/octo-reputation-anchor-node/src/node.rs`; the router at
  `crates/quota-router-core/src/node/mod.rs`; and the three protocol
  integration-test files at `crates/octo-protocol/tests/tv5_router_announce.rs`,
  `crates/octo-protocol/tests/tv_0875_admission_check_set.rs` and
  `crates/octo-protocol/tests/tv_0981_signature_authorization.rs` supply the
  field at their construction sites.
- `crates/quota-router-core/src/node/handler.rs` — **D11's `admit` call on the
  `New` branch after decode and before dispatch, and the dispatcher-construction
  helper that builds it from the node's id**, D4 (per-kind), D5, D6, **D9's
  budget, charged as the first statement of `QuotaRouterHandler::on_receive`
  before `classify_envelope`**, D9a's re-keying of `check_peer` **and of the
  second inbound `check_consumer` at the `sender_node_id == None` branch** onto
  the **inbound** bucket, D10, and passing `&NodeEnvelope` to handlers.
- `crates/quota-router-core/src/node/mod.rs` — **D11's `ReferenceDispatcher`
  field on `QuotaRouterNode`**, whose construction site holds the
  `ValidationCache` and `DispatcherConfig` that `admit` reads and writes, D4b's
  persistent identity key and
  derived node id, **and `route()`'s own `check_consumer` call site, which D9a
  re-keys onto the separate outbound bucket — it is the outbound limiter, not an
  inbound one, and conflating the two is the self-DoS**. `mod.rs` holds
  `QuotaRouterNode::receive()`, which only calls `transport.dispatch`, so **D9's
  budget is not here**. **D9a's blast radius in `mod.rs` is wider than the
  builder**: `QuotaRouterNode::rate_limiter` is constructed there as a single
  field, and `route_rate_limited()` overwrites it with a zero-capacity limiter
  and asserts that a second `route()` returns `RateLimited`. Both break when D9a
  replaces the single field with two buckets.
- `crates/quota-router-core/src/node/ratelimit.rs` — D9a: removing **both**
  never-evicted `BTreeMap`s, `consumer_buckets` and `peer_buckets`. Its own
  `rate_limiter_per_consumer_isolation` and `rate_limiter_peer_isolation` unit
  tests break with them.
- `crates/quota-router-core/src/node/envelope_v2.rs` — D12's CSPRNG or
  per-emission-counter nonce at `build_node_envelope_to`, replacing
  `blake3(payload_body)` for every kind the `New` branch dispatches, and the
  legacy-form classifier that remains after D10 deletes the dispatch branch.

## Implementation

Path from RFC to missions, once this document is promoted. **The mission graph is
acyclic**, topological order 3, 1, 5, 4, 6, 2.

- **Mission 1 — the signer key reaches the handler.** D4a: the signer-returning
  `admit` variant and passing `&NodeEnvelope` to handlers. **Blocked by Mission
  3**, because a single-valued signer is undefined on a multi-signature vector.
- **Mission 2 — the receiver's inbound path runs the check set.** D10 and D11:
  the legacy branch deleted, the `New` branch calling `admit` before any handler,
  and the `ReferenceDispatcher` field on `QuotaRouterNode` with its construction
  site that D11 needs, with TV-0981-17 and TV-0981-30. **Blocked by Missions 3,
  4, 5 and 6**, so the wiring lands only after every rule the check set enforces.
- **Mission 3 — the signature requirement.** D3, with TV-0981-3, -4, -5, -6 and
  -21. **Blocks Missions 1, 2 and 4.**
- **Mission 4 — sender identity binding.** D4, D5 and D6, with TV-0981-7, -8, -9
  and -10. **Blocked by Missions 1, 3 and 5** — D4a surfaces the signer, D3 makes
  it singular, and D4b makes the node's own key persistent. **Blocks Mission 2.**
- **Mission 5 — derived node identity.** D4b, with TV-0981-13 and the peer-entry
  re-derivation D4b creates. **Gated on RFC-0979.** **Blocks Mission 4.**
- **Mission 6 — admission bounds and the sender nonce.** D9, D9a and D12, with
  TV-0981-19, -22, -24 and -29. **Blocks Mission 2.**

**No mission here is blocked on RFC-0982 or on FW-0981-4.** That is the point of
the split.

## Impact

**Tree changes: eight.** The authorization arm and D3's construction-supplied
kind set in `dispatch.rs` (D3) and the signer-returning `admit` variant (D4a);
the eight external `DispatcherConfig` struct-literal sites that must supply the
field (D3); a `ReferenceDispatcher` field on `QuotaRouterNode`, its construction
site and the `admit` call on the `New` branch (D11); the legacy branch deleted
(D10); the per-kind signer binding at the handler with `&NodeEnvelope` passed in
(D4, D5, D6); a persistent identity key, derived node id and re-derived peer
entries (D4b); the receiver-owned inbound budget and two node-scoped buckets
replacing one field and two never-evicted maps (D9, D9a); and the CSPRNG or
per-emission counter envelope nonce at the outbound builder (D12).

**Value-level changes on existing fields — a clean break.** D4 imposes a new
invariant on `announce.node_id`, `gossip.sender_id` and `withdraw.node_id`: each
must equal the node id derived from the signing key. D12 changes how every
envelope `nonce` is derived for the router's dispatched kinds. **Old-code peers
are refused by new-code receivers.** The tree is pre-production, so there is no
compatibility window and no dual-write period.

**RFC-0875's Rule G5.10, RFC-0872's Rule G5.2 and RFC-0871's announce nonce are
amended, and RFC-0870's transitional acceptance is amended away.** §Dependencies
declares all four and §Promotion Path carries the re-certification conditions.

**Behaviour change.** A router behind `admit` refuses every frame it accepted
before the change that does not carry exactly one valid signature authorization
and no other authorization entry, every frame whose asserted sender id is not
signer-derived, and every legacy-discriminator frame.

## Compatibility

**This document breaks wire values and one wire form.** A receiver carrying these
rules refuses a pre-change sender's frames whose asserted node id is not derived
from its signing key, refuses a repeated content-derived nonce as `NonceReuse`,
and **refuses every legacy-discriminator frame of every kind**. That last refusal
deletes a form RFC-0870's transitional acceptance currently requires receivers to
accept; because the tree is pre-production the disposition is a clean break with
no window, no dual-write period and no dated retirement, per
`docs/BLUEPRINT.md` §Compatibility — but the amendment is declared in
§Dependencies rather than left implicit. **This document is implemented, so the
comparison is pre-change code against the current tree, not one RFC revision
against another.**

**The RFC-0872 response displacements are split.** G5.1 and G5.7 are displaced
by RFC-0982's D7, and are declared and carried there. **G5.2 is displaced here by
D12** for the two outcome kinds, and the RFC-0871 announce nonce with it.

## Promotion Path

RFC-0875 and RFC-0876 are a coupled pair, so BLUEPRINT's 2-cycle atomic-promotion
rule does not apply to RFC-0981's own promotion. But this document **amends
RFC-0875's G5.10, RFC-0870's transitional acceptance, RFC-0872's G5.2 and
RFC-0871's announce nonce**. Promotion therefore requires:

1. An author and maintainer named in §Authors and §Maintainers — **met**.
2. An independent adversarial review reaching no open CRITICAL or HIGH finding.
3. RFC-0875 and RFC-0876 re-version and re-certify together, and RFC-0875's
   §Status sentence "No other RFC is amended by this document" is corrected.
4. RFC-0875 re-versions and re-certifies G5.10 for the router's dispatched kinds,
   and its own maintainer accepts D3's displacement of FW-0875-6.
5. RFC-0870 re-versions and re-certifies its NodeEnvelope-adoption row and
   §NodeEnvelope Version Tag (whose Migration paragraph is inline), and its own
   maintainer accepts D10's deletion of the legacy form's dispatch branch.
6. RFC-0872 re-versions and re-certifies G5.2 for the two outcome kinds, and its
   own maintainer accepts D12's displacement.
7. RFC-0871 re-versions and re-certifies the announce envelope's content-derived
   nonce for the five announce kinds, and its own maintainer accepts D12's
   displacement.
8. RFC-0979 is accepted, or D4b is re-specified to not depend on it.
9. Acceptance by the RFC-0875 / RFC-0876 maintainer board.

**RFC-0982's promotion is not a condition here.** It requires this document, not
the reverse.

## Future Work

None. Every open item is closed or settled in this revision: FW-0981-1 (persistent
node identity key, distinct from RFC-0979's operational keys), FW-0981-2
(per-sender peer insertions bounded), FW-0981-3 (what the transport exposes to a
non-addressed peer), FW-0981-5 (responder identity binding withdrawn, superseded
by RFC-0982's D7), FW-0981-6 and FW-0981-9 (deployment-supplied kind sets with no
claimed closure or immutability), FW-0981-8 (1 MiB inbound ceiling), FW-0981-10
(named `TransportError` mappings), FW-0981-11 (every bound stated), FW-0981-13
(liveness intervals stated) and FW-0981-18 (RFC-0982's D9b displacement,
registered as FW-0982-1 and closed in RFC-0982 v0.9).

## Related RFCs

- RFC-0870 — NodeEnvelope adoption, whose transitional acceptance D10 amends away.
- RFC-0871 — §Node Role displaced by RFC-0982; the announce envelope's
  content-derived nonce displaced by this document's D12.
- RFC-0872 — G5.1 and G5.7 displaced by RFC-0982; G5.2 displaced by this
  document's D12 for the two outcome kinds.
- RFC-0875 — the admission check set this document runs behind.
- RFC-0876 — the recipient rule G5.20, amended by RFC-0982.
- RFC-0979 — operational key derivation, which D4b depends on.
- **RFC-0982** — broadcast admission for the router's served kinds. **It requires
  this document**, and its rules are implemented in the tree (RFC-0982 v0.9).

## References

- `crates/octo-protocol/src/dispatch.rs` — `DispatcherConfig` (`served_kinds`,
  `node_id`), `ValidationCache`, `ReferenceDispatcher::new`, `admit`,
  `check_recipient`, `verify_all`; D3 adds `authorization_signature_only_kinds`
  to `DispatcherConfig`.
- `crates/octo-protocol/src/node.rs` — `node_id_from_signature_did`, which takes
  a `WireDid`, not a raw key.
- `crates/quota-router-core/src/node/handler.rs` — `on_receive`, the `New`-branch
  dispatch table, the legacy branch, `relay_forward`, the announce and withdraw
  handlers.
- `crates/quota-router-core/src/node/mod.rs` — `route()`, `rate_limiter`,
  `route_rate_limited()`.
- `crates/quota-router-core/src/node/envelope_v2.rs` — `build_node_envelope_to`
  (the `blake3(payload_body)` nonce D12 replaces) and `classify_envelope`.
- `crates/quota-router-core/src/node/ratelimit.rs` — the two never-evicted maps.
- `docs/BLUEPRINT.md` — §Compatibility, §Lifecycle Requirements, §Implicit
  Assumptions Audit, the 5-Question Test.
- `docs/reviews/2026-12-04-the-staleness-gate-fault-tolerance.md`
- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`

## Round-1 to Round-8 Findings and Disposition

Eight rounds, three independent lenses each. Every CRITICAL and HIGH finding is
disposed of here — fixed, withdrawn, or recorded as open. **A cell that records a
later reversal says so rather than reading as current**: several earlier cells
asserted a state that a subsequent revision reversed, and several asserted a
sweep that was never delivered. Both kinds are corrected in place below, because
a disposition table that reads as current when it is not is how the same defect
survived three consecutive rounds.

### Round 1

| Finding                                                                       | Severity | Disposition                                                                                                                                                                                                                          |
| ----------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Kind set omits kinds the router serves                                        | CRITICAL | Fixed in v0.3; narrowed in v0.4; **restored to eleven in v0.5**                                                                                                                                                                      |
| D4 unimplementable: signer key discarded, node id in opaque payload, no store | CRITICAL | **Fixed** — D4 + D4a specify the signer-returning `admit`                                                                                                                                                                            |
| §Impact contradicts the origin field on the wire                              | CRITICAL | **Fixed** — the field is withdrawn                                                                                                                                                                                                   |
| Wrong amendment target: the in-force rule is RFC-0876 G5.20                   | HIGH     | **Fixed**                                                                                                                                                                                                                            |
| D3 amends G5.10, which rejects failing closed on authorization kinds          | HIGH     | **Fixed**                                                                                                                                                                                                                            |
| RFC-0875's clause (iii) not engaged                                           | HIGH     | **Fixed, with the scope corrected in v0.11** — the clause is quoted, but as an excerpt that elides RFC-0875's identity-resolver test citation and its served-kind citation. The earlier claim that it was quoted "in full" was false |
| Overclaims authentication; the AC4 unlock claim is false                      | HIGH     | **Fixed** — no AC4 claim survives                                                                                                                                                                                                    |
| Withdraw is a peer-eviction primitive                                         | HIGH     | **Fixed** — D6                                                                                                                                                                                                                       |
| Gossip `known_peers` injects `Verified` peers                                 | HIGH     | **Corrected** — `try_add` sets `Untrusted`; D5 retargeted at the announce path                                                                                                                                                       |
| Binding records a claim and does not prevent rebinding                        | HIGH     | **Fixed** — D4 derives                                                                                                                                                                                                               |
| Identity key is per-process random                                            | HIGH     | **Fixed** — D4b, gated, recorded unverified                                                                                                                                                                                          |
| Missing BLUEPRINT-required sections                                           | HIGH     | **Fixed**, and extended in v0.5 with role transitions and out-of-scope roles                                                                                                                                                         |
| Atomic-promotion rule misapplied                                              | HIGH     | **Fixed**, and extended in v0.5 with the pair re-certification condition                                                                                                                                                             |

### Round 2

| Finding                                                         | Severity | Disposition                                                                                          |
| --------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------- |
| D4's receiver rule re-introduces the withdrawn round-1 CRITICAL | CRITICAL | **Fixed** — D4a                                                                                      |
| D4 as written refuses every relayed forward request             | CRITICAL | **Fixed** — D4 exempts `origin_node`, governed by D5                                                 |
| D7's precondition is false                                      | CRITICAL | **Fixed** — D7a makes the plumbing normative rather than assumed                                     |
| The unsigned legacy form bypasses D1 and D3                     | CRITICAL | **Fixed** — D10 deletes the branch for **every** kind                                                |
| AC4 claimed while §Motivation withdraws it                      | CRITICAL | **Fixed**                                                                                            |
| D2 admits four non-discovery kinds on reachability grounds      | HIGH     | **Reversed** — round 3 measured the alternative as unimplementable                                   |
| `QUOTA_CAPACITY_REQUEST` is an amplification primitive          | HIGH     | **Fixed** — D8 bounds the **reply**, which is what amplifies                                         |
| `QUOTA_FORWARD_REJECT` completes on an unbound `request_id`     | HIGH     | **Fixed** — D7 binds the outcome                                                                     |
| `release_relay_forward` runs before any response check          | HIGH     | **Fixed** — D7's comparison precedes completion                                                      |
| Sybil eviction via `make_room_for_announce`                     | HIGH     | **Recorded, not fixed** — FW-0981-2                                                                  |
| RFC-0875's cost answered with a SHOULD                          | HIGH     | **Fixed** — D9 is a MUST                                                                             |
| §Impact, "none on the wire", false in substance                 | HIGH     | **Fixed**                                                                                            |
| Missing execution class mapping and §Compatibility              | HIGH     | **Fixed**                                                                                            |
| No human author named                                           | HIGH     | **Fixed in v0.13** — §Authors and §Maintainers name `@mmacedoeu`; §Promotion Path condition 1 is met |

### Round 3

| Finding                                                                          | Severity | Disposition                                                    |
| -------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------- |
| D10's disjunction leaves four legacy discriminators live, bypassing D8 and D3    | CRITICAL | **Fixed** — D10 deletes the branch for every kind              |
| D8 changes addressing, not binding: outcomes still complete on `request_id`      | CRITICAL | **Fixed** — D7 binds the outcome; D8's addressing is withdrawn |
| D8's addressed send is unimplementable: no non-test `send_to_peer`, no requester | HIGH     | **Withdrawn** — the four kinds stay in D2 under D7 and D8      |
| D9 keys on sender-asserted material before check 10                              | HIGH     | **Fixed** — D9 keys on receiver-controlled material            |
| D4 is unsatisfiable today and Mission 4 is not gated on D4b                      | HIGH     | **Fixed** — D4b gates D4; Mission 5 blocks Mission 4           |
| Capacity-request amplification survives: the reply is the broadcast              | HIGH     | **Fixed** — D8 bounds the reply                                |
| D8 duplicates node-path plan F29/B1b/B2 without declaring it                     | HIGH     | **Fixed** — the plan is cited; D8's requirement is withdrawn   |
| Amending an Accepted coupled pair without a re-certification condition           | HIGH     | **Fixed** — §Promotion Path condition 4                        |
| D5's evidence is false (`try_add` sets `Untrusted`)                              | MEDIUM   | **Fixed** — corrected and retargeted                           |
| D3 does not define "the verified signing key" with multiple signatures           | MEDIUM   | **Fixed** — D3 requires exactly one                            |
| `QUOTA_PAYLOAD_KINDS` contains one announce kind, not none                       | MEDIUM   | **Fixed**                                                      |
| Legacy branch routes seven discriminators, not nine                              | MEDIUM   | **Fixed** — enumerated; `0xC8`/`0xC9` fall to the default arm  |
| The nonce MUST is on the receiver, not the sender                                | MEDIUM   | **Fixed** — re-scoped to senders                               |
| Gossip-cache Sybil eviction                                                      | MEDIUM   | **Recorded** — A8, FW-0981-2                                   |
| Replay reservation evicts legitimate ids under flood                             | MEDIUM   | **Fixed** — D9 forbids eviction for attacker traffic           |
| RFC-0979 is load-bearing and a Draft but absent from Dependencies                | MEDIUM   | **Fixed**                                                      |
| FW-0875-3's second branch ("or declaring the regimes separate") not engaged      | MEDIUM   | **Fixed** — §Motivation states the reconciliation branch       |
| Role transitions and out-of-scope roles missing                                  | MEDIUM   | **Fixed**                                                      |
| Mission staleness not recorded                                                   | MEDIUM   | **Fixed** — §References                                        |
| `build_response_envelope` errors on a canonical-form `from_did`                  | LOW      | **Recorded** — D7a's builder choice must handle both forms     |

### Round 4

Round 4 was the first round where two lenses independently reached the same
CRITICAL, and the convergence is the finding: D7's binding primitive does not
survive a relay hop.

| Finding                                                                                             | Severity | Disposition                                                                                                                                                                                                                                                                                                                     |
| --------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D7a names a write site that cannot populate `PendingEntry`; `route()` is the only non-test one      | CRITICAL | **Fixed** — v0.6's D7 needs no `PendingEntry` field and names `route()` as its site                                                                                                                                                                                                                                             |
| At `route()` the envelope does not exist yet, and the builder discards `envelope_id`                | CRITICAL | **Withdrawn** — `envelope_id` binding is withdrawn entirely                                                                                                                                                                                                                                                                     |
| D7's verification has no site: outcome handlers receive only the inner payload                      | CRITICAL | **Withdrawn** — the token needs no envelope-scope recomputation                                                                                                                                                                                                                                                                 |
| D7 breaks every relayed forward: a relay re-wraps into a new `envelope_id`                          | CRITICAL | **Fixed** — D7b binds on `request_id`, which the relay preserves                                                                                                                                                                                                                                                                |
| `response_nonce` is keyless, so recomputing it proves nothing                                       | CRITICAL | **Withdrawn** — no nonce-based binding survives; D7 is a CSPRNG token                                                                                                                                                                                                                                                           |
| `release_relay_forward` runs before any check, and its round-2 disposition was false                | CRITICAL | **Fixed** — under D7 the `request_id` comparison is the check, so ordering is not a hole                                                                                                                                                                                                                                        |
| D7 does not deliver the guarantee G7 and A10 assert                                                 | CRITICAL | **Corrected** — G7 and A10 restated at the strength D7 delivers; residual recorded as FW-0981-5                                                                                                                                                                                                                                 |
| D9 names receiver-controlled material that does not exist at the admission point                    | CRITICAL | **Fixed, and the site restated in v0.11** — D9 re-scoped to a receiver-owned global budget; the `sender_id` clause is withdrawn. The site this cell named ("before the `New`-branch dispatch") was measured unsatisfiable in round 9 and the charge now runs as the first statement of `on_receive`, before `classify_envelope` |
| D8's escape clause delegates to D9, which has no outbound dimension                                 | HIGH     | **Fixed** — D8 states its own cap, its own budget and its own refusal condition                                                                                                                                                                                                                                                 |
| D8's bound contradicts D9's "MUST NOT key on sender-asserted material"                              | HIGH     | **Fixed** — the execution-class row no longer says per-sender                                                                                                                                                                                                                                                                   |
| D10 deletes a wire form RFC-0870 requires receivers to accept, undeclared                           | HIGH     | **Fixed** — RFC-0870 added to §Dependencies and §Impact and §Compatibility record a form deletion                                                                                                                                                                                                                               |
| D1 is not gated on D4, D5 and D6                                                                    | HIGH     | **Fixed** — D1c                                                                                                                                                                                                                                                                                                                 |
| D3's clauses admit a mixed vector: one `Signature` plus a `Capability`                              | HIGH     | **Fixed** — D3 refuses any non-`Signature` entry                                                                                                                                                                                                                                                                                |
| The spend bound keys on a sender-chosen field and its bucket map is never evicted                   | HIGH     | **Fixed** — D9a                                                                                                                                                                                                                                                                                                                 |
| The nonce-granularity MUST contradicts D7's `response_nonce` arm                                    | HIGH     | **Dissolved** — no rule asks an outcome kind to carry a content-derived nonce                                                                                                                                                                                                                                                   |
| D9's no-eviction clause is undecidable at checks 8 and 9                                            | HIGH     | **Fixed** — restated as a separate bounded discovery reservation set                                                                                                                                                                                                                                                            |
| D4b's derived `node_id` contradicts the no-configuration claim in §Summary and the peer-table scope | HIGH     | **Fixed** — §Summary restated; D4b names the re-derivation and brings it into scope                                                                                                                                                                                                                                             |
| §Security Considerations points the Sybil gap at FW-0981-4, not FW-0981-2                           | HIGH     | **Fixed**                                                                                                                                                                                                                                                                                                                       |
| §Adversary Analysis is not the 5-Question Adversary Test                                            | HIGH     | **Fixed** — the Q1–Q5 table is added for D1, D4, D7 and D9                                                                                                                                                                                                                                                                      |
| §Implicit Assumptions Audit covers none of BLUEPRINT's eight categories                             | HIGH     | **Fixed** — the eight category rows are added                                                                                                                                                                                                                                                                                   |
| §Specification omits the mandatory subsections and carries no diagram                               | HIGH     | **Fixed** — §System Architecture, §Data Structures, §Algorithms, §Lifecycle Requirements                                                                                                                                                                                                                                        |
| Prose carries version pins and status words                                                         | HIGH     | **Fixed** — stripped; revision history stays in §Version History                                                                                                                                                                                                                                                                |
| v0.5's own prose described tree code as "production"                                                | HIGH     | **Fixed** — "a producer of broadcast announces outside `#[cfg(test)]`"                                                                                                                                                                                                                                                          |
| §Implementation's mission ordering does not gate Mission 7 on Mission 8                             | HIGH     | **Fixed** — Mission 8 blocks Mission 7; Mission 4 blocks Mission 2                                                                                                                                                                                                                                                              |

### Round 5

Round 5 found that v0.6's own central premise was false: it keyed two rules on a
field it called receiver-controlled, and that field is self-asserted. Two lenses
reached that finding independently.

| Finding                                                                                                                                  | Severity | Disposition                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ---------------------------------------------------------------------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D9 and D9a key on `ReceiveContext.sender_id` and call it receiver-controlled; it is `envelope.source_peer`, verified only against itself | CRITICAL | **Fixed** — D9 and D9a key on no sender identity; the audit row is corrected to "false"                                                                                                                                                                                                                                                                                                                                                                               |
| D7's non-disclosure premise is unverifiable, and D7a makes the forward path either dead or token-leaking                                 | CRITICAL | **Fixed** — D7c states the carrier precondition and forbids enabling D7 until it holds                                                                                                                                                                                                                                                                                                                                                                                |
| D8's rule text covers the forward outcome, whose payload has no `known_peers`, so clause 1 forbids the broadcast D7 depends on           | CRITICAL | **Fixed** — D8 is scoped to `QUOTA_CAPACITY_REQUEST`, matching the diagram                                                                                                                                                                                                                                                                                                                                                                                            |
| D1 admits a forward request under Broadcast and no rule bounds the resulting mesh-wide completion and response                           | CRITICAL | **Recorded, not closed** — the completion is **unbounded** in concurrency and response size, and `send_forward_reject` with it; `max_concurrent_forwards` does not gate the local-dispatch branch. **The clause this cell carried, that a discovery budget does not charge a non-discovery kind, is false and was corrected in v0.10**: D9 charges the global budget for all eleven kinds, pre-signature, and what the charge does not do is bound the resulting work |
| The "eight categories" table contains five invented rows and omits five real ones, including Platform trust                              | HIGH     | **Fixed** — replaced with BLUEPRINT's actual eight                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The 5-Question table answers questions of its own invention, not BLUEPRINT's five                                                        | HIGH     | **Fixed** — rewritten to who-benefits / cost / gain / defense with false-positive rate / residual                                                                                                                                                                                                                                                                                                                                                                     |
| The reply budget is unowned: Mission 7 is said to be blocked by Mission 8, which bounds inbound only                                     | HIGH     | **Fixed** — Mission 7 owns D8's budget; Mission 8 blocks Mission 2 instead                                                                                                                                                                                                                                                                                                                                                                                            |
| D9's separate discovery set does not stop the announce replay it is presented as fixing                                                  | HIGH     | **Fixed** — the claim is withdrawn; §Security Considerations states the gap                                                                                                                                                                                                                                                                                                                                                                                           |
| D1c gates D1 on D4, D5 and D6 only, so admission can ship with everything else unbound                                                   | HIGH     | **Fixed** — D1c covers D4 through D10                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| D1c has no enforcement point: `check_recipient` cannot see D4, D5 or D6                                                                  | HIGH     | **Fixed** — `DispatcherConfig.broadcast_admission_enabled`, required by the D1 arm                                                                                                                                                                                                                                                                                                                                                                                    |
| D8 clause 3 requires `sender_id == Some`, which is free for an attacker                                                                  | HIGH     | **Withdrawn** — the clause is removed rather than weakened                                                                                                                                                                                                                                                                                                                                                                                                            |
| A shared global budget with no reservation lets a flooder deny the inbound path                                                          | HIGH     | **Recorded** — stated in D9 and in the 5-question table; needs an authenticated per-peer key                                                                                                                                                                                                                                                                                                                                                                          |
| "No new struct field" is false for D1a, D1c, D8, D9 and D9a                                                                              | HIGH     | **Fixed** — §Data Structures enumerates the new receiver-side state                                                                                                                                                                                                                                                                                                                                                                                                   |
| §Key Files cites `crates/octo-transport/src/receiver.rs`, which does not exist                                                           | HIGH     | **Fixed** — corrected to `octo-transport/src/receiver.rs`, plus `ratelimit.rs` and `ValidationCache`                                                                                                                                                                                                                                                                                                                                                                  |
| D9a names no site, and on the `sender_id == None` branch there is no receiver-controlled key                                             | HIGH     | **Fixed** — D9a keys on receiver-owned global state only                                                                                                                                                                                                                                                                                                                                                                                                              |
| D7a's derivation MUST is unscoped and contradicts D7b for every relay                                                                    | HIGH     | **Fixed** — the MUST binds the originating node at `route()`                                                                                                                                                                                                                                                                                                                                                                                                          |
| D7a has no enforcement site and no test vector                                                                                           | HIGH     | **Recorded** — D7a's constraint is on emission; a receiver-side check would contradict D1                                                                                                                                                                                                                                                                                                                                                                             |
| The nonce MUST amends RFC-0872 Rule G5.2 for the two outcome kinds, undeclared                                                           | HIGH     | **Fixed in v0.7, then reversed in v0.9** — the MUST was scoped to the nine non-outcome kinds; v0.9 covers all eleven and declares the G5.2 displacement. This cell read as current and was not                                                                                                                                                                                                                                                                        |
| §Algorithms, the diagram and §Key Files place D9 and D1c at sites that do not exist                                                      | HIGH     | **Fixed** — D9 attributed to `handler.rs`; D1c moved out of the per-envelope path                                                                                                                                                                                                                                                                                                                                                                                     |
| §Lifecycle Requirements omits the state machine and transition table                                                                     | HIGH     | **Fixed** — a state diagram, a transition table, liveness and recovery are added                                                                                                                                                                                                                                                                                                                                                                                      |
| Prose still carries RFC status words                                                                                                     | HIGH     | **Fixed**                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

### Round 6

Round 6's dominant finding was mechanical and mine: v0.7 rewrote the rules but
left the withdrawn `sender_id` keying in every derived section. All three lenses
found it independently.

| Finding                                                                                                                                                                       | Severity | Disposition                                                                                                                                                                                                                                                                |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The withdrawn per-`sender_id` keying survives at seven normative sites — the reply and budget steps in §Algorithms, the diagram, the execution-class row, A9, A11, TV-0981-18 | CRITICAL | **Fixed** — stripped from all seven                                                                                                                                                                                                                                        |
| Round-5's CRITICAL is disposed of as "bounded by D9's global discovery budget and `max_concurrent_forwards`", and both halves are false                                       | CRITICAL | **Fixed** — the claim is deleted; the completion is recorded as unbounded in concurrency and response size                                                                                                                                                                 |
| D2 has no implementable carrier: hardcoding is a layer inversion, `served_kinds` is the configuration extension D2 forbids                                                    | CRITICAL | **Fixed** — the carrier is named, and D2's prohibition is read as barring operator extension                                                                                                                                                                               |
| D1c gates D1 on D7, D7c gates D7 on FW-0981-4, and FW-0981-4 is declared "Not required by this document"                                                                      | CRITICAL | **Fixed** — the carrier is a hard external prerequisite, and the disclaimer is removed                                                                                                                                                                                     |
| D9a's key is a category, not a value; the map and eviction language is vacuous                                                                                                | HIGH     | **Fixed in v0.8, then corrected again in v0.10** — one node-scoped bucket was the v0.8 answer; round 8 measured that one shared bucket lets an inbound flood rate-limit the node's own `route()`, so D9a now requires two node-scoped buckets and no eviction policy       |
| D9a leaves the active limiter keyed on `sender_id` and names only one of two maps                                                                                             | HIGH     | **Fixed** — `check_peer` and both `BTreeMap`s must go; both call sites named                                                                                                                                                                                               |
| D1c's flag is an operator assertion, not a derived predicate; TV-0981-23 is unconstructible                                                                                   | HIGH     | **Fixed** — stated as an operator assertion; the vector is retargeted at the flag                                                                                                                                                                                          |
| The nonce exclusion rests on a false premise: the router's outcome frames are not RFC-0872 G5.2 responses                                                                     | HIGH     | **Fixed in v0.8, then corrected in v0.9** — the MUST covers all eleven kinds, but "no amendment arises" was false: round 7 measured that G5.2 binds the outcome kinds by kind, and v0.9 declares the displacement. v0.10 adds G5.1 to it                                   |
| D9's site does not exist: there is no `admit` in `quota-router-core`                                                                                                          | HIGH     | **Fixed** — the charge runs as the first statement of `on_receive`, before `classify_envelope`, until Mission 9                                                                                                                                                            |
| §Data Structures omits `discovery_kinds` and misstates `DispatcherConfig`'s fields                                                                                            | HIGH     | **Partially fixed** — `max_ttl_secs` is named, but no `discovery_kinds` field exists anywhere in the document; the row that was added is the `ValidationCache` fence, which v0.9 moved off `DispatcherConfig` entirely. The cell credited a field that was never specified |
| §Key Files understates the `DispatcherConfig` blast radius and misses a `check_consumer` site                                                                                 | HIGH     | **Fixed** — three node crates, two test files, both call sites listed                                                                                                                                                                                                      |
| D4's `none` row is false: `ForwardRejectPayload.peer_id` exists and is consumed                                                                                               | HIGH     | **Fixed** — the row explains that its only consumer is a no-op, and D5 is extended                                                                                                                                                                                         |
| §Status claims every finding is fixed while two are recorded as open                                                                                                          | HIGH     | **Fixed** — restated as "closes or explicitly records"                                                                                                                                                                                                                     |
| G7 and §Summary assert D7's property without D7c's caveat                                                                                                                     | HIGH     | **Fixed** — G7 qualified                                                                                                                                                                                                                                                   |
| The 5-Question Q4 cells supply no false-positive rate                                                                                                                         | HIGH     | **Recorded** — Q4 answers type and cost; the rate is unquantified and no measurement exists                                                                                                                                                                                |
| §Lifecycle covers one of four stateful actors, and the diagram and table disagree                                                                                             | HIGH     | **Partially fixed** — the machine is shared across the budget actors with per-actor parameters; a per-actor diagram is not drawn                                                                                                                                           |
| D8's scoping leaves the reject broadcast unbounded and unmentioned                                                                                                            | HIGH     | **Fixed** — the recorded gap now names `send_forward_reject` and its attacker-forced paths                                                                                                                                                                                 |
| The charge is pre-signature, so an unsigned frame consumes the shared budget                                                                                                  | HIGH     | **Fixed** — stated in D9 and repeated in §Security Considerations                                                                                                                                                                                                          |
| Status words and revision-based §Compatibility phrasing remain                                                                                                                | HIGH     | **Fixed**                                                                                                                                                                                                                                                                  |

### Round 7

Round 7 found three structural contradictions and, for the third consecutive
round, a set of stale derived sections. Both patterns are recorded here.

| Finding                                                                                                                                                                                                                                                 | Severity | Disposition                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `served_kinds` cannot carry D2: it is a `pub Vec` with a public setter and fails at check 5, so D2's closed set is unrepresentable, D1 reduces to the per-node policy R1-4 removed, and D3's "and for no other kind" is false at every other dispatcher | CRITICAL | **Fixed** — D2's carrier is a dedicated `broadcast_admitted_kinds` field                                                                                                                                                                                                                                                                                                                                                                                                       |
| The "no amendment arises" nonce argument is false: the outcome kinds are in `RESPONSE_PAYLOAD_KINDS` and `response_kind_for` maps to them, so G5.2 binds them **by kind** and the router's non-conformance is not an exemption                          | CRITICAL | **Fixed** — the G5.2 displacement is declared as an amendment, with pair re-certification                                                                                                                                                                                                                                                                                                                                                                                      |
| D9's discovery-kind taxonomy is never enumerated, and the fenced set has two mutually exclusive carriers — `ReferenceDispatcher::new(cache, clock, config)` takes the cache separately, so a config field cannot inject into it                         | CRITICAL | **Fixed, and the carrier restated in v0.11** — D9b enumerates the seven discovery kinds. **This cell's carrier claim is reversed and corrected here**: it says the carrier is "a `ValidationCache` field via a new constructor argument", but `ReferenceDispatcher::new` takes the cache **by value**, so a `ValidationCache` builder injects the set with no signature change. The constructor-argument carrier is withdrawn; no `ReferenceDispatcher::new` call site changes |
| The round-5 CRITICAL's false "bounded by" claim survives in the round-5 disposition table                                                                                                                                                               | CRITICAL | **Fixed** — the cell is corrected                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| D9's charge scope is undefined: §Algorithms charges unconditionally while §Rule D8 says a discovery budget does not charge a forward request                                                                                                            | HIGH     | **Partially fixed** — D9b does enumerate the seven and the four, but round 8 found the scope sentence still false: it said "every **admitted** frame" at a pre-classification, pre-check-5, pre-signature site, and §Rule D8 still carried the contradicting "does not charge" clause. Both are corrected in v0.10                                                                                                                                                             |
| The reply step in §Algorithms is unscoped and re-opens the round-5 CRITICAL in a derived section; it also states the budget condition twice                                                                                                             | HIGH     | **Fixed** — scoped to `handle_capacity_request`; the duplicate is deleted                                                                                                                                                                                                                                                                                                                                                                                                      |
| §Summary asserts D7 without D7c and says D9 "bounds" the admission cost                                                                                                                                                                                 | HIGH     | **Fixed** — both qualified                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| The pre-signature charge is nowhere stated, and D9 is asserted as bounding at four sites                                                                                                                                                                | HIGH     | **Partially fixed** — round 8 found the pre-signature statement only in §Security Considerations, never in D9's rule text, and three unqualified "D9 bounds" sites still standing in §Motivation, G6 and §Performance Targets. v0.10 adds the clause to D9's blockquote and qualifies all three                                                                                                                                                                                |
| D1c's disclaimed predicate is restated in §Data Structures, the admission step in §Algorithms, and the diagram                                                                                                                                          | HIGH     | **Partially fixed** — §Data Structures and §Algorithms were corrected, but round 8 found the diagram still evaluating D1c as a derived predicate over three rules, and §Implementation still repeating the D4/D5/D6-only subset. The diagram node now names `broadcast_admission_enabled` and D4 through D10                                                                                                                                                                   |
| D1's refusal variant is unsatisfiable: check 5 precedes check 6                                                                                                                                                                                         | HIGH     | **Fixed** — `UnknownPayloadKind` at check 5; TV-0981-2 corrected                                                                                                                                                                                                                                                                                                                                                                                                               |
| D1a's eleven-kind set contradicts RFC-0871 §Node Role without amending it                                                                                                                                                                               | HIGH     | **Recorded, and the disposition reversed in v0.11** — the two sets are required to differ. **This cell's claim that "the RFC-0871 amendment is not declared here" is no longer true**: §Dependencies now carries an Amends bullet for RFC-0871 §Node Role, and §Promotion Path condition 7 requires RFC-0871 to re-version and re-certify it                                                                                                                                   |
| D9a's re-key collapses the origin's outbound `route()` limiter into the inbound bucket                                                                                                                                                                  | HIGH     | **Recorded** — the single bucket is specified; the self-DoS interaction is not separately mitigated                                                                                                                                                                                                                                                                                                                                                                            |
| §Key Files omits `octo-wallet-node` from the `DispatcherConfig` blast radius                                                                                                                                                                            | HIGH     | **Fixed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| The `send_to_peer` premise is imprecise: a test-harness crate overrides it in `src/lib.rs`                                                                                                                                                              | HIGH     | **Recorded** — D7c's substance stands, since no adapter-backed carrier exists                                                                                                                                                                                                                                                                                                                                                                                                  |
| FW-0981-4's disclaimer survives at §References                                                                                                                                                                                                          | HIGH     | **Fixed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| D9's "before `admit`" survives at eight derived sites                                                                                                                                                                                                   | HIGH     | **Partially fixed, and the sweep was not delivered** — five sites still said "before `admit`" when round 8 re-measured: the architecture diagram, the lifecycle state machine, two transition-table cells and the 5-Question D9 cost cell. All five are swept in v0.10; only D9's qualified "once Mission 9" sentence retains the phrase                                                                                                                                       |
| Map language survives at five sites after D9a declared it vacuous                                                                                                                                                                                       | HIGH     | **Partially fixed, and the sweep was not delivered** — three sites still said "map" when round 8 re-measured: §Lifecycle's actor list, the D9a prose in §Rule D9 and the Resource availability row. All three are swept in v0.10, and D9a's rule text no longer requires eviction for a node-scoped bucket                                                                                                                                                                     |
| §Compatibility reasons in RFC revision numbers                                                                                                                                                                                                          | HIGH     | **Fixed** — pre-change versus post-change code                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Status words survive a third consecutive round                                                                                                                                                                                                          | HIGH     | **Not fixed — they survived a fourth.** Round 8 found four: "once Accepted" in §Implementation, "this Draft" in §Compatibility, and "settled" and "in-force" in §Promotion Path. All four are corrected in v0.10                                                                                                                                                                                                                                                               |
| D5's addressing prohibition is prose, not normative text                                                                                                                                                                                                | HIGH     | **Fixed** — added to the D5 rule blockquote                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Mission 9 claims AC6 is discharged while D10's disposition and error mapping are undefined                                                                                                                                                              | HIGH     | **Fixed** — downgraded to "becomes reachable"                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| §Lifecycle's diagram and table disagree, and two of four actors have no budget semantics                                                                                                                                                                | HIGH     | **Not fixed — recorded twice and still disagreeing.** Round 6 and round 7 each recorded this without fixing it, and round 8 found the same two missing transition rows plus two further defects: "Time bounds" claimed no new clock read while Liveness requires a refill window, and no liveness interval was stated. v0.10 adds the two rows, scopes the clock-read claim to derivations, states the interval, and removes the reservation set from the budget machine       |
| The 5-Question Q4 cells give no false-positive rate                                                                                                                                                                                                     | HIGH     | **Recorded** — the refusal conditions are enumerable rather than probabilistic; no rate is measured                                                                                                                                                                                                                                                                                                                                                                            |
| Round-6's F6 is absent from the round-6 disposition table                                                                                                                                                                                               | HIGH     | **Recorded, but unverifiable** — the round-6 table carries no finding IDs, so no reader can check which cell is F6. The finding is restated in the round-8 table below with its own row                                                                                                                                                                                                                                                                                        |

### Round 8

Round 8 returned six CRITICAL and about twenty HIGH across three lenses. **The
dominant finding is that seven of round 7's own disposition cells claim fixes
that were never delivered** — rows 1441, 1444, 1445, 1452, 1453, 1455 and 1458 —
and each is corrected in place above. Two further cells (1397, 1417) asserted
states that v0.9 reversed, and one (1419) credited a field that exists nowhere in
the document. A disposition table that reads as current when it is not is how
the same defects survived three consecutive rounds.

**Round 8 also found v0.9's own structural fix defective**, which is a different
class from the stale-sweep pattern: the dedicated `broadcast_admitted_kinds`
field was inert as specified, and the fence carrier's rationale reached the wrong
conclusion.

| Finding                                                                                                                                                                                                                                                                                | Severity | Disposition                                                                                                                                                                                                                                                                                                                                                                                                               |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| §Rule D2 still names `served_kinds` as D2's carrier, contradicting §Data Structures, §Algorithms, §Key Files, the round-7 row and the v0.9 history row                                                                                                                                 | CRITICAL | **Fixed** — the paragraph is rewritten to the dedicated field                                                                                                                                                                                                                                                                                                                                                             |
| §Rule D9 still says the discovery-kind set MUST reach `admit` through `DispatcherConfig`, which §Data Structures says cannot work; it also says "the eleven kinds" where D9b says seven                                                                                                | CRITICAL | **Fixed** — the paragraph is rewritten to the `ValidationCache` builder and to the seven discovery kinds                                                                                                                                                                                                                                                                                                                  |
| D9b says the budget charges "every admitted frame", which is false at a pre-classification, pre-check-5, pre-signature site; §Rule D8 still says a discovery budget does not charge a forward request                                                                                  | CRITICAL | **Fixed** — D9b is restated as every frame reaching `on_receive`, admitted or not, and the §Rule D8 clause is corrected                                                                                                                                                                                                                                                                                                   |
| The declared G5.2 displacement is not carried: §Promotion Path never mentions RFC-0872 and item 4 re-versions only the 0875/0876 pair; G5.1 non-conformance is named but never displaced                                                                                               | CRITICAL | **Fixed** — an RFC-0872 G5.1 and G5.2 bullet joins the Amends list, §Promotion Path gains a re-certification condition, and §Impact and §Compatibility name RFC-0872                                                                                                                                                                                                                                                      |
| D9a re-keys inbound `check_peer` and outbound `check_consumer` onto one node-scoped bucket, but `QuotaRouterNode.rate_limiter` is a single field, so an inbound flood rate-limits the node's own `route()`                                                                             | CRITICAL | **Fixed** — D9a requires two node-scoped buckets, states the interaction in the rule, and TV-0981-24 asserts an inbound flood does not rate-limit local `route()`                                                                                                                                                                                                                                                         |
| `broadcast_admitted_kinds` is inert as specified: D1a already requires `served_kinds` to contain the kind, so at the router the two sets coincide; as a `pub Vec` with a public setter it also inherits the defect it was introduced to fix, and no section names which field D3 reads | CRITICAL | **Not fixed — the v0.10 fix was withdrawn in v0.11.** Round 9 measured that a private field with a caller-supplied constructor argument is a public setter by another name, so closure was never enforced, and that privacy breaks six external struct-literal sites for no security gain. D3's arm is still named; the closure claim and the private-field requirement are deleted, and closure is recorded as FW-0981-6 |
| "before `admit`" survives at five derived sites — the architecture diagram, the lifecycle state machine, two transition-table cells and the 5-Question D9 cost cell                                                                                                                    | HIGH     | **Fixed** — all five swept; only D9's qualified "once Mission 9" sentence retains the phrase                                                                                                                                                                                                                                                                                                                              |
| "map" language survives at three sites — §Lifecycle's actor list, the D9a prose in §Rule D9 and the Resource availability row                                                                                                                                                          | HIGH     | **Fixed** — all three swept                                                                                                                                                                                                                                                                                                                                                                                               |
| D9a contradicts itself: the rule MUSTs the bucket be "bounded and evicted" while §Lifecycle says a single bucket needs no eviction policy                                                                                                                                              | HIGH     | **Fixed** — D9a no longer requires eviction for a node-scoped bucket                                                                                                                                                                                                                                                                                                                                                      |
| The architecture diagram evaluates D1c as a derived predicate over three rules, and §Implementation repeats the D4/D5/D6-only subset                                                                                                                                                   | HIGH     | **Fixed** — the node names `broadcast_admission_enabled` and D4 through D10                                                                                                                                                                                                                                                                                                                                               |
| The fence covers seven of eleven kinds, so a forward-request flood still evicts general reservations, contradicting §Security Considerations and TV-0981-20                                                                                                                            | HIGH     | **Fixed** — both are scoped to the seven discovery kinds                                                                                                                                                                                                                                                                                                                                                                  |
| "D9 bounds" is asserted unqualified at §Motivation, G6 and §Performance Targets, and the pre-signature charge appears only in §Security Considerations                                                                                                                                 | HIGH     | **Fixed** — the clause joins D9's blockquote and all three sites are qualified                                                                                                                                                                                                                                                                                                                                            |
| Status words survive a fourth consecutive round: "once Accepted", "this Draft", "settled", "in-force"                                                                                                                                                                                  | HIGH     | **Fixed** — all four corrected                                                                                                                                                                                                                                                                                                                                                                                            |
| §Lifecycle: the diagram and table disagree on two transitions; "Time bounds" claims no new clock read while Liveness requires a refill window; no liveness interval is stated; the reservation set is not a budget actor                                                               | HIGH     | **Fixed** — both rows added, the clock-read claim scoped to derivations, the interval required, and the reservation set removed from the budget machine                                                                                                                                                                                                                                                                   |
| The 5-Question table answers four rules, omitting D8 and D10, which carry adversaries A11 and A6                                                                                                                                                                                       | HIGH     | **Fixed** — a second table carries D8 and D10                                                                                                                                                                                                                                                                                                                                                                             |
| §Status claims every CRITICAL and HIGH from all seven rounds is closed or recorded                                                                                                                                                                                                     | HIGH     | **Fixed** — restated to name the round-8 outcome and the undelivered round-7 cells                                                                                                                                                                                                                                                                                                                                        |
| §Promotion Path condition 2 says "rounds 1, 2, 3 and 4" against the §Status line reading "Rounds 1 to 7"                                                                                                                                                                               | HIGH     | **Fixed** — updated to rounds 1 through 8                                                                                                                                                                                                                                                                                                                                                                                 |
| §Impact says "No field is added, removed or retyped", which is false against this document's own §Data Structures table                                                                                                                                                                | HIGH     | **Fixed** — restated as no wire field, with the added receiver-side state enumerated                                                                                                                                                                                                                                                                                                                                      |
| D1's refusal variant is false at four of five receivers: the specialized nodes serve kinds disjoint from D2, so a Broadcast frame passes check 5 and is refused `InvalidRecipient` at check 6                                                                                          | HIGH     | **Fixed** — the claim is scoped to a receiver whose `served_kinds` is D2, with a per-receiver table; TV-0981-2 matches                                                                                                                                                                                                                                                                                                    |
| The `build_response_envelope` alternative is presented as needing no amendment, but the outcome send sites take only a `request_id` and a relayed outcome would be addressed to the relay                                                                                              | HIGH     | **Fixed** — the alternative's three prerequisites are stated                                                                                                                                                                                                                                                                                                                                                              |
| The fence cannot be populated: `has_envelope_id`, `record_envelope_id` and the crate-private `release_envelope_id` take no kind, and `release_envelope_id` runs on authorization failure                                                                                               | HIGH     | **Fixed** — all three must become kind-aware, stated in D9b, §Data Structures and §Key Files, with TV-0981-28                                                                                                                                                                                                                                                                                                             |
| The stated reason for a new `ReferenceDispatcher::new` argument is wrong: the cache is taken by value, so a `ValidationCache` builder injects the set with no signature change                                                                                                         | HIGH     | **Fixed** — the builder is adopted and the argument change is withdrawn, so no `ReferenceDispatcher::new` call site changes. **The "fourteen-call-site blast radius of which §Key Files named eleven" this cell carried was fabricated and is deleted**: v0.9 contained no such figures, and the tree has 23 `ReferenceDispatcher::new` call sites                                                                        |
| "No non-test `NetworkSender` overrides `send_to_peer`" is false: `InProcessSender` overrides it in a `src/lib.rs` with no `#[cfg(test)]` gate                                                                                                                                          | HIGH     | **Fixed** — restated at all sites as no transport-adapter (Layer D) sender overrides it, naming **both** harness senders. Round 10 found a fourth site (§Implicit Assumptions Audit) still carrying the uncorrected claim; it is corrected in v0.12                                                                                                                                                                       |
| §Implementation does not gate Mission 1 or Mission 4 on Mission 3, though D4a's single-valued signer is undefined on a multi-signature vector                                                                                                                                          | HIGH     | **Fixed** — Mission 3 blocks Missions 1 and 4, and the reason is stated                                                                                                                                                                                                                                                                                                                                                   |
| Three round-7 findings are silently dropped from the round-7 table: the §Status overclaim, the D8/D10 5-Question columns, and a stale "D8 clause 3" cross-reference                                                                                                                    | HIGH     | **Partially fixed** — the §Status overclaim and the D8/D10 columns are rows in this table. **The third, a stale "D8 clause 3" cross-reference, has no row and could not be located in v0.9**, so the claim that all three are rows was false and is withdrawn in the round-9 table                                                                                                                                        |
| The findings-section heading reads "Round-1 to Round-4" and its intro "Four rounds" above subsections covering rounds 1 to 7                                                                                                                                                           | MEDIUM   | **Fixed** — retitled to Round-1 to Round-8                                                                                                                                                                                                                                                                                                                                                                                |
| Round-6's F6 cannot be checked against the round-6 table, which carries no finding IDs                                                                                                                                                                                                 | MEDIUM   | **Recorded as unverified** — F6 cannot be identified, so the claim that it is restated with its own row is withdrawn rather than repeated                                                                                                                                                                                                                                                                                 |

### Round 9

Round 9 returned eight CRITICAL and about twenty-five HIGH across three lenses —
**more CRITICALs than round 8's six**, and four of the eight are regressions v0.10
introduced. Two CRITICALs were reached independently by all three lenses.

**This revision changes method rather than adding surface.** Where a claim is not
supported by source it is deleted; where a fix would require new normative
surface it is recorded as open instead. The open items are named below and in
§Future Work. **Six round-9 "Recorded open" HIGHs carried no FW id and were
invisible in §Future Work**; they are now FW-0981-12 through FW-0981-17.

| Finding                                                                                                                                                                                 | Severity | Disposition                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D2's closure has no enforcement point: a private field still takes its set from a caller-supplied constructor argument, so privacy removes the setter and not the widening path         | CRITICAL | **Withdrawn** — the closure claim and the private-field requirement are deleted; D2 claims the anchor and the set and not closure. Recorded as **FW-0981-6**                                                                                                                                                                                                                                                                                                                                                                                         |
| The private field also breaks six external struct-literal sites for no security gain, and the four specialized nodes need an empty broadcast set the router constructor cannot supply   | CRITICAL | **Withdrawn with the above** — the field is `pub`. **This cell's earlier claim that "the field is no longer private, so the sites keep working" is false and is corrected here**: adding a field to `DispatcherConfig` breaks every exhaustive struct literal regardless of visibility — visibility changes the error (E0451 against E0063), not whether there is one. The six sites break because a field is added. The four specialized nodes' need for an empty broadcast set is unchanged and is met by the caller-supplied constructor argument |
| D9b's charge scope is unsatisfiable at D9's named site: "before the `New`-branch dispatch" is downstream of `classify_envelope` and the borsh decode, so no `payload_kind` exists there | CRITICAL | **Fixed** — the charge moves to the first statement of `on_receive`, before `classify_envelope`, and the kind scoping is deleted                                                                                                                                                                                                                                                                                                                                                                                                                     |
| §Implementation's mission graph is cyclic: "Mission 1 blocks Missions 2, 3 and 4" alongside "Mission 3 blocks Missions 1 and 4"                                                         | CRITICAL | **Fixed** — the 1-to-3 edge is deleted; D3's arm is a pure predicate and needs no handler plumbing                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `seen_nonces` is an uncapped `HashMap` with only a TTL retain, and D1 makes broadcast frames reach checks 8 and 9 for the first time                                                    | CRITICAL | **Recorded open** — FW-0981-7. Bounding it would add surface this revision declines to add                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| D7c's own normative blockquote, §Withdrawn rules and §Alternatives still assert no non-test sender overrides `send_to_peer`; two do, and both confine delivery to one peer              | CRITICAL | **Fixed** — restated at all sites as no transport-adapter sender overrides it, naming both harness senders and their confinement. **Round 10 found a fourth site** — the §Implicit Assumptions Audit row still read "the one override … confines nothing" — and the e2e sender's error was misstated as `PeerUnbound` where it is `Unsupported`; both are corrected in v0.12                                                                                                                                                                         |
| RFC-0870's transitional acceptance is amended away but no promotion condition carries it                                                                                                | CRITICAL | **Fixed** — §Promotion Path condition 6                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| §Status claims the revision "closes the six CRITICAL" when at least two were not closed                                                                                                 | CRITICAL | **Fixed** — §Status restated to name the round-9 outcome and the withdrawals                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| §Implementation still repeats the D4/D5/D6-only subset of D1c's gate                                                                                                                    | HIGH     | **Fixed** — the intro now says D4 through D10, with D4 gated on D4b                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| The architecture diagram places D1c and D3 after `admit`, but D1's arm is check 6 and D3's is check 10, both inside it                                                                  | HIGH     | **Fixed** — the diagram now shows check 6 and check 10 inside the admit node, and the charge site before `classify_envelope`                                                                                                                                                                                                                                                                                                                                                                                                                         |
| The fenced discovery reservation set's bound is never stated as a number, while §Recovery requires every bound to be stated                                                             | HIGH     | **Recorded open** — FW-0981-7                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| §Lifecycle calls the budget actors three in one sentence and four in the next                                                                                                           | HIGH     | **Fixed**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| §Lifecycle's `Available → Refusing` row is unsatisfiable: `Available` means the budget has allowance, and the zero case is already `Exhausted → Refusing`                               | HIGH     | **Fixed** — the row and its diagram edge are deleted; six transitions remain                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| A7 says a Sybil key minter bypasses a rate limit and is "not defended", but D9a forbids every per-sender bucket                                                                         | HIGH     | **Fixed** — restated as closed by D9a's node-scoped keying, with availability as the residual                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| D1's per-receiver table is keyed on "non-D2 kind", so a Broadcast D2 kind is misclassified at the specialized nodes                                                                     | HIGH     | **Fixed** — the table is keyed on whether the receiver serves the kind; TV-0981-2 matches                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TV-0981-25 asserts a closure property D2 does not deliver, and a negative API property needing an unspecified `compile_fail` harness                                                    | HIGH     | **Withdrawn**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| TV-0981-26's set-equality with the match arms is not constructible: Rust has no reflection over match arms                                                                              | HIGH     | **Restated** — a behavioural probe plus a negative list, with match-to-const drift recorded as detectable only by review                                                                                                                                                                                                                                                                                                                                                                                                                             |
| TV-0981-27 names check 10, which does not exist in `quota-router-core` until Mission 9                                                                                                  | HIGH     | **Retargeted** — at frames failing `classify_envelope`, failing borsh decode, and of an unknown kind                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| TV-0981-28 calls a crate-private method from the integration-test surface §Key Files names                                                                                              | HIGH     | **Restated** — it must be an in-crate `#[cfg(test)]` unit test inside `dispatch.rs`                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| §Key Files omits the second inbound `check_consumer` call site and undercounts the breaking `ratelimit.rs` tests                                                                        | HIGH     | **Fixed** — the `sender_node_id == None` branch is named                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| RFC-0872 G5.7, RFC-0871 §Node Role and RFC-0871's announce nonce are displaced by the rules but absent from the Amends list                                                             | HIGH     | **Declared** — three bullets join the Amends list and §Promotion Path conditions 5 and 7 carry them. These declare displacements the rules already create; they add no normative surface                                                                                                                                                                                                                                                                                                                                                             |
| v0.10 asserts "a fourteen-call-site blast radius of which §Key Files named eleven"; v0.9 contains no such figures and the tree has 23 call sites                                        | HIGH     | **Fixed** — the number is deleted; the correct statement is that the builder changes no call site                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| RFC-0979 is declared "Optional" while D4b gates D4 and D1c gates D1 on D4                                                                                                               | HIGH     | **Fixed** — moved to the Dependencies Requires list, with §Promotion Path condition 8                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0875's clause (iii) blockquote says the tree produces envelopes "in production", and the quote is an excerpt, not the clause in full                                                | HIGH     | **Fixed** — annotated as RFC-0875's own wording, with the elision stated; the round-1 cell claiming it was quoted in full is corrected                                                                                                                                                                                                                                                                                                                                                                                                               |
| D1c's `broadcast_admission_enabled` is a per-node policy switch, which contradicts G3's "no per-node policy, no configuration surface"                                                  | HIGH     | **Recorded open** — resolving it means either dropping G3's metric or removing the flag, and both change the document's shape                                                                                                                                                                                                                                                                                                                                                                                                                        |
| §Lifecycle defers the liveness interval to the implementer, while BLUEPRINT requires the RFC to state it                                                                                | HIGH     | **Recorded open** — the interval is a deployment constant, and this revision does not invent one                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| §Summary and §Impact's tree-change enumeration omits the sender-nonce derivation change and D1c's flag                                                                                  | HIGH     | **Recorded open**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The 5-Question Adversary Test answers six rules and omits D3 and D9a, both in D1c's gate chain                                                                                          | HIGH     | **Recorded open**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Mission 9 in §Implementation enumerates AC1, AC2, AC3, AC4 and AC6 and silently omits AC5 and AC7                                                                                       | HIGH     | **Recorded open**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The RFC-0008 Execution Class Mapping uses "deterministic"/"stateful" rather than RFC-0008's A/B/C classes and omits the Rationale column                                                | HIGH     | **Recorded open**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| The round-8 cell claims three dropped round-7 findings "are rows in this table"; the third — a stale "D8 clause 3" cross-reference — has no row and could not be located                | HIGH     | **Recorded as unverified** — the claim is withdrawn rather than restated                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| The round-6 and round-8 cells both claim F6 is "restated in this table with its own row"; the round-6 table carries no finding IDs, so F6 cannot be identified                          | HIGH     | **Recorded as unverified** — the restatement claim is withdrawn                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |

### Round 10

Round 10 returned **eight CRITICAL reports and about twenty-seven HIGH** across
three lenses — the same CRITICAL count as round 9. **The eight reports are three
distinct defects**: the security and implementability lenses each reported the same
three (D9's charge site, D7c's evidence, D2's withdrawal), and the prior-art lens
reported two of them. **Every one of the three is stale derived text, not a design
defect.** A v0.11 change did not reach the sections derived from it, and v0.11's
§Status recorded each sweep as delivered.

**This revision adds no new field, rule or amendment.** It delivers the sweeps
v0.11 claimed, corrects the false claims v0.11 made, and registers the round-10
open items. It also records one displacement it declines to declare (FW-0981-18).

| Finding                                                                                                                                                                                                                       | Severity | Disposition                                                                                                                                                                                                            |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D9's charge-site move survived at eight derived sites — the §Data Structures table, the Recovery table in §Lifecycle Requirements, the A9 threat row, the 5-Question D9 column, §Impact, TV-0981-20 and two disposition cells | CRITICAL | **Fixed** — all eight restated as the first statement of `on_receive`, before `classify_envelope`. The state machine in §Lifecycle Requirements had been updated in v0.11 while the _Recovery table_ beside it had not |
| D7c's evidence correction was delivered at three of four sites; the §Implicit Assumptions Audit row still read "the one override … confines nothing"                                                                          | CRITICAL | **Fixed** — the row names both harness senders and their confinement                                                                                                                                                   |
| D2's withdrawn closure claim and private-field requirement survived at §Algorithms, §Impact, §Rationale and §Dependencies                                                                                                     | CRITICAL | **Fixed** — all four restated as the anchor and the set, with closure recorded as FW-0981-6                                                                                                                            |
| D2's stated surviving security property is false for the adopted carrier: a `pub` field on an exhaustively-literal struct is writable after construction                                                                      | HIGH     | **Recorded open** — FW-0981-6 is extended. D2 claims the anchor and the set and claims nothing about immutability                                                                                                      |
| D3's amendment scope to RFC-0875 is deployment-controlled, because D3's arm reads the mutable field, so §Promotion Path condition 3 cannot be verified from the RFC alone                                                     | HIGH     | **Recorded open** — FW-0981-9                                                                                                                                                                                          |
| FW-0981-7 is declared a precondition of D1 with no gate and no owner; D1c's enumerations listed D4 through D10 only                                                                                                           | HIGH     | **Fixed** — D1c's gate names FW-0981-7's two bounds at all five enumeration sites, and states that the flag cannot represent them either                                                                               |
| D9's unconditional charge bounds frame count, not work; no `max_payload_bytes` ceiling exists and `NodeTransport::dispatch` applies no length check                                                                           | HIGH     | **Recorded open** — FW-0981-8                                                                                                                                                                                          |
| D4 and D6 mandate `ProtocolError` at handlers returning `TransportError`; the mapping gap is disclosed only for D10                                                                                                           | HIGH     | **Recorded open** — FW-0981-10                                                                                                                                                                                         |
| the rule in §Recovery that every bound MUST be stated is applied to one bound and not to the four budgets                                                                                                                     | HIGH     | **Recorded open** — FW-0981-11                                                                                                                                                                                         |
| The round-9 cell claiming the six struct-literal sites "keep working" once the field is `pub` is false: adding a field breaks every exhaustive struct literal regardless of visibility                                        | HIGH     | **Corrected in place** — visibility changes the error (E0451 against E0063), not whether there is one                                                                                                                  |
| The corrected D7c evidence misstated the e2e sender's error as `PeerUnbound`; it returns `Unsupported`, which `NodeTransport::send_to_peer` treats as "try the next sender"                                                   | HIGH     | **Corrected in place** — both D7c's prose and the audit row state the difference, because it is load-bearing for sender selection                                                                                      |
| D9b is credited with charging the global budget at two sites, contradicting its own rule text                                                                                                                                 | HIGH     | **Fixed** — D9 charges; D9b governs only which reservation set a frame enters                                                                                                                                          |
| v0.11's §Status claims the revision "adds no new field, rule or amendment" while it added three Amends bullets and three promotion conditions                                                                                 | HIGH     | **Corrected in place** — restated as no new field or rule, with three already-created displacements declared                                                                                                           |
| Three disposition cells read as current but assert states v0.11 reversed, against the table's own rule that a reversal is recorded in place                                                                                   | HIGH     | **Corrected in place** — the round-7 carrier cell, the round-7 RFC-0871 cell and the round-6 charge-site cell each carry their reversal                                                                                |
| Six round-9 "Recorded open" findings have no FW id and no §Future Work entry                                                                                                                                                  | HIGH     | **Fixed** — FW-0981-12 through FW-0981-17                                                                                                                                                                              |
| D9 partitions the replay reservation into two sets, but no rule states that check 8's lookup must consult **both**; a kind-only lookup breaks RFC-0875 G5.16 across the partition                                             | HIGH     | **Rule stated, displacement not declared** — D9b in §Rule D9 requires the both-sets lookup and both-sets release. The G5.15/G5.16 consequence is **FW-0981-18**, because this revision adds no amendment               |
| `§NodeEnvelope Version Tag Migration` is cited three times as a section of RFC-0870; no such heading exists                                                                                                                   | HIGH     | **Fixed** — corrected to §NodeEnvelope Version Tag, whose Migration paragraph is inline, at all three sites                                                                                                            |
| The RFC-0871 Amends bullet asserts that the Node Role section of RFC-0871 "records that an announce kind is not a served kind"; RFC-0871 says only that an announce MUST NOT travel under a service kind                      | HIGH     | **Fixed** — restated to the text RFC-0871 carries. The "announce is not a served kind" statement is the router's own code comment, which §Rule D2 attributes correctly                                                 |
| The G5.7 displacement is declared and carried by §Promotion Path condition 5, but §Impact and §Compatibility record only G5.1 and G5.2                                                                                        | HIGH     | **Fixed** — G5.7 added to both                                                                                                                                                                                         |
| The RFC-0875 clause (iii) blockquote reorders RFC-0875's sentence, moving the test-only-fixtures clause from before "and no node serves an announce kind" to the end                                                          | HIGH     | **Fixed** — the original order is restored and the reordering is recorded next to the elision note                                                                                                                     |
| TV-0981-27's first clause is not constructible: `classify_envelope_impl` returns `Err` only on `payload.is_empty()`, which `on_receive` refuses before calling it                                                             | HIGH     | **Retargeted** — at the empty payload, which is the constructible case the charge actually covers                                                                                                                      |
| The Resource-availability row in the Implicit Assumptions Audit claims the reservation sets "evict oldest-first at a stated bound", quietly closing a round-9 open finding                                                    | HIGH     | **Fixed** — the clause is deleted and the row names FW-0981-7                                                                                                                                                          |
| Mission 2 in §Implementation assigns TV-0981-25, which v0.11 withdrew                                                                                                                                                         | HIGH     | **Fixed** — the withdrawn vector is removed                                                                                                                                                                            |
| §Key Files undercounts D9a's blast radius: `mod.rs`'s builder and `route_rate_limited()` both break when the single field becomes two buckets                                                                                 | HIGH     | **Fixed** — both named                                                                                                                                                                                                 |
| "Mission 1 blocks Missions 2 and 4" has no rule dependency — D1's arm is a pure predicate — and Mission 2 is already blocked by Mission 4                                                                                     | HIGH     | **Fixed** — the 1-to-2 edge is deleted; the graph stays acyclic                                                                                                                                                        |

## Round-1 (Post-Split) Findings and Disposition

The first independent lens on the split document returned **FAIL**:
CRITICAL=0, HIGH=1, MEDIUM=7, LOW=5 (8 Substantive). Every Substantive finding
is dispositioned here; the five LOW findings were fixed in the same revision.

| Finding                                                                                                                                                           | Severity | Disposition                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The document said the `New` form reached `admit`, but `on_receive` dispatches it straight to handlers and the wiring is stashed                                   | HIGH     | **Fixed** — Summary and Motivation restated honestly; new Rule D11 requires the `New` branch to call `admit`; §Key Files, §Algorithms, §Design Goals, §Security, §Adversarial reasoning and the Implicit Assumptions Audit updated |
| D3's scope had no carrier: RFC-0982's `broadcast_admitted_kinds` is read only for Broadcast envelopes admitted under D1                                           | MEDIUM   | **Fixed** — D3 reads its own construction-supplied `authorization_signature_only_kinds`; the router populates it, the four specialized nodes leave it empty, and RFC-0982 does not define it                                       |
| §Implementation omitted D4b, dropped the D4b to D4 gate, put TV-0981-13 in Mission 4 and duplicated D9/D9a across Missions 2 and 5                                | MEDIUM   | **Fixed** — six missions in topological order 3, 1, 5, 4, 6, 2; Mission 5 is D4b and blocks Mission 4; TV lists redistributed                                                                                                      |
| Mission 5 owned a sender nonce precondition that no rule stated, and §Dependencies attributed the announce-nonce displacement to RFC-0982                         | MEDIUM   | **Fixed** — Rule D12 restores the sender nonce rule with `NonceReuse`; §Dependencies, §Compatibility, §Promotion Path, §Future Work and §Related RFCs declare the RFC-0872 G5.2 and RFC-0871 announce-nonce displacements here     |
| §Test Vectors accounting was inconsistent: TV-0981-22 carried v0.12's TV-0981-27, v0.12's TV-0981-7 and TV-0981-22 were lost, and the moved list named TV-0981-27 | MEDIUM   | **Fixed** — TV-0981-7 restored, TV-0981-29 restores the D9a bucket vector, TV-0981-30 covers D11, and the moved list names only the vectors RFC-0982 carries                                                                       |
| §Impact said five tree changes and omitted D3's `dispatch.rs` arm and the D4/D5/D6 handler names, diverging from §Key Files                                       | MEDIUM   | **Fixed** — §Impact enumerates six changes matching §Key Files, which now names D11, `.dispatch.rs`'s D3 field and `envelope_v2.rs`                                                                                                |
| D9 had no error variant and no disclosed mapping gap; D9a had no error row; "no reservation is made" described nothing at the charge site                         | MEDIUM   | **Fixed** — §Error variants names the existing D9a refusals, discloses the `TransportError` gap for D9 and D11, extends FW-0981-10, and removes the reservation claim                                                              |
| TV-0981-9 said an announce-asserted id does not enter the peer cache as `Verified`, but D5 exempts the field D4 binds                                             | MEDIUM   | **Fixed** — the vector uses a gossiped `known_peers` id D4 does not bind, and states that the D4-bound announce id may be `Verified`                                                                                               |
| §Lifecycle had no determinism statement and no state machine or transition table                                                                                  | LOW      | **Fixed** — determinism paragraph, state diagram and six-row transition table added                                                                                                                                                |
| `relay_forward` was attributed to `node/mod.rs`; it is in `handler.rs`                                                                                            | LOW      | **Fixed** — §References corrected                                                                                                                                                                                                  |
| `node_id_from_signature_did` was described as taking a key; it takes a `WireDid`                                                                                  | LOW      | **Fixed** — D4 says it applies to the verifying `signer_did`; D4a's `VerifiedSigner` carries that DID                                                                                                                              |
| D4 was class B and D6 class A for the same handler-level comparison                                                                                               | LOW      | **Fixed** — D6 is class B, matching D4                                                                                                                                                                                             |
| §Status said AC3's binding "is RFC-0982's D7", which overstates D7, since D7 does not compare origins                                                             | LOW      | **Fixed** — §Status says D7 does not deliver that binding                                                                                                                                                                          |

## Round-2 (Post-Split) Findings and Disposition

The second independent lens on the amended draft returned **FAIL**:
CRITICAL=0, HIGH=0, MEDIUM=4, LOW=5 (4 Substantive). Every finding is
dispositioned here.

| Finding                                                                                                                                                                            | Severity | Disposition                                                                                                                                     |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| The D10 paragraph still said the error table names `ProtocolError::InvalidRecipient` for D10 while the table row names no variant                                                  | MEDIUM   | **Fixed** — the paragraph now says the table names no variant for D10                                                                           |
| D3's new `authorization_signature_only_kinds` field breaks six external `DispatcherConfig` struct-literal sites, which Key Files and Impact omitted                                | MEDIUM   | **Fixed** — Key Files names the four specialized-node crates and the two protocol test files; Impact now enumerates eight tree changes          |
| D11 said it adds one call site and no state, but `admit` lives on `ReferenceDispatcher` and `quota-router-core` has none, so D11 adds a dispatcher field and its construction site | MEDIUM   | **Fixed** — D11, Data Structures, the class mapping (B), Key Files and Impact now name the dispatcher field and its construction site           |
| Lifecycle called D11 pure, omitted `seen_nonces` from the stateful actors, and contradicted itself about `seen_envelope_ids`                                                       | MEDIUM   | **Fixed** — determinism scopes D3 and D10 as pure and puts D11 with the replay caches; five actors include both caches                          |
| FW-0981-10 and the residual cell listed D9a although D9a changes no refusal                                                                                                        | LOW      | **Fixed** — D9a is removed from the gap list and FW-0981-10 says why                                                                            |
| The architecture diagram labelled check 9 `ttl` although check 9 is the nonce replay window                                                                                        | LOW      | **Fixed** — the node reads `check 9 nonce window`                                                                                               |
| RFC-0982's Amends list still claims the G5.2 and announce-nonce displacements RFC-0981 now assigns to D12                                                                          | LOW      | **Fixed on this side** — §Dependencies states the rule is D12 here and RFC-0982's D7 does not touch the nonce; the sibling is recorded as Drift |
| The fix record's closure universe named D5, D6 and D9 while its member list omitted them                                                                                           | LOW      | **Fixed** — the three rule sections are closure members with unchanged sweep entries                                                            |
| "RFC-0982 does not define this set" was ambiguous                                                                                                                                  | LOW      | **Fixed** — reworded to name `authorization_signature_only_kinds`                                                                               |

## Round-3 (Post-Split) Findings and Disposition

The third independent lens on the amended draft returned **FAIL**:
CRITICAL=0, HIGH=0, MEDIUM=2, LOW=7 (2 Substantive). Every finding is
dispositioned here.

| Finding                                                                                                                                                   | Severity | Disposition                                                                                                                 |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------- |
| D11's "no committed path runs the check set" was a tree-wide claim, but the four specialized-node receivers call `dispatcher.admit`                       | MEDIUM   | **Fixed** — scoped to the router and `quota-router-core`; the four specialized receivers are named as running the check set |
| §Recovery and FW-0981-11 said "four budgets" while the Lifecycle defines the D9 budget and the two D9a buckets only                                       | MEDIUM   | **Fixed** — both say three budgets                                                                                          |
| Mission 2 omitted the `ReferenceDispatcher` field and construction site D11 adds                                                                          | LOW      | **Fixed** — Mission 2 names both                                                                                            |
| §Maintainers said "both rules this document amends" after four amendments were declared                                                                   | LOW      | **Fixed** — the sentence names RFC-0875 G5.10 and the board's condition                                                     |
| §References enumerated `DispatcherConfig`'s fields without D3's new one                                                                                   | LOW      | **Fixed** — it names `authorization_signature_only_kinds` as D3's addition                                                  |
| Algorithm 1 stated the D3 predicate without the kind-set scope                                                                                            | LOW      | **Fixed** — it scopes the predicate to `authorization_signature_only_kinds`                                                 |
| The fix record's acceptance miscounted the LOW findings and two of its case/falsification sentences still said six tree changes and listed D9a in the gap | LOW      | **Fixed** — the record's prose is reconciled with v0.16                                                                     |
| The fix record's closure result no longer matched its member and non-member lists                                                                         | LOW      | **Fixed** — the result names the 34 members and the four non-member locations                                               |
| The fix record's §Implementation sweep entry still described the pre-round-1 mission list                                                                 | LOW      | **Fixed** — the sweep entry records the dispatcher state Mission 2 now names                                                |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.1    | 2026-12-10 | Initial draft: discovery recipient form, closed kind set, authorization rule, key binding.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| v0.2    | 2026-12-10 | Adds the forward response origin.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| v0.3    | 2026-12-10 | Round-1 FAIL. Kind set widened to eleven; binding replaced by derivation; origin field withdrawn; payload-id rules added; amendment targets corrected; overclaim withdrawn; BLUEPRINT sections added.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| v0.4    | 2026-12-10 | Round-2 FAIL. Kind set narrowed to seven; D8 requires four kinds to be addressed; D7 withdrawn; D4a plumbing added; D10 legacy refusal; D9 normative bounds; §Impact restated; execution-class mapping and §Compatibility added.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| v0.5    | 2026-12-10 | Round-3 FAIL. **D8's addressed-send requirement withdrawn as unimplementable** and the four kinds restored to D2; **D7 reinstated as a normative requirement with D7a plumbing** so outcomes are bound to their request; **D8 redefined** to bound the reply rather than address the request; **D10 now deletes the legacy branch for every kind**; D9 re-keyed to receiver-controlled material; D4 gated on D4b; D3 requires exactly one signature; D5's evidence corrected; RFC-0979 dependency, role transitions, out-of-scope roles, the pair re-certification condition and the plan overlap declared.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| v0.6    | 2026-12-10 | Round-4 FAIL. **D7 re-keyed from an `envelope_id` / `response_nonce` binding to a CSPRNG `request_id` bearer token**, because round 4 measured that the binding does not survive a relay hop, has no write site, has no verification site, and is keyless; D7a becomes the emit-side constraint that keeps the token undisclosed and D7b states hop invariance. **D8 states its own bound** — a cap, a global outbound reply budget and a `sender_id` requirement — instead of delegating to D9. **D9 re-scoped** to a pre-`admit` bound in `on_receive` on a global budget and `ReceiveContext.sender_id`, with D9a bounding the spend bucket map. D3 refuses any non-`Signature` entry; D1c gates D1 on D4, D5 and D6; D4b names the peer-entry re-derivation; D10's amendment to RFC-0870 declared; §System Architecture, §Data Structures, §Algorithms, §Lifecycle Requirements and the 5-Question Adversary Test added; the eight BLUEPRINT assumption categories added; prose version pins, status words and pre-production terminology violations removed; FW-0981-2 mis-reference corrected; FW-0981-5 records the responder-identity residual.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| v0.7    | 2026-12-10 | Round-5 FAIL. **D9 and D9a no longer key on `ReceiveContext.sender_id`**, which round 5 measured as `envelope.source_peer` verified only against itself — both rules now rest on receiver-owned global state, and the audit row is corrected to "false". **D7c states the carrier precondition**: D7's secrecy argument needs an addressed send that confines delivery to one peer, and no non-test sender overrides `send_to_peer` today, so D7 MUST NOT be enabled until FW-0981-4 holds; D7's derivation MUST is scoped to the originating node so it stops contradicting D7b. **D8 is scoped to `QUOTA_CAPACITY_REQUEST`** so it no longer forbids the outcome broadcast D7 depends on, and its `sender_id` clause is withdrawn. **D1c now covers D4 through D10 and is a runtime predicate** on a `broadcast_admission_enabled` flag. The sender nonce MUST is scoped to the nine non-outcome kinds so it does not amend RFC-0872 Rule G5.2. The five invented assumption categories are replaced with BLUEPRINT's actual eight, and the 5-Question table is rewritten to BLUEPRINT's five questions including false-positive rate. A lifecycle state diagram, transition table, liveness and recovery are added. §Data Structures enumerates the new receiver-side state, §Key Files corrects the transport path and adds `ratelimit.rs` and `ValidationCache`, and the announce-replay claim is withdrawn.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| v0.8    | 2026-12-10 | Round-6 FAIL. **The withdrawn `sender_id` keying is stripped from all seven derived sites** — the reply and budget steps in §Algorithms, the architecture diagram, the execution-class row, A9, A11 and TV-0981-18 — which v0.7 left in place after rewriting the rules. **The round-5 CRITICAL's false disposition is deleted**: `QUOTA_FORWARD_REQUEST` is a non-discovery kind so a discovery budget does not charge it, and `max_concurrent_forwards` does not gate the local-dispatch branch, so the completion is recorded as unbounded in concurrency and response size, and `send_forward_reject` with it. **D2's carrier is named**, resolving the layer-inversion versus configuration-extension contradiction. **FW-0981-4 becomes a hard external prerequisite** instead of a disclaimed dependency, removing the self-defeating gate. **The nonce MUST covers all eleven kinds**, because the router's outcome frames are built by `build_node_envelope_to` with a `blake3(payload_body)` nonce and are not RFC-0872 G5.2 responses, so the earlier exclusion rested on a false premise and no amendment arises. D9a names one node-scoped bucket and requires `check_peer` and both never-evicted `BTreeMap`s removed; D1c's flag is stated as an operator assertion; D9's site becomes the pre-`New`-branch dispatch; §Data Structures and §Key Files are corrected, including the `DispatcherConfig` blast radius across three node crates and two test files; D4's `none` row explains that `reject.peer_id`'s only consumer is a no-op; G7 and §Status are de-overclaimed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| v0.9    | 2026-12-10 | Round-7 FAIL. **D2 gets a dedicated `broadcast_admitted_kinds` field**: `served_kinds` is a `pub Vec` with a public setter and fails at check 5, so it cannot carry a closed normative set, and using it would reduce D1 to the per-node policy R1-4 removed and falsify D3's "and for no other kind" at every other dispatcher. **The RFC-0872 G5.2 displacement is declared as an amendment**: the outcome kinds are in `RESPONSE_PAYLOAD_KINDS` and `response_kind_for` maps to them, so G5.2 binds them by kind and the router's non-conformance is not an exemption — v0.8 argued the reverse twice and was wrong twice. **D9b enumerates the seven discovery kinds** and the fenced set moves to a `ValidationCache` field populated by a new `ReferenceDispatcher::new` argument, since the cache is a separate argument and `ValidationCache::new()` takes none. D1's refusal variant becomes `UnknownPayloadKind` at check 5; D5's addressing prohibition enters the rule text; §Summary, §Status, §Algorithms, the diagram, the execution-class table, A9, TV-0981-2 and -20, §Data Structures, §Key Files, §Lifecycle, §Security Considerations, §References and §Compatibility are swept; the round-4 and round-5 false disposition cells are corrected; AC6 is downgraded to "becomes reachable".                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| v0.10   | 2026-12-10 | Round-8 FAIL, six CRITICAL and about twenty HIGH. **Seven of round 7's own disposition cells claim fixes that were never delivered** (rows 1441, 1444, 1445, 1452, 1453, 1455, 1458) and are corrected in place; two further cells (1397, 1417) asserted states v0.9 reversed, and one (1419) credited a field that exists nowhere in the document. **v0.9's own structural fix was defective**: `broadcast_admitted_kinds` was inert as specified, because D1a already requires `served_kinds` to contain the kind so the two sets coincide at the router, and as a `pub Vec` with a public setter it inherited the very defect it was introduced to fix — the field is now private with one router-supplied constructor, D3's arm is named, and §Rule D2 states that the field decides closure rather than membership. **The fence carrier's rationale reached the wrong conclusion**: `ReferenceDispatcher::new` takes the cache by value, so a `ValidationCache` builder injects the discovery-kind set with no signature change; the constructor-argument change and its fourteen-call-site blast radius are withdrawn. **The fence needs a kind parameter it does not have**: `has_envelope_id`, `record_envelope_id` and the crate-private `release_envelope_id` take only an envelope id, and `release_envelope_id` runs on authorization failure. **D9a requires two node-scoped buckets, not one**: `QuotaRouterNode.rate_limiter` is a single field charged both inbound and outbound, so one shared bucket lets an inbound flood rate-limit the node's own `route()` — a self-inflicted denial of service that v0.9 recorded only in a disposition cell. **D9b's charge scope is restated** as every frame reaching `on_receive`, admitted or not, because the site is pre-classification, pre-check-5 and pre-signature, and the §Rule D8 contradicting "does not charge" clause is corrected. **RFC-0872 G5.1 joins G5.2** in the Amends list, with a §Promotion Path re-certification condition, because D7a makes the broadcast outcome load-bearing. D1's refusal variant is scoped per receiver; §Lifecycle gains two transition rows, a liveness interval and a scoped clock-read claim; the 5-Question test gains D8 and D10 columns; §Status, §Impact, §Compatibility, §Promotion Path, §Motivation, G6, §Performance Targets, §Security Considerations, §Test Vectors, §Key Files and §Implementation are swept.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| v0.11   | 2026-12-10 | Round-9 FAIL, eight CRITICAL and about twenty-five HIGH — more CRITICALs than round 8, four of them regressions v0.10 introduced. **This revision changes method rather than adding surface**: claims the source does not support are deleted, fixes that would require new normative surface are recorded as open instead, and no new field, rule or amendment is added. **D2's closure claim and the private-field requirement are withdrawn** — a private field still takes its set from a caller-supplied constructor argument, so privacy removes the setter and not the widening path, and it breaks six external struct-literal sites for no gain; D2 claims the anchor and the set and not closure, recorded as FW-0981-6. **D9b's charge scope was unsatisfiable at the site D9 named**: before the New-branch dispatch is downstream of classify_envelope and the borsh decode, which return early, so no payload_kind exists there and the cheapest attacker primitive was uncharged; the charge moves to the first statement of on_receive and the kind scoping is deleted. **The mission graph was cyclic** — v0.10 added 3-to-1 without removing v0.9's 1-to-3; the 1-to-3 edge is deleted. **The "fourteen-call-site blast radius of which Key Files named eleven" was fabricated** — v0.9 contains no such figures and the tree has 23 call sites; the number is deleted. **D7c's evidence was false at three sites**: two harness senders override send_to_peer outside cfg(test), and both confine delivery to one peer, so the claim that the override carries no confinement was wrong on both counts; restated as no transport-adapter sender overrides it. **seen_nonces is an uncapped map** and D1 makes broadcast frames reach checks 8 and 9 for the first time, so one keypair plus N nonces grows it without bound — recorded as FW-0981-7, along with the fenced set's unstated bound. RFC-0870's amendment gains a promotion condition; RFC-0872 G5.7, RFC-0871 Node Role and RFC-0871's announce nonce are declared as displacements the rules already create; RFC-0979 moves from Optional to Requires. The architecture diagram is reordered so D1c and D3 sit at check 6 and check 10 inside admit; the Lifecycle Available-to-Refusing row is deleted as unsatisfiable; A7 is restated as closed by D9a; D1's per-receiver table is re-keyed on whether the receiver serves the kind; TV-0981-25 is withdrawn and TV-0981-26, -27 and -28 are restated as constructible. Eight HIGH findings are recorded open rather than fixed, and three disposition cells claiming rows or restatements that do not exist are corrected to unverified.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| v0.12   | 2026-12-10 | Round-10 FAIL, eight CRITICAL reports and about twenty-seven HIGH — the same CRITICAL count as round 9. **The eight reports are three distinct defects, and all three are stale derived text rather than design**: the security and implementability lenses each reported D9s charge site, D7cs evidence and D2s withdrawal, and the prior-art lens reported two of them. **This revision adds no new field, rule or amendment**; it delivers the sweeps v0.11 recorded as delivered and did not, corrects the false claims v0.11 made, and registers the round-10 open items. **D9s charge-site move survived at eight derived sites** — the Data Structures table, the Lifecycle Recovery table, the A9 threat row, the 5-Question D9 column, Impact, TV-0981-20 and two disposition cells — because v0.11 updated the Lifecycle machine and not the Recovery table beside it; all eight are restated. **D7cs evidence survived at a fourth site**, the Implicit Assumptions Audit row, which still read "the one override confines nothing"; it now names both harness senders and their confinement. **D2s withdrawn closure claim and private-field requirement survived at Algorithms, Impact, Rationale and Dependencies**; all four are restated as the anchor and the set, with closure as FW-0981-6. **Two of v0.11s own claims were false and are corrected in place**: the cell asserting the six struct-literal sites "keep working" once the field is pub (adding a field breaks every exhaustive struct literal regardless of visibility — E0451 against E0063 changes the error, not whether there is one), and the Status claim that v0.11 "adds no new field, rule or amendment" when it added three Amends bullets and three promotion conditions. **The corrected D7c evidence was itself wrong**: the e2e sender returns Unsupported, not PeerUnbound, which NodeTransport::send_to_peer treats as "try the next sender" — load-bearing for sender selection. **D9b was credited with charging the global budget at two sites**, contradicting its own rule text; D9 charges, D9b governs only which reservation set a frame enters. **D1cs gate enumerated D4 through D10 only** while FW-0981-7 was declared a precondition of D1 with no gate and no owner; the gate now names FW-0981-7s two bounds at all five enumeration sites. **The Mission 1-to-2 edge was unfounded and redundant** — D1s arm is a pure predicate and Mission 2 is already blocked by Mission 4 — and is deleted; the graph stays acyclic. **Nine round-10 findings are recorded open as FW-0981-8 through FW-0981-18**, including the undeclared RFC-0875 G5.15/G5.16 displacement the fence partition creates, which this revision declines to declare as an amendment. Six round-9 open HIGHs that carried no FW id are registered as FW-0981-12 through FW-0981-17. The mis-cited RFC-0870 section name is corrected at three sites, the RFC-0871 Amends bullet is restated to the text RFC-0871 carries, G5.7 joins G5.1 and G5.2 in Impact and Compatibility, the RFC-0875 clause (iii) blockquotes reordered sentence is restored, TV-0981-27s non-constructible first clause is retargeted to the empty payload, the Resource-availability rows quiet closure of an open finding is deleted, withdrawn TV-0981-25 is removed from Mission 2, and Key Files names D9as full blast radius in mod.rs. |
| v0.13   | 2026-12-10 | **Split.** The rules that depend on FW-0981-4s addressed carrier move to RFC-0982, which Requires this document and records itself blocked. **RFC-0981 keeps D3s signature requirement, D4, D4a, D4b, D5, D6, D9, D9a and D10** — none of which depends on the carrier, and all of which are implementable now. **Two moves are not obvious and are recorded**: D2 is inert without D1, because if Broadcast is refused at check 6 outright then broadcast_admitted_kinds is never consulted; and D9b has no purpose without D1, because Broadcast is refused before the reservation block so no discovery frame ever reaches the fenced set. D3 splits — its signature requirement stays, its read of the broadcast field travels. **D10 is reframed as independent of any broadcast question**: it is what makes the check set apply to the seven legacy discriminators at all, so it no longer waits for RFC-0982. The body is rewritten rather than edited, so no derived section of a removed rule survives; the round-1 to round-10 findings tables are retained verbatim as the review history of the combined document, and the Status says so. The mission graph is restated acyclic with topological order 3, 1, 5, 4, 2, and no mission here is blocked on RFC-0982 or on FW-0981-4. Six anchor-baseline entries are added for historical references in the retained findings tables to rules that moved; no new-text reference was baselined.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| v0.14   | 2026-12-16 | **Round-1 (post-split) FAIL**, 1 HIGH and 7 MEDIUM. **D11 wires `admit` into the `New` branch** and the false present-tense claim is corrected; **D3 gets its own construction-supplied kind set**; **D12 restores the sender nonce rule**; D4b returns as Mission 5 and gates D4; §Test Vectors, §Key Files, §Impact, §Error variants, §Lifecycle, §Dependencies and §Compatibility are reconciled; the five LOW findings are fixed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| v0.15   | 2026-12-16 | **Round-2 (post-split) FAIL**, 4 MEDIUM and 5 LOW. D10's mapping sentence corrected; **D3's field blast radius named**: six external `DispatcherConfig` literal sites in the four specialized-node crates and two protocol tests; **D11 declared class B with a `ReferenceDispatcher` field and construction site**; Lifecycle determinism and the five stateful actors corrected to include `seen_nonces`; check 9 relabelled as the nonce window; D9a removed from the FW-0981-10 gap list; the RFC-0982 G5.2/announce-nonce double-claim recorded as D12 here and sibling drift; the closure now includes D5, D6 and D9.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| v0.16   | 2026-12-16 | **Round-3 (post-split) FAIL**, 2 MEDIUM and 7 LOW. D11's tree claim scoped to the router and `quota-router-core` while naming the four specialized receivers that call `admit`; the "four budgets" count corrected to three in §Recovery and FW-0981-11; Mission 2 carries D11's dispatcher field; §Maintainers, §References and Algorithm 1 corrected; the fix record's prose, closure result and §Implementation sweep reconciled.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| v0.17   | 2026-12-18 | **Post-implementation state applied.** The implemented rules — D3's construction-supplied set, D4a's `admit_with_signer`, D4/D5/D6's handler binding, D4b's persistent derived identity key, D9/D9a's inbound budget and two node-scoped buckets, D10's deleted legacy branch, D11's `admit_with_signer` call, and D12's CSPRNG nonce — restate the live prose out of the pre-implementation tense; AC6 is recorded as discharged with TV-0981-17. The external `DispatcherConfig` struct-literal count moves from six to eight and the live prose states the current 25 `ReferenceDispatcher::new` call sites, with the constructor signature unchanged.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| v0.18   | 2026-12-18 | **RFC-0982's rules and the addressed carrier land.** The addressed-send carrier FW-0981-4 was RFC-0982's external prerequisite and has landed (RFC-0982 v0.9); RFC-0982's D1, D7, D8, D8a and D9b are implemented. FW-0981-7 closes: `ValidationCache::seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES` (65 536) and the fenced discovery set at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS` (4 096). Status, §Lifecycle's replay-cache sentence, §Recovery, Adversary A9, the 5-Question D4b residual, the Implicit Assumptions Audit resource rows, §Future Work and §Related RFCs are swept; FW-0981-4 and FW-0981-7 are removed from §Future Work.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| v0.19   | 2026-12-18 | **Every remaining Future Work item closes.** FW-0981-8 adds a 1 MiB inbound frame ceiling in `NodeTransport::dispatch` and `on_receive` after the D9 charge. FW-0981-2 bounds per-sender peer insertions (32 `known_peers` per gossip frame, 16 discovered entries per sender, 128 gossip-cache entries). FW-0981-10 maps refusals to `TransportError::BudgetExhausted`, `LegacyFormRemoved` and `ProtocolRefusal`. FW-0981-11 and FW-0981-13 state every budget and its interval in §Lifecycle Requirements. FW-0981-1, FW-0981-3, FW-0981-5, FW-0981-6, FW-0981-9 and FW-0981-18 are settled as stated decisions and the §Future Work list is closed to None. Status, D3, D4, D5, D9, §Lifecycle Requirements, Security, Adversary Analysis A8, Implicit Assumptions Audit, Performance Targets, Test Vectors (TV-0981-31..33) and §Future Work are swept.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
