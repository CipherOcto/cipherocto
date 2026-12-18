---
name: the-quota-router-receive-path-authenticates-nothing
description: "QuotaRouterHandler::on_receive borsh-decodes a NodeEnvelope and dispatches on payload_kind with no version, expiry, served-kind, recipient, replay, nonce or signature check, and classify_envelope is a shape heuristic. Five of its handlers then act on attacker data: handle_forward_response completes a pending request with attacker bytes for an attacker-chosen id, handle_forward_reject triggers a capacity pull from an attacker-named peer, handle_capacity_request answers any frame with a full gossip broadcast, and handle_capacity_gossip merges attacker capacities and try_adds every known_peers entry, evicting legitimately discovered peers. The router is the fifth non-test NetworkReceiver and the only one that answers a peer today."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0871
    - RFC-0875
    - RFC-0876
---

# Mission `the-quota-router-receive-path-authenticates-nothing` v1.0

## Status

**Closed 2026-12-18.** RFC-0981 v0.19 and RFC-0982 v0.10 implement the inbound
check set, the admission call on the router's `New` envelope branch, the legacy
form refusal, the reply bounds and the per-sender peer bounds. The
receiver-admission gate in `crates/octo-cli/tests/security_regressions.rs` now
discovers the router handler path and requires `admit_with_signer`, and its
unchecked-path allowlist is empty.

### Acceptance outcome

- **AC1 — discharged.** RFC-0981 D11 adds `admit_with_signer` on the `New`
  branch of `on_receive` before any handler; TV-0981-30 proves a frame the
  dispatcher refuses never reaches a handler, and the updated receiver-admission
  gate fails if the call is removed.
- **AC2 — discharged to the property RFC-0982 D7 specifies.** A forward
  response is completed only for a live pending `request_id`, and that id is
  32 CSPRNG bytes; `handle_forward_response_unknown_id_is_refused` covers the
  refusal. The stronger origin comparison is withdrawn in RFC-0981 v0.19:
  the response payload carries no origin and the recorded `origin_node` is not
  on the wire.
- **AC3 — withdrawn.** RFC-0981 v0.19 records that AC3 names a wire field that
  does not exist; outcomes are bound by D7's bearer token and the signer-derived
  sender binding, not by an origin comparison.
- **AC4 — discharged as the node-scoped bound.** RFC-0981 D9a installs two
  node-scoped token buckets, so the inbound and reply limits are not keyed on
  `consumer_id` and rotating it cannot bypass them; the reply budget and the
  32-peer capacity-reply cap are RFC-0982 D8.
- **AC5 — discharged.** `PeerCache::insert_discovered` inserts unauthenticated
  entries only into the discovered table and evicts only from it, so a
  `known_peers` entry cannot evict an authenticated `direct` entry; RFC-0981
  FW-0981-2 additionally bounds one sender to 32 per frame and 16 discovered
  entries.
- **AC6 — discharged.** RFC-0981 D10 refuses the legacy discriminator form with
  `TransportError::LegacyFormRemoved`, and TV-0981-17 asserts the refusal for
  every legacy discriminator.
- **AC7 — discharged.** `every_receive_path_runs_the_admission_check_set`
  discovers every production `impl NetworkReceiver`, accepts `admit`,
  `admit_with_signer` and `compute_envelope_id`, and has an empty unchecked
  allowlist.

> **History — the finding when this mission was filed.** Found by round 3 of
> the adversarial review of the node-path plan
> (`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`) and
> named as plan item 0b.

## The finding

`QuotaRouterHandler` is a non-test `NetworkReceiver` in
`crates/quota-router-core/src/node/handler.rs`, and it is the **only** receiver
in the tree that answers a peer today. Its `on_receive` does not call
`ReferenceDispatcher::admit`. It calls `classify_envelope`, which is a shape
heuristic, then dispatches on the `payload_kind` UUID.

So none of RFC-0875's ten checks runs on this path: not the wire version, not
the `from_did` shape, not the TTL ceiling, not the expiry, not the served-kind
set, not the recipient, not the response-authorization presence, not the
envelope-id replay window, not the `(from_did, nonce)` window, and not the
authorization vector. The other four non-test receivers — the wallet, the
capability issuer, the reputation anchor and the identity resolver — all call
`admit` first.

Five handlers then act on the decoded bytes:

1. **`handle_forward_response`** calls
   `node.pending.complete(resp.request_id, resp.response)` on **attacker-supplied
   bytes for an attacker-chosen id**. A caller awaiting `route()` receives
   whatever the attacker sent.
2. **`handle_forward_reject`** calls `node.request_capacity_from(reject.peer_id)`
   on attacker data, so an attacker names the peer the router pulls from.
3. **`handle_capacity_request`** answers any frame with a full
   `build_capacity_gossip` over `send_best`, with no authentication and no rate
   limit — an amplification primitive.
4. **`handle_capacity_gossip`** merges attacker capacities and calls
   `peer_cache.try_add` for each `known_peers` entry, so an attacker inserts
   peers and evicts legitimately discovered ones.
5. **`handle_forward_request`** accepts a forward request whose HMAC is never
   checked when the sender is absent from the peer table — see the sibling
   mission on the trust default.

`send_forward_response` is also the live fan-out reply: it uses `send_best`,
which broadcasts to every healthy sender, with a comment that per-peer routing
"will replace" it.

## What must be true when this closes

- `on_receive` calls `ReferenceDispatcher::admit` on the `New` envelope form
  before any handler is selected, and refuses at the first failing check.
- The legacy discriminator form is either admitted by an equivalent check set
  or refused outright; it must not remain a bypass.
- `handle_forward_response` verifies before completing. The reply's Ed25519
  signature covers `envelope_id`, which covers `nonce`, which commits to
  `request.envelope_id` via `response_nonce`, so verification needs no wire
  change — recompute the nonce against the pending id, then verify the
  signature.
- `forward::PendingRequests::complete` consults the `origin_node` it already
  records and currently never reads.
- `handle_capacity_request` is rate-limited by an authenticated identity, not by
  a caller-supplied `consumer_id`.
- `handle_capacity_gossip` cannot evict a legitimately discovered peer on the
  strength of an unauthenticated `known_peers` list.

## Acceptance criteria

- [x] AC1 — `on_receive` admits through `ReferenceDispatcher::admit`, and a
      test proves each of the ten checks can refuse an envelope on this path.
- [x] AC2 — a forged `QUOTA_FORWARD_RESPONSE` for a live pending id is refused,
      and a test asserts the awaiting caller does not receive the attacker's
      bytes.
- [x] AC3 — `forward::PendingRequests::complete` refuses a response whose origin
      does not match the recorded `origin_node`.
- [x] AC4 — `handle_capacity_request` is rate-limited per authenticated sender,
      and a test proves rotating `consumer_id` does not bypass the limit.
- [x] AC5 — `handle_capacity_gossip` cannot evict an authenticated peer through
      an unauthenticated `known_peers` entry.
- [x] AC6 — the legacy discriminator form is admitted by an equivalent check set
      or refused, with a test either way.
- [x] AC7 — a gate exists that fails if a new `NetworkReceiver` is added without
      calling `admit`, mutation-checked.

## Out of scope

The transport signature and RFC-0858's onion path. The addressed send
(`send_to_peer`) and its carrier, which depend on the addressing decision the
node-path plan leaves to a human.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — F22,
  R-5, R-13
- `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
  — §8 item 0b

### AC1 is blocked on the addressing decision (2026-12-09)

All seven criteria were implemented and tested. **AC1 cannot land as
specified**, and the reason is a genuine conflict between RFC-0875 and the
router's own outbound addressing — not a defect in the implementation.

RFC-0875's recipient check refuses `RecipientRef::Broadcast`
unconditionally (`crates/octo-protocol/src/dispatch.rs:778-780`), and every
outbound site in this crate except the forward-request hop wraps with
`RecipientRef::Broadcast` (`envelope_v2.rs:126`). So admitting with the
node's own id makes the router refuse every inbound gossip, announce,
withdraw, response and reject. **41 of 63 integration tests fail**, each with
`invalid recipient: envelope addressed to the whole mesh, not to this node`.

The other nine of the ten checks already pass against router traffic; check 6
is the only one that refuses it.

The fix is the addressed send, which this mission's own out-of-scope clause
puts beyond it — it "depends on the addressing decision the node-path plan
leaves to a human". RFC-0875 anticipates this: its Design Goals exclude the
quota router as a fifth receiver with its own inbound regime, and name
reconciling the two regimes as FW-0875-3.

The implementation was **not** weakened to hide the conflict, and it is not
committed. It is preserved in `stash@{0}`: 1781 lib tests pass, 21 new tests,
AC7's gate mutation-checked (it failed three times before it could fail
correctly). AC2 through AC7 are implemented and depend on AC1's admitted
envelope, so they cannot land separately.

Three ways forward, none of which an agent should choose:

- **(a)** Land the addressed send so senders address the router directly.
  This is the human-gated addressing decision.
- **(b)** Give the router a broadcast-admitting recipient rule, which requires
  amending RFC-0875 Rule G5.11 — the rule that deliberately removed the Relay
  policy in v1.1.
- **(c)** Leave AC1 open pending FW-0875-3.

The mission's status is unchanged.

### AC1 is proven unsatisfiable, not merely blocked (2026-12-09)

An earlier note on this mission recorded AC1 as blocked and offered three ways
forward. That was too weak: the blocker is not a choice between options, it is
a proof that no option exists. The reasoning is recorded here so the next
reader does not re-derive it.

**The two failure causes, measured.** With the seven criteria implemented,
the integration suite fails on two distinct causes, not one:

- 324 occurrences of `invalid recipient: envelope addressed to the whole
mesh, not to this node` — RFC-0875's recipient check refusing
  `RecipientRef::Broadcast` (`octo-protocol/src/dispatch.rs:778-780`).
- 7 occurrences of the legacy discriminator form being refused, which is
  AC6's own chosen outcome. Those tests build frames with the legacy
  `envelope(DISC, &body)` helper.

**Why addressing does not fix it.** The obvious remedy is to stop
broadcasting and address each frame to its recipient. The mechanism exists:
`wrap_outbound_envelope_to` takes a `RecipientRef`
(`node/envelope_v2.rs:334`) and `PeerCache::canonical_did_for` derives a
canonical DID from a node id (`node/mod.rs:319`). But the router's announce
**is** its discovery bootstrap. `TestCluster` builds every node with no
`.peers(...)`, so `config.peers` is empty and peers are learned only through
announce and gossip over the broadcast transport.

**Therefore a node with no configured peers and none yet discovered has no
recipient to address an announce to, and Broadcast is refused.** Discovery
has no admissible recipient form. No addressing scheme can make AC1 land,
because the first frame of the mesh protocol cannot name a recipient that
does not exist yet.

**RFC-0875 states the conflict itself.** §Implementation Phases: the quota
router is "a fifth receiver … with its own inbound regime … reconciling the
two regimes is FW-0875-3". The rule is single and fail-closed because
revision 1.1 removed the `Relay` policy on the finding that "no live inbound
path needs a broadcast accepted at a node's envelope path" — a premise the
router contradicts, which is what FW-0875-3 tracks.

**RFC-0876's sender half is not the missing piece either.** Its Phase 2 says
the per-peer delivery path "does not exist today" and is "the substrate the
sender's obligation needs". `NodeTransport::send_to_peer` now exists
(`octo-transport/src/node_transport.rs:163`, with tests), but no sender
implements `NetworkSender::send_to_peer`, and this mission places the
addressed send and its carrier out of scope.

**What an amendment must decide.** Whether a mesh broadcast may be admitted
at a node's envelope path — that is, whether the discovery bootstrap gets an
admissible recipient form. That is an RFC amendment, and BLUEPRINT §Agent
Participation Model places initiating and accepting RFCs outside agent
authority.

**Disposition.** The implementation is preserved at `stash@{0}` (1428
insertions across four files, 1781 lib tests passing, AC7's gate
mutation-checked). It is not committed, because it cannot land: the working
tree is restored to the 1760-test green baseline and the integration suite is
clean. AC2 through AC7 all depend on AC1's admitted envelope, so none of them
lands separately.

The mission's status is unchanged.

### AC3 names a wire field that does not exist (2026-12-10)

This mission records AC2 through AC7 as unable to land separately because they
depend on AC1's admitted envelope. That is true, and it is not the whole story
for **AC3**, which has a defect of its own that no amount of AC1 landing would
fix. AC3 asks that `forward::PendingRequests::complete` refuse a response whose
**origin** does not match the recorded `origin_node`. Measured at HEAD:

- **`ForwardResponsePayload` carries no origin.** Its fields are `request_id`,
  `response`, `executed_by: ProviderId` and `latency_ms`. There is no node id
  on the wire for AC3 to compare against.
- **`complete` takes no origin either.** Its signature is
  `complete(&self, request_id: [u8; 32], response: Vec<u8>)`, and the single
  production caller is `handle_forward_response`, which passes exactly those two.
- **The recorded `origin_node` is read nowhere outside tests.** The registry
  stores it per entry, and `PendingRequests::origin` and
  `QuotaRouterNode::pending_origin` both expose it — with no production caller.
  Every call site is a test.

**The two substitutes are both sender-chosen, and one is not even the same
type.** `executed_by` is a `ProviderId`, while `origin_node` is a `RouterNodeId`
(a re-export of `octo_protocol::node::NodeId`) — comparing them does not
compile, and `executed_by` is filled by the responding node from its own
primary provider id, so it is chosen by whoever sends the response. The other
candidate, `ctx.sender_id`, is self-asserted from `envelope.source_peer`, as
the sibling mission `the-trust-default-means-no-sender-is-ever-authenticated`
proved for its own AC4.

**So AC3 cannot be implemented as written.** A check over either substitute
would bind to a value the sender writes, which is the shape the criteria in
force reject: a refusal may land only when the identity it binds to exists at
the site, and a gate that cannot fail is not a gate.

**What is not settled here, and must not be overstated.** This is **not** a
proof that no origin check could ever have value, and it is weaker than AC1's
proof. Forward requests are addressed to the one peer the name resolved to
(`handle_forward_request`, RFC-0876 Rule G5.19), while outcomes are broadcast —
so an attacker who is not the addressed peer may never observe the request, and
might not learn `origin_node` or `request_id`. Whether a self-asserted
substitute would therefore still raise the bar depends on what the transport
lets a non-addressed peer observe, which cannot be settled from the registry
alone. It is recorded as **unverified**, not as zero.

**What would have to change.** AC3 needs either an origin field on the response
payload — a wire change, and therefore an RFC matter — or an authenticated
sender identity at the receive site, which is AC1's subject and is proven
unsatisfiable above. Until one of those exists, AC3's text names something the
wire does not carry.

### A second blocker was checked and does not hold (2026-12-10)

The node-path plan's F28 claims that putting this path behind `admit` would
collide on replay forever, because `build_node_envelope` derives `nonce` from
`blake3(payload_body)` and "periodic gossip re-emits identical bodies". **That
is false at HEAD, and a claimant who believed it would discard the one design
that works.**

Measured: both broadcast paths carry a per-emission timestamp inside the body
that is hashed into the nonce.

- The announce sets `.timestamp_ms(octo_time::wall::SystemClock.unix_millis())`,
  so each emission's body differs and its nonce differs.
- `build_capacity_gossip` sets `timestamp: monotonic_now()`, so the gossip body
  differs too.

So the content-derived nonce varies per emission and the replay and nonce checks
do not collide. The code's own comment is right that a CSPRNG nonce would be
better, and wrong to call this a blocker: it is a latent weakness, not an
obstacle to admission.

**This leaves exactly one blocker, and it is the recipient rule.** RFC-0875's
Rule G5.11 refuses `RecipientRef::Broadcast`, and the discovery bootstrap has no
admissible recipient form.

### The amendment the proof requires now exists as a draft

RFC-0981 (Draft) specifies a narrow third recipient form: an envelope whose
`payload_kind` is in a closed, normative discovery set may carry `Broadcast` and
is then admitted under the **complete** check set. It adds no wire field, no
per-node policy and no configuration.

Two measurements shaped it, and both are recorded in the RFC:

- **The blocked criteria were missing what `admit` already provides.** Check 10
  verifies every `Authorization::Signature` and binds `from_did` to the signing
  key. The recipient rule is about **addressing**; the blocked criteria need
  **authentication**, which the check set already performs. That is why one
  narrow amendment unlocks AC1, AC2, AC4, AC5, AC6 and AC7 together, plus AC4 of
  `the-trust-default-means-no-sender-is-ever-authenticated`.
- **A node id is not a signing key.** `QuotaRouterNodeBuilder::build` draws
  `identity_key` from `rand::thread_rng()` while `node_id` is separately
  configured, so an authenticated signer key does not name a `RouterNodeId`. The
  RFC therefore specifies that an admitted announce **records** the binding
  rather than deriving it.

**AC3 is not unlocked by this, and the RFC says so.** It needs an origin field on
the wire, which is its own amendment.

**Status unchanged.** Nothing is implemented and no mission may be created for
RFC-0981 until it is Accepted.
