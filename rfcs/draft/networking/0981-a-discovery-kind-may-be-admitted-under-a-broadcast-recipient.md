# RFC-0981 (Networking): The quota router's discovery kinds are admissible under a broadcast recipient

## Status

Draft, v0.4. Not Accepted. Nothing here may be implemented until it is promoted;
per `docs/BLUEPRINT.md` a mission requires an approved RFC.

**Round 1 and round 2 both returned FAIL on three independent lenses.** This
revision fixes every CRITICAL and HIGH finding from both rounds. Three rules are
**withdrawn** rather than repaired, and the kind set is **narrowed** from eleven
to seven — round 2 found that the four non-discovery kinds were justified on
reachability rather than safety, which is the axis RFC-0875 measured when it
removed the `Relay` policy.

**One process blocker is not fixable by this document and is recorded as open:**
BLUEPRINT requires an RFC to name an author, and the mission that motivated this
document records that BLUEPRINT §Agent Participation Model places **initiating**
an RFC outside agent authority. See §Authors.

## Authors

**Not yet named. This is an open blocker.** BLUEPRINT's template requires
`- Author: @username`, and RFC-0875 and RFC-0876 both name `@mmacedoeu`. An
agent may not name a human author on their behalf, and
`missions/open/the-quota-router-receive-path-authenticates-nothing.md` records
that initiating an RFC is outside agent authority. This document was drafted by
an agent from that mission's measured blocker; **a human must adopt it before it
can be promoted.**

## Maintainers

The RFC-0875 / RFC-0876 pair's maintainer board, which RFC-0876 §Dependencies
names, because this document amends rules that pair owns.

## Summary

RFC-0875's recipient rule admits exactly one form — `Direct(the receiver's node
id)` — and RFC-0876's Rule G5.20 adds `Named(the receiver's own canonical DID)`
on a request. Every other form, including `Broadcast`, is refused. The quota
router's announce, gossip and withdraw frames are `Broadcast`-addressed, and its
announce **is** its discovery bootstrap — so a node with no configured peers and
none yet discovered has no recipient it may address its first frame to, and its
inbound path cannot be put behind the check set.

This document specifies that **the router's seven discovery kinds** may carry
`Broadcast` and are then admitted under the **complete** check set, unchanged. It
adds no wire field, no per-node policy and no configuration.

**It does not admit the router's request, response or reject kinds under
`Broadcast`.** Round 2 measured that those four were admitted on an
implementation argument rather than a security one, that `QUOTA_CAPACITY_REQUEST`
turns one small signed frame into a mesh-wide gossip broadcast, and that
`QUOTA_FORWARD_REJECT` completes on a `request_id` no binding covers. Rule D8
requires them to be addressed to a named recipient instead, which RFC-0875's
recipient rule already admits.

## Motivation

### The blocker is addressing, not authentication

Mission `the-quota-router-receive-path-authenticates-nothing` proves its AC1
cannot land: RFC-0875's recipient check refuses `RecipientRef::Broadcast`, the
router's discovery frames wrap with `Broadcast`, and the router's announce **is**
its discovery bootstrap. Addressing cannot fix it, because the first frame of the
mesh protocol cannot name a recipient that does not exist yet.

### RFC-0875's own argument against broadcast admission, and why it does not apply here

RFC-0875 §Alternatives Considered, the `Relay` row, clause (iii), argues that a
broadcast-admitting policy "buys nothing":

> the only Broadcast-addressed envelopes the tree **produces in production** are
> the announce envelopes … no node serves an announce kind in its served-kind
> set … so an announce is refused by check 5 regardless of the recipient rule. A
> policy that admits a broadcast buys nothing and opens the handler to mesh-wide
> traffic. The Broadcast envelopes the tree produces in the quota router's own
> tests are test-only fixtures.

**The premise is false for the quota router, and that is the whole of this
document's justification.** The router _does_ serve announce kinds:
`QuotaRouterHandler` routes `QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
`IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE` and `CAPABILITY_ANNOUNCE` to
`handle_router_announce`. For the four specialized nodes, clause (iii) holds and
admitting a broadcast would buy nothing.

**This document addresses only that clause, and not the second ground.** Clause
(iii) has a second half — "opens the handler to mesh-wide traffic" — which
RFC-0875 states as a **cost**, not a premise. Round 2 found that v0.3 answered it
with a `SHOULD`, which is not an answer. Rule D9 makes the bound a `MUST`.

**This document does not close FW-0875-3.** RFC-0875's FW-0875-3 names three
components: the router's own envelope handling, its TTL and **HMAC** checks, and a
**legacy dual-form classifier**. This document addresses the first, closes the
third (Rule D10), and leaves the HMAC regime untouched. It **partially
addresses** FW-0875-3; claiming closure would be false.

### The review that removed the policy asked for exactly this

RFC-0875 v1.0 carried a per-node policy, `Strict` versus `Relay`. Review finding
R1-4 removed it, on the measured ground that the motivating case did not exist,
and its concrete fix states the condition for re-opening the question:

> Delete `RecipientPolicy::Relay` from this RFC and keep `Strict` as the only
> policy; **if a future protocol genuinely needs broadcast admission, specify it
> then with the concrete inbound path that would carry it.**

The quota router is that concrete inbound path: `QuotaRouterHandler::on_receive`
is a registered `NetworkReceiver`, and `NodeTransport::dispatch` hands it every
inbound payload.

### What an admitted envelope provides, stated at the strength it has

Check 10 verifies every `Authorization::Signature` over
`signature_preimage(envelope_id, from_did, payload)` and binds `from_did` to the
signing key — by `check_key_binding` when a key registry is wired, and otherwise
by refusing `SenderSignerMismatch`.

**This is not authentication of a node, and this document does not claim it is.**
RFC-0875 states plainly that the check set "**does not deliver authentication**".
Without a key registry, check 10 requires only that `from_did` _name_ the signing
key — a keypair any peer can mint. So an admitted envelope yields an
**authenticated signing key that is self-asserted as an identity**. Keying a rate
limit on such a key "would move the bypass, not remove it". **This document
therefore does not claim to unblock the trust-default mission's AC4, and no
section of it does.**

What it does buy is that a frame cannot be _forged in transit_ by a party holding
no key, and that a captured envelope cannot be re-addressed or re-kinded — check
1b recomputes `envelope_id` over the whole envelope minus the id and
authorization, so `payload_kind` and `to_node_id` are committed by the signature.

## Specification

### Rule D1 — the router's discovery kinds may be broadcast-addressed

> **Rule D1.** An inbound envelope whose `payload_kind` is a member of the
> **discovery kind set** (Rule D2) MAY carry `RecipientRef::Broadcast`. Such an
> envelope MUST be admitted under the complete check set of RFC-0875 Rule G5.9,
> with no check relaxed, skipped or reordered. Every other `payload_kind` MUST
> be refused under `Broadcast` with `ProtocolError::InvalidRecipient`.

> **Rule D1a (served kinds, a precondition of D1).** A receiver admitting a Rule
> D1 envelope MUST have a **non-empty** `DispatcherConfig::served_kinds` that
> contains the envelope's kind. An empty list is treated as permissive by the
> dispatcher and would make check 5 vacuous, so D1 does not apply to a receiver
> whose list is empty.

> **Rule D1b (unset node id).** A receiver whose `DispatcherConfig::node_id` is
> unset MUST refuse a Rule D1 envelope with `ProtocolError::InvalidRecipient`,
> exactly as RFC-0875 Rule G5.12 requires for every other inbound envelope.

### Rule D2 — the discovery kind set

> **Rule D2.** The discovery kind set is exactly:
>
> | Kind                | Constant                | Handler                  |
> | ------------------- | ----------------------- | ------------------------ |
> | router announce     | `QUOTA_ROUTER_ANNOUNCE` | `handle_router_announce` |
> | wallet announce     | `WALLET_ANNOUNCE`       | `handle_router_announce` |
> | identity announce   | `IDENTITY_ANNOUNCE`     | `handle_router_announce` |
> | reputation announce | `REPUTATION_ANNOUNCE`   | `handle_router_announce` |
> | capability announce | `CAPABILITY_ANNOUNCE`   | `handle_router_announce` |
> | capacity gossip     | `QUOTA_CAPACITY_GOSSIP` | `handle_capacity_gossip` |
> | router withdraw     | `QUOTA_ROUTER_WITHDRAW` | `handle_router_withdraw` |
>
> The set is **normative and closed**. A deployment MUST NOT extend it by
> configuration; adding a kind is an amendment to this document.

**The normative anchor is the `on_receive` `New`-branch match, and nothing
else.** An implementer MUST NOT anchor on `QUOTA_PAYLOAD_KINDS` or
`is_quota_payload_kind`, which are a **different, narrower** list of seven kinds
that contains **none** of the announce kinds.

**Why the set shrank from eleven to seven.** v0.3 admitted the router's whole
dispatch table. Round 2 found that four of those kinds — `QUOTA_FORWARD_REQUEST`,
`QUOTA_FORWARD_RESPONSE`, `QUOTA_FORWARD_REJECT`, `QUOTA_CAPACITY_REQUEST` — were
admitted on an implementation argument, not a security one, and that admitting
them created three defects: `handle_capacity_request` ignores its payload and
answers with a mesh-wide gossip broadcast, so one small signed frame becomes N
frames each carrying up to 32 `known_peers`; `handle_forward_reject` completes on
a `request_id` derived from `blake3(consumer_id ‖ monotonic_now())` at
one-second granularity, so any self-minted key holder can deny in-flight
forwards; and the response kind has no reachable binding (see §Withdrawn rules).
Rule D8 addresses all three by requiring those kinds to be addressed to a named
recipient, which the recipient rule already admits.

### Rule D3 — a signature authorization is required on the set

> **Rule D3.** An envelope whose `payload_kind` is in the discovery kind set MUST
> carry at least one `Authorization::Signature` that verifies under check 10. An
> envelope whose `authorization` vector is empty, or contains only `Capability`,
> `Proof` or `ThresholdSignature`, MUST be refused with
> `ProtocolError::AuthorizationFailed`.

**D3 amends RFC-0875's Rule G5.10 (the authorization rule), not the recipient
rule.** G5.10 rejects failing closed on unverified authorization **kinds** on the
ground that it "would refuse envelopes the owning specifications have not yet
taught the substrate to verify — a decision that belongs to the specifications
that own those authorization kinds", and tracks it as **FW-0875-6**.

**No discovery kind is specified to carry a `Capability`, a `Proof` or a
`ThresholdSignature`.** Every outbound builder in the router attaches an
`Authorization::Signature`, and no construction site for those kinds was found in
the crate. **D3 therefore displaces FW-0875-6 for the discovery kind set and for
no other kind**; the four specialized nodes keep G5.10's delegation unchanged.

D3 is a delta over check 10, not a new guarantee: the empty vector is already
refused, so only the non-signature arm is new. **D3 applies to the discovery
kinds regardless of recipient form**, so a `Direct`- or `Named`-addressed
announce is subject to it too.

### Rule D4 — a sender-bound node id is checked per kind, at the handler

> **Rule D4.** For each discovery kind, the node id the payload asserts for **the
> sender** MUST equal the node id derived from the envelope's verified signing
> key. A receiver MUST refuse a mismatch with `ProtocolError::SenderSignerMismatch`.
>
> | Kind                | Sender-bound field |
> | ------------------- | ------------------ |
> | announce (all five) | `announce.node_id` |
> | capacity gossip     | `gossip.sender_id` |
> | router withdraw     | `withdraw.node_id` |

> **Rule D4a (the plumbing this requires).** `admit` MUST expose the verified
> signing key to the receiver — a new variant returning it, such as
> `admit_with_signer(&NodeEnvelope) -> Result<VerifiedSigner, ProtocolError>` —
> and `on_receive` MUST pass the `NodeEnvelope`, not only `&envelope.payload`, to
> each handler. **D4 is a handler-level rule and not a check-set rule**, because
> the dispatcher treats `payload` as opaque bytes and cannot decode a node id out
> of it.

> **Rule D4b (persistence).** The signing key MUST be persistent across restarts.
> A node MUST NOT draw a fresh identity key per process.

**Round 2 found D4 as v0.3 wrote it unimplementable, and this is the repair.**
`verify_all` computes `signer_key` as a local and discards it, `admit` returns
`Result<(), ProtocolError>`, and `on_receive` passes only `&envelope.payload` to
every handler — so no verified identity reaches the payload check. v0.3 marked
the round-1 finding "withdrawn" while re-introducing it; **D4a is the mechanism
that was missing.**

**D4 is scoped per kind, and that scoping is load-bearing.** v0.3 applied D4 to
"any envelope whose payload asserts a `node_id`", which would have refused every
relayed forward request: a relay clones `req` — preserving `origin_node` as the
**origin's** id — and re-signs it with **its own** key. `ForwardRequestPayload`
is no longer in the D2 set (Rule D8), so D4 does not reach it; if it is ever
re-added, `origin_node` MUST be explicitly exempted and governed by D5 instead.

**D4b is unverified as satisfiable.** No persistent-key path exists in the router
today: the builder draws `identity_key` from `rand::thread_rng()` inside `build`
and exposes no identity-key parameter. D4b is tracked as FW-0981-2 and gated on
RFC-0979's operational key derivation.

**D4 and RFC-0979.** Under RFC-0979 an envelope may be signed by a rotated
operational key whose public key is not the node id, which `check_key_binding`
explicitly supports. **D4 binds to the node id derived from whichever key signed
the envelope**, and reconciling that with RFC-0979's operational keys is
FW-0981-2, not a decision this document takes.

### Rule D5 — an id learned from a payload is not an authenticated peer

> **Rule D5.** A `RouterNodeId` read from a Rule D1 envelope's payload, other
> than a field Rule D4 binds to the sender, MUST NOT be recorded as an
> authenticated peer. In particular an entry of
> `CapacityGossipPayload::known_peers` MUST NOT enter the peer cache with
> `PeerTrust::Verified`, and no id read from a payload MUST be inserted by a path
> that sets `PeerTrust::Verified`.

`handle_capacity_gossip` `try_add`s **every** `known_peers` entry and `try_add`
sets `PeerTrust::Verified`. D5 forbids that: a list of ids asserted by one frame
is a hint, not a credential.

### Rule D6 — a withdraw may only withdraw its sender

> **Rule D6.** A receiver handling `QUOTA_ROUTER_WITHDRAW` MUST refuse the frame
> unless `withdraw.node_id` equals the node id derived from the envelope's
> verified signing key under Rule D4.

`handle_router_withdraw` removes `withdraw.node_id` from the peer cache, and its
only authentication is a group HMAC every mesh member holds. Without D6,
admitting the kind would give any member a peer-eviction primitive.

### Rule D8 — request, response and reject kinds are addressed, not broadcast

> **Rule D8.** `QUOTA_FORWARD_REQUEST`, `QUOTA_FORWARD_RESPONSE`,
> `QUOTA_FORWARD_REJECT` and `QUOTA_CAPACITY_REQUEST` MUST NOT be admitted under
> `RecipientRef::Broadcast`. A sender MUST address them to a named recipient:
> `RecipientRef::Named` for a request, and `RecipientRef::Direct(the requester's
node id)` for a response or reject.

`build_response_envelope` already addresses `RecipientRef::Direct(requester_node_id)`,
and `PeerCache::canonical_did_for` already derives a canonical DID from a node id,
so the addressing mechanism exists. D8 makes it mandatory for these four kinds and
removes them from the broadcast question entirely.

**D8 is the answer to three round-2 findings at once:** it removes the
capacity-request amplification primitive, it removes the unbound
`QUOTA_FORWARD_REJECT` completion, and it removes the response kind whose
binding v0.3 could not implement.

### Rule D9 — discovery-frame bounds are normative

> **Rule D9.** A receiver MUST bound the rate of admitted discovery frames **per
> sender key**, and MUST bound discovery-kind reservations in the replay cache
> **separately from** the general seen-id set. Both bounds MUST be enforced before
> check 8.

RFC-0875 states the cost of broadcast admission — "opens the handler to
mesh-wide traffic" — as a ground for removing `Relay`, not as a footnote. v0.3
answered it with a `SHOULD`, which round 2 correctly rejected. `MAX_SEEN_ENVELOPE_IDS`
is 65 536 with oldest-first eviction, and the dispatcher's own comment records
that an evicted id can be replayed; D1 makes broadcast frames reach check 8 for
the first time, so that eviction becomes attacker-reachable at one Ed25519
verification per frame.

### Rule D10 — the legacy discriminator form is refused

> **Rule D10.** A receiver MUST NOT dispatch any discovery kind from the legacy
> discriminator form. The legacy branch MUST be removed, or MUST refuse every
> discovery kind, in the same change that enables Rule D1.

`on_receive`'s `EnvelopeForm::Legacy { disc, body }` branch routes discriminators
`0xC3..=0xCB` to the same seven handlers with **no envelope id, no recipient and
no authorization** — and never reaches `admit`. Without D10, D1 and D3 are
bypassable by a one-byte discriminator. This closes the third component of
RFC-0875's FW-0875-3.

## Withdrawn rules

**D7 (the response nonce binding) is withdrawn.** v0.3 specified that a receiver
refuse a `QUOTA_FORWARD_RESPONSE` whose nonce is not
`response_nonce(responder_node_id, request_envelope_id, response_payload_kind, response_payload)`.
Round 2 measured that its precondition is **false**: the router's response path
uses `wrap_outbound_envelope`, whose nonce is `blake3(payload_body)`, and
`response_nonce` has exactly one non-test call site in the tree — in
`build_response_envelope`, which the router never calls. A responder also has no
`request_envelope_id`: handlers never see `envelope.envelope_id` and
`PendingEntry` stores only `tx`, `origin_node` and `registered_at`. **Enforcing
D7 would have refused every legitimate response and killed the forward path.**

**AC3 of the receive-path mission is therefore NOT answered by this document.**
D8 moves the response kind out of the broadcast set, which is a different and
smaller thing. A response binding needs the plumbing D7 lacked, and is recorded
as FW-0981-1.

**v0.3's D4 receiver check is withdrawn** and replaced by D4 plus D4a above.

## Rationale

### Why a kind-scoped rule rather than a node-scoped policy

RFC-0875 v1.1 removed the policy because "the recipient rule is single and
fail-closed, so there is nothing to configure". A per-node policy makes the rule
configurable, which is what R1-4 measured as a hole. D2 keeps the rule single:
the admissible set is normative, closed, and derived from the router's own
discovery handlers rather than from operator configuration. The discriminator is
`payload_kind`, which is committed by the same signature that authenticates the
sender.

### Why not address the discovery bootstrap instead

The mechanism exists — `wrap_outbound_envelope_to` takes a `RecipientRef` and
`PeerCache::canonical_did_for` derives a canonical DID from a node id. It cannot
work for the bootstrap, and the reason is structural: the router's announce **is**
how peers are learned, so a node with no configured peers has no recipient to
name. D8 applies that mechanism to the four kinds that _can_ use it.

### Alternatives Considered

| Approach                                                      | Pros                                                                  | Cons                                                                                                                        |
| ------------------------------------------------------------- | --------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| **Kind-scoped broadcast for discovery kinds (this document)** | Answers R1-4's stated condition; the rule stays single; no wire field | Widens what a broadcast reaches; requires D9 bounds and D10                                                                 |
| Re-introduce `Relay`                                          | Nothing new to specify                                                | Admits **every** broadcast at a node's handler; re-opens the hole R1-4 measured and removed                                 |
| Address everything, including discovery                       | No recipient amendment at all                                         | **Impossible** — the discovery bootstrap has no recipient to name                                                           |
| Admit all eleven dispatched kinds (v0.3)                      | No per-kind argument needed                                           | Admits four kinds on reachability grounds; creates the capacity-request amplification and the unbound reject                |
| A stored `(from_did → key, node_id)` binding                  | Would not need derivation                                             | Unimplementable — no signer key reaches the handler, no store, no conflict policy; self-defeating against a per-process key |
| An `origin_node` field on `ForwardResponsePayload`            | Would give AC3 a field to compare                                     | `response_nonce` already binds responder and request; the field made §Impact false                                          |
| Leave the router outside the check set                        | No change                                                             | The status quo, and the defect the mission was filed for                                                                    |

## Roles and Authorities

No authority is granted or revoked. D4 and D4b change how a node **derives** its
own id; D5 and D6 constrain what a node may record or remove on another's
assertion; D9 bounds what a node will spend on a sender's behalf.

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
  Rule G5.11 and itself refuses `Broadcast`. D1 amends G5.20's in-force form, and
  RFC-0875's G5.11 as the rule G5.20 restates. **G5.20's sentence "The rule has
  no policy dimension" is qualified**: D1 introduces a kind-scoped exception,
  which is not a policy dimension because the set is normative and closed.
- **RFC-0875 Rule G5.10** — the authorization rule. D3 displaces FW-0875-6 for the
  discovery kind set.

**Partially addresses.** RFC-0875 **FW-0875-3**. This document addresses the
router's envelope handling and closes the legacy dual-form classifier (D10). It
does **not** address the router's TTL and HMAC regime, so FW-0875-3 is **not
discharged**.

## Design Goals

| ID  | Goal                                                                                    | Metric                                                   |
| --- | --------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| G1  | the router's discovery path can run the check set                                       | every discovery kind the router dispatches is admissible |
| G2  | no check is relaxed to achieve G1                                                       | the ordered check set is unchanged                       |
| G3  | the rule stays single and fail-closed                                                   | no per-node policy, no configuration surface             |
| G4  | an id asserted in a payload never becomes an authenticated peer without a key behind it | D4, D5, D6                                               |
| G5  | no unsigned path reaches a discovery handler                                            | D10                                                      |
| G6  | the cost RFC-0875 measured is bounded normatively, not by convention                    | D9                                                       |

## RFC-0008 Execution Class Mapping

| Operation                          | Execution class | Notes                                                       |
| ---------------------------------- | --------------- | ----------------------------------------------------------- |
| `check_recipient` D1 arm           | deterministic   | a pure predicate over `payload_kind` and the recipient form |
| D3's authorization arm             | deterministic   | a pure predicate over the authorization vector              |
| D4's per-kind sender-id comparison | deterministic   | a pure comparison; requires D4a's signer key                |
| D5/D6 peer-cache refusals          | deterministic   | a pure predicate over the payload                           |
| D9's per-sender rate bound         | stateful        | reads and updates per-sender counters and the replay cache  |
| D10's legacy refusal               | deterministic   | a pure predicate over the envelope form                     |

## Lifecycle, Determinism and Error Handling

**Determinism.** Admission is a pure function of the envelope, the receiver's
configuration and the replay cache, except for D9's bounds, which are stateful by
necessity and are the only non-deterministic element this document introduces.

**Nonce granularity.** `CapacityGossipPayload::timestamp` is `monotonic_now()`,
which is `elapsed().as_secs()` — **one-second granularity, process-relative** —
and the router's envelope nonce is `blake3(payload_body)`. Two emissions inside
one second with unchanged state produce byte-identical bodies and identical
nonces, and the second is refused as `NonceReuse`. **A receiver implementing D1
MUST derive the envelope nonce for every discovery kind from a CSPRNG or a
per-emission counter, not from the payload hash.** This is a precondition of D1,
not a follow-on.

**Error variants.** `InvalidRecipient` (D1, D1b, D8, D10), `AuthorizationFailed`
(D3), `SenderSignerMismatch` (D4, D6), `NonceReuse` (the nonce rule). No new
variant is required.

## Security Considerations

**Amplification.** The recipient check runs at check 6, **before** replay
reservation and check 10, so an attacker-authored envelope freely selects the
discovery branch and a broadcast frame costs every node a cache lock and an
Ed25519 verification instead of a free check-6 refusal. D9 bounds this
normatively.

**Replay cache.** `MAX_SEEN_ENVELOPE_IDS` is 65 536 with oldest-first eviction,
and the dispatcher's own comment records that an evicted id can be replayed. D1
makes broadcast frames reach check 8 for the first time. D9 requires a separate
discovery-kind reservation bound.

**Sybil eviction is not defended.** A key minter cannot impersonate a node (D4)
but **can** flush legitimate announce-derived peers: `make_room_for_announce`
evicts the oldest announce-derived entry to admit a new one, and
`add_direct`/`add_announced` set `PeerTrust::Verified`. Bounding announce-derived
insertions per sender is recorded as FW-0981-4; **this document does not close
it.**

**What this document does not deliver.** It does not deliver authentication of a
node. See §Motivation.

## Adversary Analysis

| #   | Adversary                               | Attack                                             | Defense                                                                        |
| --- | --------------------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------------ |
| A1  | any mesh member with the group HMAC key | withdraw an arbitrary peer                         | D6 — a withdraw may only withdraw its own sender                               |
| A2  | any mesh member                         | inject ids via `known_peers` to become `Verified`  | D5 — payload ids are not credentials                                           |
| A3  | holder of any Ed25519 key               | assert a victim's `node_id`                        | D4 — the sender-bound id must match the signing key                            |
| A4  | injector with no key                    | forge a discovery frame                            | D3 — a signature authorization is required; check 1b binds kind and recipient  |
| A5  | captor of a signed envelope             | re-address or re-kind it into the discovery set    | check 1b recomputes `envelope_id` over kind and recipient                      |
| A6  | sender of a one-byte legacy frame       | reach a discovery handler with no authorization    | D10 — the legacy form is refused for every discovery kind                      |
| A7  | Sybil key minter                        | mint keys to bypass a rate limit                   | **not defended** — see §Security Considerations                                |
| A8  | Sybil key minter                        | evict announce-derived peers by flooding announces | **not defended** — FW-0981-4                                                   |
| A9  | flooder                                 | exhaust the seen-id set or the receiver's CPU      | D9 — per-sender and per-kind bounds, enforced before check 8                   |
| A10 | self-minted key holder                  | deny in-flight forwards with a forged reject       | D8 — rejects are not broadcast-admitted and must be addressed to the requester |

## Implicit Assumptions Audit

| Assumption                                              | Where Relied Upon | Blast Radius if False                                   | Mitigation / Status                                                                                                 |
| ------------------------------------------------------- | ----------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| The router serves announce kinds                        | §Motivation, D2   | high — clause (iii) would hold and D1 would buy nothing | verified: the handler routes five announce kinds                                                                    |
| The router has a `DispatcherConfig` at all              | D1a               | high — D1a is unenforceable                             | **verified absent** — `quota-router-core` has no `DispatcherConfig` or `served_kinds`; D1a is a construction change |
| A verified signer key can reach a handler               | D4, D4a           | high — D4 is unimplementable                            | **absent today** — D4a specifies the change                                                                         |
| The signing key can be made persistent                  | D4b               | high — a restart changes the node's identity            | **unverified** — no persistent-key path exists; FW-0981-2                                                           |
| No discovery kind legitimately carries Capability/Proof | D3                | high — D3 would refuse a legitimate path                | verified: every outbound builder attaches a Signature; no construction site found                                   |
| The four addressed kinds can be re-addressed            | D8                | high — D8 has no mechanism                              | verified: `build_response_envelope` addresses `Direct`; `canonical_did_for` exists                                  |

## Performance Targets

No new per-envelope cost beyond the check set the four specialized nodes already
pay. A discovery frame costs one Ed25519 verification plus the replay reservation,
bounded by D9.

## Test Vectors

| ID         | Vector                                                                                                             |
| ---------- | ------------------------------------------------------------------------------------------------------------------ |
| TV-0981-1  | a `Broadcast` envelope of each of the seven D2 kinds is admitted                                                   |
| TV-0981-2  | a `Broadcast` envelope of a kind outside D2 is refused `InvalidRecipient`                                          |
| TV-0981-3  | a D2 kind with an empty authorization vector is refused `AuthorizationFailed`                                      |
| TV-0981-4  | a D2 kind with only a `Capability` is refused `AuthorizationFailed`                                                |
| TV-0981-5  | a `Direct`-addressed announce with only a `Capability` is refused `AuthorizationFailed` (D3 is recipient-agnostic) |
| TV-0981-6  | an announce whose `node_id` is not derived from the signing key is refused `SenderSignerMismatch`                  |
| TV-0981-7  | a gossip whose `sender_id` is not derived from the signing key is refused `SenderSignerMismatch`                   |
| TV-0981-8  | a `known_peers` entry does not enter the peer cache as `Verified`                                                  |
| TV-0981-9  | a withdraw naming another node is refused `SenderSignerMismatch`                                                   |
| TV-0981-10 | a receiver with an empty `served_kinds` does not admit a D1 envelope                                               |
| TV-0981-11 | a receiver with an unset `node_id` refuses a D1 envelope `InvalidRecipient`                                        |
| TV-0981-12 | a node that restarts presents the same derived node id (D4b)                                                       |
| TV-0981-13 | a legacy-discriminator frame of a discovery kind is refused                                                        |
| TV-0981-14 | a `Broadcast` `QUOTA_FORWARD_REJECT` is refused `InvalidRecipient` (D8)                                            |
| TV-0981-15 | two gossip emissions in one second produce distinct nonces                                                         |
| TV-0981-16 | a flood of discovery frames from one sender is bounded before check 8 (D9)                                         |

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — the D1 `Broadcast` arm in `check_recipient`, D3's arm in the authorization rule, and D4a's signer-returning `admit` variant.
- `crates/quota-router-core/src/node/handler.rs` — D4 (per-kind), D5, D6, D8, D10, and passing `&NodeEnvelope` to handlers.
- `crates/quota-router-core/src/node/mod.rs` — D4b: a persistent identity key and a derived node id.
- `crates/quota-router-core/src/node/envelope_v2.rs` — the CSPRNG or counter nonce, and the legacy-form classifier for D10.

## Implementation

Path from RFC to missions, once Accepted. **Mission 1 blocks Missions 2, 3 and 6.**

- **Mission 1 — the signer key reaches the handler.** D4a: the signer-returning `admit` variant and passing `&NodeEnvelope` to handlers. No rule lands without it.
- **Mission 2 — the discovery recipient form.** D1, D1a, D1b, with TV-0981-1, -2, -10, -11.
- **Mission 3 — the signature requirement.** D3, with TV-0981-3, -4, -5.
- **Mission 4 — payload ids are not credentials.** D4, D5, D6, with TV-0981-6, -7, -8, -9.
- **Mission 5 — derived node identity.** D4b, with TV-0981-12. **Gated on FW-0981-2.**
- **Mission 6 — the legacy form and the addressed kinds.** D10 and D8, with TV-0981-13, -14.
- **Mission 7 — discovery bounds.** D9 and the nonce precondition, with TV-0981-15, -16.
- **Mission 8 — the router's inbound path behind `admit`.** With Missions 1–7 landed, AC1 of the receive-path mission becomes satisfiable. **AC3, AC4 and AC6 are NOT claimed by this document**; AC2, AC5 and AC7 land only if the missions above leave them reachable.

## Impact

**No field is added, removed or retyped.** `RecipientRef::Broadcast` already
exists and is already produced; D1 makes it admissible for seven kinds.

**Value-level changes on existing fields — a clean break.** D4 imposes a new
invariant on `announce.node_id`, `gossip.sender_id` and `withdraw.node_id`: each
must equal the node id derived from the signing key. D8 changes the recipient
form of four kinds. The nonce precondition changes how the `nonce` field is
derived. **Old-code peers are refused by new-code receivers.** The tree is
pre-production, so there is no compatibility window and no dual-write period.

**Tree changes: five.** The signer-returning `admit` variant and envelope-passing
handlers (D4a); a `DispatcherConfig` for the router (D1a); a persistent identity
key and derived node id (D4b); the legacy branch removed or refused (D10); the
CSPRNG or counter nonce.

**Behaviour change.** A router behind `admit` refuses every frame it accepts today
that does not carry a valid signature authorization, every legacy-discriminator
discovery frame, and every broadcast request, response or reject.

## Compatibility

This document breaks wire **values**, not wire **shapes**. A v0.4 receiver refuses
a pre-v0.4 sender's discovery frames whose asserted node id is not derived from
its signing key, and refuses broadcast request/response/reject frames. Because the
tree is pre-production, the rule is a clean break with no window and no
dual-write period, per `docs/BLUEPRINT.md` §Compatibility.

## Promotion Path

RFC-0875 and RFC-0876 are **already Accepted**, so BLUEPRINT's 2-cycle
atomic-promotion rule does not apply. Promotion of RFC-0981 requires:

1. A human author adopting the document (§Authors) — **currently unmet**.
2. An independent adversarial review reaching no open CRITICAL or HIGH finding —
   in progress; rounds 1 and 2 both returned FAIL.
3. Re-verification that D1 does not contradict RFC-0876 Rule G5.20's in-force
   text, and that D3's displacement of FW-0875-6 is scoped to the D2 set.
4. Acceptance by the RFC-0875 / RFC-0876 maintainer board.

## Future Work

- **FW-0981-1** — a response binding for `QUOTA_FORWARD_RESPONSE`: threading the
  request envelope id into `PendingEntry` and building responses through
  `build_response_envelope`. AC3 depends on it.
- **FW-0981-2** — a persistent identity key for the router (D4b), and its
  reconciliation with RFC-0979's operational keys.
- **FW-0981-3** — what the transport exposes to a non-addressed peer.
- **FW-0981-4** — bounding announce-derived peer-table insertions per sender, the
  Sybil eviction vector.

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

## Round-1 and Round-2 Findings and Disposition

Two rounds, three independent lenses each. Every CRITICAL and HIGH finding is
disposed of here.

### Round 1

| Finding                                                                       | Severity | Disposition in v0.3                                                                     |
| ----------------------------------------------------------------------------- | -------- | --------------------------------------------------------------------------------------- |
| Kind set omits kinds the router serves                                        | CRITICAL | Fixed in v0.3, then **reversed** in v0.4 — see round 2                                  |
| D4 unimplementable: signer key discarded, node id in opaque payload, no store | CRITICAL | Marked "withdrawn" in v0.3 but **re-introduced**; now fixed by D4 + D4a                 |
| Mission AC claims unreachable because response/reject stay Broadcast          | CRITICAL | Fixed, then superseded by D8 in v0.4                                                    |
| §Impact contradicts D5 on the wire                                            | CRITICAL | Fixed — the field is withdrawn                                                          |
| Wrong amendment target: the in-force rule is RFC-0876 G5.20                   | HIGH     | Fixed                                                                                   |
| D3 amends G5.10, which rejects failing closed on authorization kinds          | HIGH     | Fixed                                                                                   |
| RFC-0875's clause (iii) not engaged                                           | HIGH     | Fixed in v0.3; **extended in v0.4** to quote it in full and to answer the second ground |
| Overclaims authentication; the AC4 unlock claim is false                      | HIGH     | Fixed — and v0.4 removes the residual AC4 claim from Mission 8                          |
| Withdraw is a peer-eviction primitive                                         | HIGH     | Fixed — D6                                                                              |
| Gossip `known_peers` injects `Verified` peers                                 | HIGH     | Fixed — D5                                                                              |
| Binding records a claim and does not prevent rebinding                        | HIGH     | Fixed — D4 derives                                                                      |
| Identity key is per-process random                                            | HIGH     | Fixed — D4b, recorded unverified                                                        |
| Origin field attacker-echoable                                                | HIGH     | Withdrawn                                                                               |
| Missing BLUEPRINT-required sections                                           | HIGH     | Fixed — and v0.4 adds the execution-class mapping and §Compatibility                    |
| Atomic-promotion rule misapplied                                              | HIGH     | Fixed                                                                                   |

### Round 2

| Finding                                                                                | Severity | Disposition in v0.4                                                                          |
| -------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------- |
| D4's receiver rule is the withdrawn round-1 CRITICAL — no signer key reaches a handler | CRITICAL | **Fixed** — D4a specifies the signer-returning `admit` variant and envelope-passing handlers |
| D4 as written refuses every relayed forward request                                    | CRITICAL | **Fixed** — D4 is scoped per kind; `origin_node` is out of D2's reach via D8                 |
| D7's precondition is false — the router never calls `response_nonce`                   | CRITICAL | **Withdrawn** — D7 removed; AC3 recorded as not answered                                     |
| The unsigned legacy discriminator form bypasses D1 and D3                              | CRITICAL | **Fixed** — D10                                                                              |
| AC4 claimed in Mission 6 while §Motivation withdraws it                                | CRITICAL | **Fixed** — Mission 8 claims AC1, AC2, AC5, AC7 only                                         |
| D2 admits four non-discovery kinds on reachability grounds                             | HIGH     | **Fixed** — D2 shrinks to seven; D8 requires the other four to be addressed                  |
| `QUOTA_CAPACITY_REQUEST` is an amplification primitive                                 | HIGH     | **Fixed** — removed from D2 by D8                                                            |
| `QUOTA_FORWARD_REJECT` completes on an unbound `request_id`                            | HIGH     | **Fixed** — removed from D2 by D8                                                            |
| `release_relay_forward` runs before any response check                                 | HIGH     | **Moot** — D7 withdrawn; the response kind is no longer broadcast-admitted                   |
| Sybil eviction via `make_room_for_announce`                                            | HIGH     | **Recorded, not fixed** — FW-0981-4; A8 states it is not defended                            |
| RFC-0875's "opens the handler to mesh-wide traffic" answered with a SHOULD             | HIGH     | **Fixed** — D9 makes both bounds a MUST                                                      |
| §Impact "none on the wire" false in substance                                          | HIGH     | **Fixed** — value-level breaks and five tree changes enumerated                              |
| The legacy dual-form branch is unaddressed (FW-0875-3)                                 | HIGH     | **Fixed** — D10; FW-0875-3 downgraded to "partially addresses"                               |
| FW-0875-3 closure claimed without discharging it                                       | HIGH     | **Fixed** — the claim is withdrawn                                                           |
| Missing RFC-0008 execution class mapping and §Compatibility                            | HIGH     | **Fixed**                                                                                    |
| No human author named, against the Agent Participation Model                           | HIGH     | **Not fixable here** — recorded as an open blocker in §Authors                               |
| D1a unenforceable: empty `served_kinds` is permissive                                  | MEDIUM   | **Fixed** — folded into D1 as a precondition                                                 |
| D2's normative anchor ambiguous (`QUOTA_PAYLOAD_KINDS` is narrower)                    | MEDIUM   | **Fixed** — the anchor is named and the wrong list is excluded                               |
| D4/D5 do not enumerate which payload fields are sender-bound                           | MEDIUM   | **Fixed** — D4's table; D5 generalized                                                       |
| D4a has no mechanism and depends on Future Work                                        | MEDIUM   | **Fixed** — Mission 5 is gated on FW-0981-2                                                  |
| Test vectors do not cover every rule                                                   | MEDIUM   | **Fixed** — sixteen vectors                                                                  |
| D3 does not answer G5.10's reason for rejecting the change                             | MEDIUM   | **Fixed** — D3 states no discovery kind is specified to carry those kinds                    |
| D4 conflicts with RFC-0979's operational keys                                          | MEDIUM   | **Fixed** — D4 binds to whichever key signed; reconciliation is FW-0981-2                    |
| Replay-cache eviction newly reachable                                                  | MEDIUM   | **Fixed** — D9                                                                               |
| Date, Alternatives table, amended-sentence precision                                   | LOW      | **Fixed**                                                                                    |
| AC3 silently dropped                                                                   | LOW      | **Fixed** — stated as not answered                                                           |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.1    | 2026-12-10 | Initial draft: discovery recipient form, closed kind set, authorization rule, key binding.                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| v0.2    | 2026-12-10 | Adds the forward response origin.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| v0.3    | 2026-12-10 | Round-1 FAIL. Kind set widened to eleven; binding replaced by derivation; origin field withdrawn for `response_nonce`; payload-id rules added; amendment targets corrected; overclaim withdrawn; BLUEPRINT sections added.                                                                                                                                                                                                                                                                                                                                          |
| v0.4    | 2026-12-10 | Round-2 FAIL. D2 **narrowed to seven discovery kinds**; D8 requires request/response/reject/capacity-request to be addressed rather than broadcast; D7 **withdrawn** (its precondition is false) and AC3 recorded as unanswered; D4 scoped per kind with **D4a**, the signer-key plumbing that was missing; **D10** closes the unsigned legacy bypass; **D9** makes the RFC-0875 cost bound normative; §Impact restated with value-level breaks; execution-class mapping, §Compatibility and the author blocker added; FW-0875-3 downgraded to partially addressed. |
