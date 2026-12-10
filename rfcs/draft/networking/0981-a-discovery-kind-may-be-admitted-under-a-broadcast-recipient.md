# RFC-0981 (Networking): The quota router's served kinds are admissible under a broadcast recipient

## Status

Draft, v0.3. Not Accepted. Nothing here may be implemented until it is promoted;
per `docs/BLUEPRINT.md` a mission requires an approved RFC.

**Round-1 adversarial review returned FAIL on three independent lenses** (security,
implementability, prior-art/process). This revision fixes every CRITICAL and HIGH
finding. The findings and their disposition are recorded in §Round-1 Findings and
Disposition, including the two rules that were **withdrawn** rather than repaired.

## Authors

Drafted from the measured blocker in
`missions/open/the-quota-router-receive-path-authenticates-nothing.md`.

## Maintainers

The RFC-0875 / RFC-0876 pair's maintainer board, which RFC-0876 §Dependencies
names, because this document amends rules that pair owns.

## Summary

RFC-0875's recipient rule admits exactly one form — `Direct(the receiver's node
id)` — and RFC-0876's Rule G5.20 adds `Named(the receiver's own canonical DID)`
on a request. Every other form, including `Broadcast`, is refused. The quota
router is a fifth receiver whose announce, gossip, withdraw, response, reject and
capacity-request frames are all `Broadcast`-addressed, and whose announce **is**
its discovery bootstrap — so a node with no configured peers and none yet
discovered has no recipient it may address its first frame to, and its inbound
path cannot be put behind the check set.

This document specifies that **the quota router's served kinds** may carry
`Broadcast` and are then admitted under the **complete** check set, unchanged.
It adds no wire field, no per-node policy and no configuration.

## Motivation

### The blocker is addressing, not authentication

Mission `the-quota-router-receive-path-authenticates-nothing` proves its AC1
cannot land: RFC-0875's recipient check refuses `RecipientRef::Broadcast`, every
outbound site in the router except the forward-request hop wraps with `Broadcast`,
and the router's announce **is** its discovery bootstrap. Addressing cannot fix
it, because the first frame of the mesh protocol cannot name a recipient that
does not exist yet.

### RFC-0875's own argument against broadcast admission, and why it does not apply here

RFC-0875 §Alternatives Considered, the `Relay` row, clause (iii), argues that a
broadcast-admitting policy "buys nothing":

> the only Broadcast-addressed envelopes the tree **produces in production** are
> the announce envelopes … no node serves an announce kind in its served-kind
> set … so an announce is refused by check 5 regardless of the recipient rule. A
> policy that admits a broadcast buys nothing and opens the handler to mesh-wide
> traffic.

**The premise is false for the quota router, and that is the whole of this
document's justification.** The router _does_ serve announce kinds:
`QuotaRouterHandler` routes `QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
`IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE` and `CAPABILITY_ANNOUNCE` to
`handle_router_announce`. For the four specialized nodes, clause (iii) holds and
admitting a broadcast would buy nothing. For the router it buys the entire
inbound regime. This document therefore does not re-open the `Relay` policy; it
records that the router is the case clause (iii) did not cover, which is why
RFC-0875 tracks the reconciliation as **FW-0875-3** — the item this document
closes.

### The review that removed the policy asked for exactly this

RFC-0875 v1.0 carried a per-node policy, `Strict` versus `Relay`. Review finding
R1-4 removed it, on the measured ground that the motivating case did not exist,
and its concrete fix states the condition for re-opening the question:

> Delete `RecipientPolicy::Relay` from this RFC and keep `Strict` as the only
> policy; **if a future protocol genuinely needs broadcast admission, specify it
> then with the concrete inbound path that would carry it.**

The quota router is that concrete inbound path: `QuotaRouterHandler::on_receive`
is a registered `NetworkReceiver`, and `NodeTransport::dispatch` hands it every
inbound payload. This document specifies the admission R1-4's condition names.

### What an admitted envelope provides, stated at the strength it has

Check 10 verifies every `Authorization::Signature` over
`signature_preimage(envelope_id, from_did, payload)` and binds `from_did` to the
signing key — by `check_key_binding` when a key registry is wired, and otherwise
by refusing `SenderSignerMismatch`.

**This is not authentication of a node, and this document does not claim it is.**
RFC-0875 states plainly that the check set "**does not deliver authentication**".
Without a key registry, check 10 requires only that `from_did` _name_ the signing
key — a keypair any peer can mint. So an admitted envelope yields an
**authenticated signing key that is self-asserted as an identity**. The
trust-default mission records the consequence: keying a rate limit on such a key
"would move the bypass, not remove it". **This document therefore does not claim
to unblock that mission's AC4.**

What it does buy is that a frame can no longer be _forged in transit_ by a party
who holds no key, and that a captured envelope cannot be re-addressed or
re-kinded — check 1b recomputes `envelope_id` over the whole envelope minus the
id and authorization, so `payload_kind` and `to_node_id` are committed by the
signature.

## Specification

### Rule D1 — the router's served kinds may be broadcast-addressed

> **Rule D1.** An inbound envelope whose `payload_kind` is a member of the
> **router served-kind set** (Rule D2) MAY carry `RecipientRef::Broadcast`. Such
> an envelope MUST be admitted under the complete check set of RFC-0875 Rule
> G5.9, with no check relaxed, skipped or reordered. Every other `payload_kind`
> MUST be refused under `Broadcast` with `ProtocolError::InvalidRecipient`.

> **Rule D1a (served kinds).** A receiver admitting a Rule D1 envelope MUST have
> every member of the router served-kind set in its `DispatcherConfig::served_kinds`.
> Check 5 (served kind) precedes check 6 (recipient), so a discovery kind that is
> not served is refused before the recipient rule is reached and D1 admits
> nothing.

> **Rule D1b (unset node id).** A receiver whose `DispatcherConfig::node_id` is
> unset MUST refuse a Rule D1 envelope with `ProtocolError::InvalidRecipient`,
> exactly as RFC-0875 Rule G5.12 requires for every other inbound envelope. D1
> does not create an exception to G5.12.

### Rule D2 — the router served-kind set

> **Rule D2.** The router served-kind set is exactly the eleven kinds
> `QuotaRouterHandler` dispatches:
>
> | Kind                | Constant                 | Handler                   |
> | ------------------- | ------------------------ | ------------------------- |
> | forward request     | `QUOTA_FORWARD_REQUEST`  | `handle_forward_request`  |
> | forward response    | `QUOTA_FORWARD_RESPONSE` | `handle_forward_response` |
> | forward reject      | `QUOTA_FORWARD_REJECT`   | `handle_forward_reject`   |
> | capacity gossip     | `QUOTA_CAPACITY_GOSSIP`  | `handle_capacity_gossip`  |
> | capacity request    | `QUOTA_CAPACITY_REQUEST` | `handle_capacity_request` |
> | router announce     | `QUOTA_ROUTER_ANNOUNCE`  | `handle_router_announce`  |
> | wallet announce     | `WALLET_ANNOUNCE`        | `handle_router_announce`  |
> | identity announce   | `IDENTITY_ANNOUNCE`      | `handle_router_announce`  |
> | reputation announce | `REPUTATION_ANNOUNCE`    | `handle_router_announce`  |
> | capability announce | `CAPABILITY_ANNOUNCE`    | `handle_router_announce`  |
> | router withdraw     | `QUOTA_ROUTER_WITHDRAW`  | `handle_router_withdraw`  |
>
> The set is **normative and closed**. A deployment MUST NOT extend it by
> configuration; adding a kind is an amendment to this document.

**The set is the router's whole dispatch table, not a subset of it.** A narrower
set is what round 1 found fatal: an earlier revision admitted only announce,
withdraw and gossip, which left `QUOTA_FORWARD_RESPONSE` and
`QUOTA_FORWARD_REJECT` refused at the recipient check and made the response
verification unreachable. A set narrower than the dispatch table also re-creates
the `Relay` hazard in a new place, because the kinds left out are exactly the
ones whose handlers consume an identity from the payload.

### Rule D3 — a signature authorization is required on the set

> **Rule D3.** An envelope whose `payload_kind` is in the router served-kind set
> MUST carry at least one `Authorization::Signature` that verifies under check 10.
> An envelope whose `authorization` vector is empty, or contains only
> `Capability`, `Proof` or `ThresholdSignature`, MUST be refused with
> `ProtocolError::AuthorizationFailed`.

**D3 amends RFC-0875's Rule G5.10 (the authorization rule), not the recipient
rule.** G5.10 is signature-only by design and states that a `Capability`, a
`Proof` or a `ThresholdSignature` is not verified by it, leaving that to the
consuming handler; making check 10 fail closed on unverified authorization
**kinds** is an alternative G5.10 explicitly **rejects**, tracked as
**FW-0875-6**. **D3 displaces FW-0875-6 for the router served-kind set and for
no other kind.** The four specialized nodes keep G5.10's delegation unchanged.

D3 is a delta over check 10, not a new guarantee: the empty vector is already
refused, so only the non-signature arm is new.

**D3 applies to the kinds in D2 regardless of recipient form.** A `Direct`- or
`Named`-addressed forward request is in the set and is subject to D3.

### Rule D4 — a router's node id is derived from its signing key

> **Rule D4.** A node implementing this document MUST derive its `node_id` from
> its signing key: `node_id` MUST be the public key of the identity key it signs
> envelopes with. A receiver MUST reject, with
> `ProtocolError::SenderSignerMismatch`, an envelope whose payload asserts a
> `node_id` that is not the node id derived from that envelope's verified signing
> key.

> **Rule D4a (persistence).** The identity key MUST be persistent across
> restarts. A node MUST NOT draw a fresh identity key per process.

**D4 replaces a stored binding with a derivation, and round 1 is why.** An
earlier revision specified that a receiver records a `(from_did → signer key,
node_id)` binding from an admitted announce and refuses a later envelope from
that `node_id` under a different key. Review found it unimplementable and
self-defeating: `verify_all` computes `signer_key` as a local and discards it,
`admit` returns `Result<(), ProtocolError>`, `node_id` lives inside
`envelope.payload` which the dispatcher treats as opaque bytes across two codecs
and two layers, and there was no store, conflict policy, expiry or error variant.
Worse, the builder draws `identity_key` from `rand::thread_rng()` per process, so
a restarted node would present a **new key for the same `node_id`** and the
stored binding would refuse it permanently.

Derivation removes the store, the race and the conflict policy at once: if
`node_id` **is** the signing key's public key, an authenticated key names a node
id directly, and no attacker can assert a victim's id without holding the
victim's key. D4a is the remaining requirement that makes this stable, and it is
a real change to how the router is constructed.

### Rule D5 — an id learned from a payload is not an authenticated peer

> **Rule D5.** A `RouterNodeId` read from a Rule D1 envelope's payload — other
> than the sender's own, which Rule D4 binds — MUST NOT be recorded as an
> authenticated peer. In particular, an entry of
> `CapacityGossipPayload::known_peers` MUST NOT be inserted into the peer cache
> with `PeerTrust::Verified`.

`handle_capacity_gossip` merges `gossip.sender_id` and then `try_add`s **every**
`known_peers` entry, and `try_add` sets `PeerTrust::Verified`. D5 forbids that:
a list of ids asserted by one frame is a hint, not a credential.

### Rule D6 — a withdraw may only withdraw its sender

> **Rule D6.** A receiver handling `QUOTA_ROUTER_WITHDRAW` MUST refuse the frame
> unless `withdraw.node_id` equals the node id derived from the envelope's
> verified signing key under Rule D4.

`handle_router_withdraw` removes `withdraw.node_id` from the peer cache, and its
only authentication is a group HMAC that every mesh member holds. Without D6,
admitting the kind would give any member a peer-eviction primitive.

### Rule D7 — the response origin is the existing nonce binding, not a new field

> **Rule D7.** A receiver MUST refuse a `QUOTA_FORWARD_RESPONSE` whose nonce is
> not `response_nonce(responder_node_id, request_envelope_id, response_payload_kind, response_payload)`
> for the pending entry's request, and MUST NOT complete the entry.

**No field is added.** `response_nonce` already exists
(`crates/octo-protocol/src/signing.rs`) and is already used to build response
envelopes (`crates/octo-protocol/src/node.rs`). It binds the responder's node id
**and** the request's envelope id into the response nonce, so the reply's
signature — which covers the envelope id, which covers the nonce — commits to the
request it answers. That is the binding an earlier revision added a field to
obtain, and it needs no wire change.

D7 answers AC3 of the receive-path mission to the extent the substrate allows: it
refuses a response that does not commit to the pending request. It does **not**
prove a boundary against a peer that observed the request — see §Security
Considerations.

## Rationale

### Why a kind-scoped rule rather than a node-scoped policy

RFC-0875 v1.1 removed the policy because "the recipient rule is single and
fail-closed, so there is nothing to configure". A per-node policy makes the rule
configurable, which is what R1-4 measured as a hole. D2 keeps the rule single:
the admissible set is normative, closed, and derived from the router's own
dispatch table rather than from operator configuration. The discriminator is
`payload_kind`, which is committed by the same signature that authenticates the
sender.

### Why not address the discovery bootstrap instead

The mechanism exists — `wrap_outbound_envelope_to` takes a `RecipientRef` and
`PeerCache::canonical_did_for` derives a canonical DID from a node id. It cannot
work for the bootstrap, and the reason is structural: the router's announce **is**
how peers are learned, so a node with no configured peers has no recipient to
name.

### Alternatives Considered

- **Re-introduce `Relay`.** Rejected: `Relay` admitted every broadcast at a node's
  handler, subject only to the served-kind list and the authorization check. D2
  admits eleven named kinds under a strengthened authorization rule (D3) and three
  identity rules (D4, D5, D6).
- **A stored `(from_did → key, node_id)` binding.** Rejected in round 1 as
  unimplementable and self-defeating; replaced by D4's derivation.
- **An `origin_node` field on `ForwardResponsePayload`.** Rejected in round 1:
  `response_nonce` already binds the responder and the request, so the field
  bought nothing the substrate lacked and made §Impact false.
- **Leave the router outside the check set.** This is the status quo, and it is
  the defect the mission was filed for.

## Roles and Authorities

No authority is granted or revoked. D4 and D4a change how a node **derives** its
own id; D5 and D6 constrain what a node may record or remove on another's
assertion.

| Role          | Identifier                | Authority Scope                                   | Who may assume it                          | Who may revoke it       | Lifecycle                         | Source/Ref         |
| ------------- | ------------------------- | ------------------------------------------------- | ------------------------------------------ | ----------------------- | --------------------------------- | ------------------ |
| Receiver      | the node receiving        | none — admits or refuses on the check set's terms | the transport, by delivering to a receiver | nobody                  | stateless per envelope            | RFC-0872 §Roles    |
| Sender        | holder of the sending key | none — may cause an envelope to be delivered      | whoever holds the key                      | the holder, by rotating | stateless                         | RFC-0872 §Roles    |
| Node operator | the deployment            | admin — the node's identity and served kinds      | the deployment, at construction            | by restarting the node  | bounded by the node's lifetime    | RFC-0871 §Roles    |
| The check set | `octo_protocol::dispatch` | none — a pure admission predicate                 | —                                          | —                       | stateless except the replay cache | RFC-0875 Rule G5.9 |

### Role/Authority Coverage Table

| Role          | Identifier                | Authority Scope | Lifecycle                         | Source/Ref         |
| ------------- | ------------------------- | --------------- | --------------------------------- | ------------------ |
| Receiver      | the node receiving        | none            | stateless per envelope            | RFC-0872 §Roles    |
| Sender        | holder of the sending key | none            | stateless                         | RFC-0872 §Roles    |
| Node operator | the deployment            | admin           | bounded by the node's lifetime    | RFC-0871 §Roles    |
| The check set | `octo_protocol::dispatch` | none            | stateless except the replay cache | RFC-0875 Rule G5.9 |

## Dependencies

**Requires.** RFC-0870, RFC-0871, RFC-0872, RFC-0875, RFC-0876.

**Amends.**

- **RFC-0876 Rule G5.20** — the in-force recipient rule, which restates RFC-0875's
  Rule G5.11 and itself refuses `Broadcast`. D1 is an amendment to G5.20's
  in-force form, and to RFC-0875's G5.11 as the rule G5.20 restates.
- **RFC-0875 Rule G5.10** — the authorization rule. D3 displaces FW-0875-6 for
  the router served-kind set.

## Design Goals

| ID  | Goal                                                                                    | Metric                                         |
| --- | --------------------------------------------------------------------------------------- | ---------------------------------------------- |
| G1  | the router's inbound path can run the check set                                         | every kind the router dispatches is admissible |
| G2  | no check is relaxed to achieve G1                                                       | the ordered check set is unchanged             |
| G3  | the rule stays single and fail-closed                                                   | no per-node policy, no configuration surface   |
| G4  | an id asserted in a payload never becomes an authenticated peer without a key behind it | D4, D5, D6                                     |

## Lifecycle, Determinism and Error Handling

**Determinism.** Admission is a pure function of the envelope, the receiver's
configuration and the replay cache. `response_nonce` and `compute_envelope_id`
are content-bound by construction.

**Nonce granularity.** `CapacityGossipPayload::timestamp` is `monotonic_now()`,
which is `elapsed().as_secs()` — **one-second granularity, process-relative** —
and the router's envelope nonce is `blake3(payload_body)`. Two gossip emissions
inside one second with unchanged state therefore produce byte-identical bodies
and identical nonces, and the second is refused as `NonceReuse`. **A receiver
implementing D1 MUST derive the envelope nonce from a CSPRNG or a per-emission
counter, not from the payload hash.** This is a precondition, not a follow-on.

**Error variants.** `InvalidRecipient` (D1, D1b), `AuthorizationFailed` (D3),
`SenderSignerMismatch` (D4, D6), `NonceReuse` (the nonce rule above). No new
variant is required.

## Security Considerations

**Amplification.** The recipient check runs at check 6, **before** replay
reservation and check 10. An attacker-authored envelope freely selects the
discovery branch, and a broadcast frame now costs every node a cache lock and an
Ed25519 verification instead of a free check-6 refusal. A receiver SHOULD bound
per-sender discovery-frame rate before check 8.

**Replay cache.** `MAX_SEEN_ENVELOPE_IDS` is 65_536 with oldest-first eviction,
and the dispatcher's own comment records that an evicted id can be replayed.
Broadcast frames never reached check 8 before this document. A receiver SHOULD
bound discovery-kind reservations separately from the general seen-set.

**What D7 does not prove.** Forward requests are addressed to the one peer the
name resolved to, while outcomes are broadcast. Whether a non-addressed peer can
observe a request — and thus learn `request_id` — depends on what the transport
exposes, which this document does not measure. D7 refuses a response that does
not commit to the pending request; it is **not** proven to be a boundary, and a
claimant must not record it as one.

**What this document does not deliver.** It does not deliver authentication of a
node. See §Motivation.

## Adversary Analysis

| #   | Adversary                               | Attack                                            | Defense                                                                              |
| --- | --------------------------------------- | ------------------------------------------------- | ------------------------------------------------------------------------------------ |
| A1  | any mesh member with the group HMAC key | withdraw an arbitrary peer                        | D6 — a withdraw may only withdraw its own sender                                     |
| A2  | any mesh member                         | inject ids via `known_peers` to become `Verified` | D5 — payload ids are not credentials                                                 |
| A3  | holder of any Ed25519 key               | assert a victim's `node_id`                       | D4 — the node id is derived from the signing key                                     |
| A4  | injector with no key                    | forge a discovery frame                           | D3 — a signature authorization is required; check 1b binds kind and recipient        |
| A5  | captor of a signed envelope             | re-address or re-kind it into the discovery set   | check 1b recomputes `envelope_id` over kind and recipient                            |
| A6  | peer that observed a request            | forge a response for its id                       | D7 refuses a response that does not commit to the request; **not a proven boundary** |
| A7  | Sybil key minter                        | mint keys to bypass a rate limit                  | **not defended** — see §What this document does not deliver                          |

## Implicit Assumptions Audit

| Assumption                                    | Where Relied Upon | Blast Radius if False                                   | Mitigation / Status                                                                                                    |
| --------------------------------------------- | ----------------- | ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| The router serves announce kinds              | §Motivation, D2   | high — clause (iii) would hold and D1 would buy nothing | verified: the handler routes five announce kinds                                                                       |
| A node id can be derived from a signing key   | D4                | high — D4 fails and the identity rules collapse         | verified for the four nodes; **the router must change**                                                                |
| The identity key can be made persistent       | D4a               | high — a restart changes the node's identity            | **unverified** — no persistent-key path exists in the router today                                                     |
| `response_nonce` is used for router responses | D7                | high — D7 has no binding to check                       | verified: used at `crates/octo-protocol/src/node.rs`; **whether the router's own response path uses it is unverified** |

## Performance Targets

No new per-envelope cost beyond the check set the four specialized nodes already
pay. A discovery frame costs one Ed25519 verification plus the replay cache
reservation.

## Test Vectors

| ID        | Vector                                                                                             |
| --------- | -------------------------------------------------------------------------------------------------- |
| TV-0981-1 | a `Broadcast` envelope of each of the eleven D2 kinds is admitted                                  |
| TV-0981-2 | a `Broadcast` envelope of a kind outside D2 is refused `InvalidRecipient`                          |
| TV-0981-3 | a D2 kind with an empty authorization vector is refused `AuthorizationFailed`                      |
| TV-0981-4 | a D2 kind with only a `Capability` is refused `AuthorizationFailed`                                |
| TV-0981-5 | a payload asserting a `node_id` not derived from the signing key is refused `SenderSignerMismatch` |
| TV-0981-6 | a `known_peers` entry does not enter the peer cache as `Verified`                                  |
| TV-0981-7 | a withdraw naming another node is refused `SenderSignerMismatch`                                   |
| TV-0981-8 | a response whose nonce does not commit to the pending request does not complete it                 |
| TV-0981-9 | two gossip emissions in one second produce distinct nonces                                         |

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — the D1 `Broadcast` arm in `check_recipient`, and D3's arm in the authorization rule.
- `crates/quota-router-core/src/node/handler.rs` — D5, D6, D7.
- `crates/quota-router-core/src/node/mod.rs` — D4, D4a: derive `node_id` from a persistent identity key.
- `crates/quota-router-core/src/node/envelope_v2.rs` — the CSPRNG or counter nonce.

## Implementation

Path from RFC to missions, once Accepted:

- **Mission 1 — the served-kind recipient form.** D1, D1a, D1b, with TV-0981-1 and TV-0981-2.
- **Mission 2 — the signature requirement.** D3, with TV-0981-3 and TV-0981-4.
- **Mission 3 — derived node identity.** D4 and D4a, with TV-0981-5.
- **Mission 4 — payload ids are not credentials.** D5 and D6, with TV-0981-6 and TV-0981-7.
- **Mission 5 — the response nonce binding and the nonce precondition.** D7 and the nonce rule, with TV-0981-8 and TV-0981-9.
- **Mission 6 — the router's inbound path behind `admit`.** With Missions 1–5 landed, AC1 of the receive-path mission becomes satisfiable and AC2, AC4, AC5, AC6 and AC7 land with it. That implementation is preserved at `stash@{0}` and was written against a check set that did not yet admit these kinds.

## Impact

**Breaking changes: none on the wire.** No field is added, removed or retyped.
`RecipientRef::Broadcast` already exists and is already produced; D1 makes it
admissible for eleven kinds. D7 uses a binding the substrate already has.

**Breaking changes in the tree: two.** The router's `node_id` becomes derived
from its signing key (D4), and its identity key becomes persistent (D4a). Both
are construction changes, and the tree is pre-production, so there is no
compatibility window and no dual-write period.

**Behaviour change.** A router that puts its inbound path behind `admit` refuses
every frame it accepts today that does not carry a valid signature authorization
— that is D3 doing its work.

## Promotion Path

RFC-0875 and RFC-0876 are **already Accepted** (v1.5, 2026-11-19), so there is no
pending cycle to join and BLUEPRINT's 2-cycle atomic-promotion rule does not
apply to this document. Promotion of RFC-0981 requires:

1. An independent adversarial review of this document, which is in progress and
   whose round-1 result is recorded below.
2. Re-verification that D1 does not contradict RFC-0876 Rule G5.20's in-force
   text, and that D3's displacement of FW-0875-6 is scoped to the D2 set.
3. Acceptance by the RFC-0875 / RFC-0876 maintainer board, which owns both
   amended rules.

## Future Work

- **FW-0981-1** — whether the router's own response path builds its envelopes
  with `response_nonce`; D7's precondition.
- **FW-0981-2** — a persistent identity key for the router (D4a), and whether
  RFC-0979's operational key derivation supplies it.
- **FW-0981-3** — what the transport exposes to a non-addressed peer, which
  decides whether D7 is a boundary or a raised bar.

## Related RFCs

- RFC-0870
- RFC-0871
- RFC-0872
- RFC-0875
- RFC-0876

## References

- `docs/reviews/rfc-0875-adversarial-review-r1.md` — R1-4, the removal of the
  `Relay` policy and the condition for re-opening broadcast admission.
- `docs/reviews/rfc-0875-adversarial-review-r2.md` — R2-11 (the quota router as a
  fifth receiver) and **R2-14** (the strength of the evidence for R1-4's closure).
- `missions/open/the-quota-router-receive-path-authenticates-nothing.md` — the
  proof this document answers.

## Round-1 Findings and Disposition

Three independent lenses returned FAIL. Every CRITICAL and HIGH finding is
disposed of here.

| Finding                                                                          | Severity | Disposition                                                                                                                                                                                                                |
| -------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Kind set omits kinds the router serves, making response verification unreachable | CRITICAL | **Fixed** — D2 is the router's whole dispatch table, eleven kinds.                                                                                                                                                         |
| D4 unimplementable: signer key discarded, node id in opaque payload, no store    | CRITICAL | **Withdrawn** — replaced by D4's derivation, which needs no store.                                                                                                                                                         |
| Mission claims AC2/AC4 unreachable because response/reject stay Broadcast        | CRITICAL | **Fixed** — both kinds are in D2.                                                                                                                                                                                          |
| §Impact contradicts D5 on the wire                                               | CRITICAL | **Fixed** — D5's field is withdrawn, so §Impact's "no field added" is now true.                                                                                                                                            |
| Wrong amendment target: the in-force rule is RFC-0876 G5.20                      | HIGH     | **Fixed** — §Dependencies names G5.20 and G5.10 as amended.                                                                                                                                                                |
| D3 amends G5.10, which rejects failing closed on authorization kinds             | HIGH     | **Fixed** — D3 declares the amendment and scopes the displacement of FW-0875-6 to D2.                                                                                                                                      |
| RFC-0875's own clause (iii) argument not engaged                                 | HIGH     | **Fixed** — §Motivation quotes it and answers it; FW-0875-3 named as closed.                                                                                                                                               |
| Overclaims authentication; the AC4 unlock claim is false                         | HIGH     | **Fixed** — the claim is withdrawn; §Motivation states the limit.                                                                                                                                                          |
| Withdraw is a peer-eviction primitive                                            | HIGH     | **Fixed** — D6.                                                                                                                                                                                                            |
| Gossip `known_peers` injects `Verified` peers                                    | HIGH     | **Fixed** — D5.                                                                                                                                                                                                            |
| Binding records a claim and does not prevent rebinding                           | HIGH     | **Fixed** — D4's derivation removes the race entirely.                                                                                                                                                                     |
| Identity key is per-process random, so a stored binding refuses a restart        | HIGH     | **Fixed** — D4a requires persistence; recorded as unverified in the audit.                                                                                                                                                 |
| Origin field is attacker-echoable and should compare the responder               | HIGH     | **Withdrawn** — D7 uses the existing `response_nonce`, which binds the responder and the request.                                                                                                                          |
| Missing BLUEPRINT-required sections                                              | HIGH     | **Fixed** — Authors, Maintainers, Dependencies, Design Goals, Roles, Lifecycle, Security, Adversary Analysis, Implicit Assumptions Audit, Performance, Test Vectors, Alternatives, Key Files, Future Work, Promotion Path. |
| Atomic-promotion rule misapplied to an already-Accepted pair                     | HIGH     | **Fixed** — §Promotion Path states the rule does not apply and gives its own conditions.                                                                                                                                   |
| Citations: R2-13 should be R2-14; R-5/R-13 do not exist                          | MEDIUM   | **Fixed** — corrected to R2-14; the phantom ids are dropped.                                                                                                                                                               |
| Served kinds must be configured or D1 admits nothing                             | MEDIUM   | **Fixed** — D1a.                                                                                                                                                                                                           |
| D1 silent on G5.12's unset node id                                               | MEDIUM   | **Fixed** — D1b.                                                                                                                                                                                                           |
| D3's scope over `Direct`-addressed set kinds undefined                           | MEDIUM   | **Fixed** — D3 applies to the kinds regardless of recipient form.                                                                                                                                                          |
| Nonce granularity: gossip `monotonic_now()` is one second                        | MEDIUM   | **Fixed** — a CSPRNG or counter nonce is a precondition in §Lifecycle.                                                                                                                                                     |
| D7 ordering: `release_relay_forward` runs before `complete`                      | MEDIUM   | **Open** — recorded for round 2; the slot is freed before the comparison.                                                                                                                                                  |
| `response_nonce` is never mentioned; the field is unjustified                    | MEDIUM   | **Fixed** — D7 is built on it.                                                                                                                                                                                             |
| No error variants or test vectors                                                | LOW      | **Fixed** — §Lifecycle and §Test Vectors.                                                                                                                                                                                  |
| Refused-kind list understated in §Impact                                         | LOW      | **Fixed** — D2 enumerates the set.                                                                                                                                                                                         |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| v0.1    | 2026-12-10 | Initial draft: discovery recipient form (D1), closed kind set (D2), discovery authorization rule (D3), key binding (D4).                                                                                                                                                                                                                                                                                           |
| v0.2    | 2026-12-10 | Adds the forward response origin (D5) with the measured reason it is a section here rather than its own RFC.                                                                                                                                                                                                                                                                                                       |
| v0.3    | 2026-12-10 | Round-1 review FAIL on three lenses. D2 widened to the router's eleven served kinds; D4 replaced by derivation plus persistence; D5 and the origin field withdrawn in favour of the existing `response_nonce` binding (D7); D5 and D6 added for payload-asserted ids; amendment targets corrected to RFC-0876 G5.20 and RFC-0875 G5.10; the authentication overclaim withdrawn; BLUEPRINT-required sections added. |
