# RFC-0981 (Networking): The quota router's served kinds are admissible under a broadcast recipient, with bound outcomes

## Status

Draft, v0.9. Not Accepted. Nothing here may be implemented until it is promoted;
per `docs/BLUEPRINT.md` a mission requires an approved RFC.

**Rounds 1 to 7 each returned FAIL on three independent lenses.** This revision
closes or explicitly records every CRITICAL and HIGH finding from all seven; the
round-7 table names the ones it records as open rather than claiming them fixed,
and the three structural defaults it adopts are stated with their rationale so
they can be reversed.

**v0.6's central premise was false, and round 5 measured it.** v0.6 keyed D9,
D9a and one clause of D8 on `ReceiveContext.sender_id`, calling it
receiver-controlled material. It is `envelope.source_peer`, set by
`PlatformAdapterPoller::dispatch_one`, whose own comment records that the
guarantee "is NOT local — it is the `PlatformAdapter` contract".
`canonicalize` verifies the envelope's signature against the envelope's **own**
`source_peer`, so a keygen plus one signature yields a fresh, valid `sender_id`.
That is the property §Motivation already states — keying a limit on a
self-asserted key "would move the bypass, not remove it" — and v0.6 contradicted
its own motivation. **D9 and D9a now key on no sender identity at all**, and
rest on receiver-owned global state.

**v0.6's D7 rested on a carrier that does not exist.** The token argument needs
an addressed send that reaches exactly one peer. `Named` wrapping is real, but
no non-test `NetworkSender` overrides `send_to_peer`, so both emission sites
fail closed today and the only working carrier is a broadcast-domain `send()` —
which D7a forbids. **D7c states that as a precondition and forbids enabling D7
until it holds**, rather than asserting a secrecy property the tree cannot
deliver.

**D8 no longer forbids the broadcast D7 depends on.** v0.6's rule text covered
"a handler that answers a request", which includes the forward outcome — and
`ForwardResponsePayload` has no `known_peers` field, so clause 1 was
unsatisfiable for it. D8 is scoped to `QUOTA_CAPACITY_REQUEST`, matching the
architecture diagram.

**Two BLUEPRINT sections were wrong in v0.6 and are corrected.** The table
titled "BLUEPRINT's eight categories" listed five categories of my own invention
and omitted five real ones, including **Platform trust** — the one that is
load-bearing here, since it is the adapter that asserts `source_peer`. The
5-Question table answered five questions of my own invention instead of
BLUEPRINT's, and so never gave a false-positive rate. Both are now verbatim.

**One process blocker remains and is not fixable here:** BLUEPRINT requires an
RFC to name an author, and the motivating mission records that initiating an RFC
is outside agent authority. See §Authors.

## Authors

**Not yet named. This is an open blocker.** BLUEPRINT's template requires
`- Author: @username`, and RFC-0875 and RFC-0876 both name `@mmacedoeu`. An
agent may not name a human author on their behalf, and
`missions/open/the-quota-router-receive-path-authenticates-nothing.md` records
that initiating an RFC is outside agent authority. This document was drafted by
an agent from that mission's measured blocker; **a human must adopt it before it
can be promoted.**

## Maintainers

**Not yet named.** BLUEPRINT requires `- Maintainer: @username`. The RFC-0875 /
RFC-0876 pair's maintainer board owns both amended rules and is named in
RFC-0876 §Dependencies; a human maintainer must be recorded here before
promotion.

## Summary

RFC-0875's recipient rule admits exactly one form — `Direct(the receiver's node
id)` — and RFC-0876's Rule G5.20 adds `Named(the receiver's own canonical DID)`
on a request. Every other form, including `Broadcast`, is refused. The quota
router is a fifth receiver whose frames are `Broadcast`-addressed, and whose
announce **is** its discovery bootstrap — so a node with no configured peers and
none yet discovered has no recipient it may address its first frame to, and its
inbound path cannot be put behind the check set.

This document specifies that **the router's eleven served kinds** may carry
`Broadcast` and are then admitted under the **complete** check set, unchanged,
with four binding rules that close what admission would otherwise expose: an
outcome may only be completed on an unguessable token (D7, **which holds only
once D7c's carrier precondition does**), a reply must not be an unbounded
amplification (D8, **scoped to the capacity-request reply only**), the admission
cost is bounded by state the receiver owns (D9, **which bounds the discovery
kinds and is exhausted by a flood**), and an id asserted in a payload is not a
credential (D4, D5, D6). **The forward-outcome and forward-reject amplification
is not closed by any rule here**; see §Rule D8.

It adds no wire field. It changes one existing value's derivation
(`request_id`) and one existing value's invariant (`node_id`, under D4b).

## Motivation

### The blocker is addressing, not authentication

Mission `the-quota-router-receive-path-authenticates-nothing` proves its AC1
cannot land: RFC-0875's recipient check refuses `RecipientRef::Broadcast`, the
router's frames wrap with `Broadcast`, and the router's announce **is** its
discovery bootstrap. Addressing cannot fix it, because the first frame of the
mesh protocol cannot name a recipient that does not exist yet.

### RFC-0875's own argument against broadcast admission, and why it does not apply here

RFC-0875 §Alternatives Considered, the `Relay` row, clause (iii), argues that a
broadcast-admitting policy "buys nothing":

> (iii) the only Broadcast-addressed envelopes the tree produces in production
> are the announce envelopes (`crates/octo-protocol/src/node.rs:399-408`,
> `crates/quota-router-core/src/node/envelope_v2.rs`) — no node serves an
> announce kind in its served-kind set … so an announce is refused by check 5
> regardless of the recipient rule. A policy that admits a broadcast buys nothing
> and opens the handler to mesh-wide traffic. The Broadcast envelopes the tree
> produces in the quota router's own tests are test-only fixtures.

**The premise — "no node serves an announce kind" — is false for the quota
router, and that is the whole of this document's justification.**
`QuotaRouterHandler` routes `QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
`IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE` and `CAPABILITY_ANNOUNCE` to
`handle_router_announce`. RFC-0875 already cites the quota router as a
producer of broadcast announces outside `#[cfg(test)]`; what it did not record is
that the router is also a **consumer** of them. For the four specialized nodes
clause (iii) holds.

**The second ground is a cost, and this document answers it normatively.**
"Opens the handler to mesh-wide traffic" is stated as a ground for removing
`Relay`, not a footnote. Rule D9 bounds it.

**FW-0875-3 offers two outcomes and this document takes the first.** RFC-0875's
FW-0875-3 reads "Reconciling that regime with this check set — **or declaring the
two protocols separate**". This document takes the **reconciliation** branch. It
does **not** declare the regimes separate, and it does **not** discharge
FW-0875-3: the router's TTL and HMAC regime is untouched.

### The review that removed the policy asked for exactly this

RFC-0875 carried a per-node policy, `Strict` versus `Relay`, in an earlier
revision. Review finding R1-4 removed it, on the measured ground that the
motivating case did not exist, and its concrete fix states the condition for
re-opening the question:

> Delete `RecipientPolicy::Relay` from this RFC and keep `Strict` as the only
> policy; **if a future protocol genuinely needs broadcast admission, specify it
> then with the concrete inbound path that would carry it.**

The quota router is that concrete inbound path.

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
limit on such a key "would move the bypass, not remove it". **This document does
not claim to unblock the trust-default mission's AC4, and no section of it does.**

What it does buy is that a frame cannot be _forged in transit_ by a party holding
no key, and that a captured envelope cannot be re-addressed or re-kinded — check
1b recomputes `envelope_id` over the whole envelope minus the id and
authorization, so `payload_kind` and `to_node_id` are committed by the signature.

## Specification

### System Architecture

The rules attach to four existing seams. Nothing new is introduced; the diagram
shows where each rule binds.

```mermaid
graph TD
    T[Transport delivers frame] --> OR[on_receive]
    OR --> D9g{D9 global discovery budget<br/>before admit}
    D9g -->|exhausted| REF[Refuse]
    D9g -->|ok| AD[admit — full check set]
    AD -->|Broadcast + D2 kind| D1c{D1c: D4 D5 D6 enabled?}
    D1c -->|no| REF
    D1c -->|yes| D3[D3: exactly one Signature<br/>and no other entry]
    D3 --> H[Handler]
    H --> D4[D4: sender-bound id<br/>equals signer-derived id]
    D4 --> D5[D5: payload id never becomes Verified]
    D5 --> D6[D6: withdraw only its own sender]
    D6 --> ACT{Handler action}
    ACT -->|forward response / reject| D7[D7: request_id is a<br/>CSPRNG bearer token]
    ACT -->|capacity request reply| D8[D8: own bound —<br/>cap and global reply budget]
    ACT -->|announce / gossip| PC[Peer cache]
    LEG[Legacy discriminator frame] -->|D10| REF
```

### Data Structures

**No new wire field is required by D1–D10.** New **receiver-side state** is
required, and an earlier revision's claim that no new struct field is needed was
false — D1a, D1c, D8, D9 and D9a each add one. Both halves are stated here.

Existing structures that carry the rules:

| Structure                | Owner                     | Role under this document                                                                                                                      |
| ------------------------ | ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `NodeEnvelope`           | `octo_protocol`           | carries `payload_kind`, `recipient`, `authorization`, `nonce`, `envelope_id`                                                                  |
| `ReceiveContext`         | `octo-transport`          | carries `source_transport`, `mission_id`, `sender_id: Option<[u8; 32]>` — **none of which is an authenticated sender**; D9 keys on none of it |
| `ForwardRequestPayload`  | `quota-router-core`       | carries `request_id`, which D7 makes a CSPRNG token; `origin_node`, which D4 deliberately exempts                                             |
| `ForwardResponsePayload` | `quota-router-core`       | carries `request_id`, `response`, `executed_by`, `latency_ms` — **no sender node id**, which is why D7 is a token and not an identity         |
| `PendingEntry`           | `quota-router-core`       | `tx`, `origin_node`, `registered_at`; **needs no new field** under D7                                                                         |
| `DispatcherConfig`       | `octo_protocol::dispatch` | `served_kinds` (D1a requires non-empty) and `node_id` (D1b)                                                                                   |

New receiver-side state this document requires:

| State                          | Owner               | Introduced by | Requirement                                                                                                                                                                                                                                                                                                                                                                           |
| ------------------------------ | ------------------- | ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `served_kinds` on the router   | `quota-router-core` | D1a           | the router has no `DispatcherConfig` today; constructing one is a change                                                                                                                                                                                                                                                                                                              |
| `broadcast_admitted_kinds`     | `DispatcherConfig`  | D2            | **a dedicated field distinct from `served_kinds`**, holding D2's closed eleven-kind set. `served_kinds` cannot carry D2: it is a per-receiver `pub Vec` with a public setter, and a kind outside it fails at check 5, so using it would make D2 unrepresentable, reduce D1 to the per-node policy R1-4 removed, and make D3's "and for no other kind" false at every other dispatcher |
| `broadcast_admission_enabled`  | `DispatcherConfig`  | D1c           | an operator assertion the D1 arm requires, default unset; **nothing derives it from D4–D10**, which live in another crate                                                                                                                                                                                                                                                             |
| global outbound reply budget   | `quota-router-core` | D8            | bounded and decremented per reply; D8 owns it                                                                                                                                                                                                                                                                                                                                         |
| global discovery budget        | `quota-router-core` | D9            | charged before the `New`-branch dispatch in `on_receive`                                                                                                                                                                                                                                                                                                                              |
| discovery-kind reservation set | `ValidationCache`   | D9            | a second bounded set beside `seen_envelope_ids`. **The carrier is a `ValidationCache` field populated by a new `ReferenceDispatcher::new` argument** — `ReferenceDispatcher::new(cache, clock, config)` takes the cache separately and `ValidationCache::new()` takes no arguments, so a `DispatcherConfig` field cannot inject a set into it                                         |
| one node-scoped spend bucket   | `quota-router-core` | D9a           | a single bucket, replacing both never-evicted `BTreeMap`s in `ratelimit.rs`; **not** a map                                                                                                                                                                                                                                                                                            |

`DispatcherConfig` currently holds `max_ttl_secs`, `served_kinds` and `node_id`.

### Algorithms

1. **Admission (D1, D1a, D1b, D1c, D3).** In `check_recipient`, a `Broadcast`
   recipient is admissible iff `payload_kind ∈ broadcast_admitted_kinds` (D2's
   closed set, a field distinct from `served_kinds`), `served_kinds` is non-empty
   and contains the kind, `node_id` is set, and `broadcast_admission_enabled` is
   set. **That flag is an operator assertion; nothing in `octo-protocol` can
   evaluate whether D4 through D10 have landed.** In the authorization rule,
   require the vector to be exactly one `Signature` and nothing else. No check
   is relaxed, skipped or reordered.
2. **Sender binding (D4).** For announce, gossip and withdraw kinds, derive
   `node_id_from_signature_did` from the verified signing key and require
   equality with the payload's sender field; refuse `SenderSignerMismatch`
   otherwise. `origin_node` on a forward request is exempt.
3. **Outcome token (D7).** At `route()`, set `request_id` to 32 CSPRNG bytes.
   Emit the request addressed, never `Broadcast` (D7a). Preserve `request_id`
   across relay hops (D7b). On an outcome, complete, reject or release the relay
   slot only when `request_id` matches a live entry.
4. **Reply bound (D8).** In `handle_capacity_request` **only**, before emitting
   the broadcast reply, require a capped `known_peers` list and a remaining
   global outbound reply budget. Otherwise refuse the request. D8 does not
   apply to the forward outcome or the forward reject — those are recorded as
   unbounded in §Rule D8.
5. **Admission bound (D9, D9a).** In `on_receive`, **before the `New`-branch
   dispatch** — not "before `admit`", which does not exist in `quota-router-core`
   until Mission 9 — charge the global discovery budget. **No per-sender budget
   is charged, because no authenticated sender identity exists at this layer**
   (see §Rule D9). Keep discovery-kind replay reservations in a separate bounded
   set on `ValidationCache`. Key the spend bound on **one node-scoped bucket**,
   not a map.

### Lifecycle Requirements

This document adds four stateful actors — the D8 reply budget, the D9 global
discovery budget, the D9 fenced discovery reservation set and the D9a bounded
spend map. BLUEPRINT requires a state machine and a transition table for
stateful actors; an earlier revision gave only the actor table below, and the
state machine is added here.

```mermaid
stateDiagram-v2
    [*] --> Available
    Available --> Charging: frame arrives at on_receive
    Charging --> Available: budget remains
    Charging --> Exhausted: budget reaches zero
    Exhausted --> Available: refill window elapses
    Exhausted --> Refusing: frame arrives
    Refusing --> Exhausted: frame refused before admit
    Available --> Refusing: budget already zero
```

| From      | To        | Trigger                         | Deterministic? | Side Effects                                 | Signing requirement |
| --------- | --------- | ------------------------------- | -------------- | -------------------------------------------- | ------------------- |
| Available | Charging  | a frame reaches `on_receive`    | yes            | the budget is read                           | none — pre-`admit`  |
| Charging  | Available | the budget still has allowance  | yes            | the budget is decremented                    | none                |
| Charging  | Exhausted | the budget reaches zero         | yes            | the next frame is refused **before** `admit` | none                |
| Exhausted | Available | the refill window elapses       | yes            | no frame is admitted during the window       | none                |
| Exhausted | Refusing  | a frame arrives while exhausted | yes            | the frame is refused; no reservation is made | none                |

**Liveness.** A refused frame costs the receiver a budget check and nothing
else; no reservation is made, so a flood cannot grow state while exhausted. The
budget refills on a wall-clock window, so an exhausted receiver recovers without
operator action.

**Recovery.** Every budget this document adds MUST be bounded. An unbounded map
is the memory-exhaustion primitive the bound exists to prevent, and D9a names the
two never-evicted `BTreeMap`s in `ratelimit.rs` as the instances that must go.

| Actor               | State                                                              | Bound / recovery                                                                                     |
| ------------------- | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- |
| `PendingEntry`      | one per in-flight forward, holds a oneshot                         | `route()` cancels on every exit path, including the timeout branch, so no entry outlives its request |
| Relay slot          | one per relayed forward, keyed by `request_id`                     | `try_admit_relay_forward` evicts expired slots; release is reachable only by naming a live token     |
| Replay reservation  | seen-id set, oldest-first eviction at 65 536                       | D9 fences discovery kinds into a separate bounded set so a flood cannot evict a general reservation  |
| D8 reply budget     | global outbound reply allowance                                    | bounded, decremented per reply, refills on a window; D8 owns it                                      |
| D9 discovery budget | global inbound allowance, charged before the `New`-branch dispatch | bounded, refills on a window; shared, so exhaustion denies the inbound path — stated, not hidden     |
| D9a spend bucket    | one node-scoped bucket                                             | replaces both never-evicted `BTreeMap`s; a single bucket needs no eviction policy                    |
| Identity key (D4b)  | persistent across restarts                                         | rotation changes the derived `node_id`, so peer entries naming this node MUST be re-derived          |

**Time bounds.** No rule in this document introduces a new clock read. The
existing one-second granularity of `monotonic_now()` is the reason D7 requires a
CSPRNG token and the reason the sender nonce rule exists; neither is fixed by
raising clock resolution.

### Rule D1 — the router's served kinds may be broadcast-addressed

> **Rule D1.** An inbound envelope whose `payload_kind` is a member of the
> **router served-kind set** (Rule D2) MAY carry `RecipientRef::Broadcast`. Such
> an envelope MUST be admitted under the complete check set of RFC-0875 Rule
> G5.9, with no check relaxed, skipped or reordered. Every other `payload_kind`
> MUST be refused under `Broadcast` — and because check 5 (`serves`) runs
> **before** check 6 (`check_recipient`) and D1a requires `served_kinds` to
> contain the kind, a Broadcast frame of a non-D2 kind is refused
> `ProtocolError::UnknownPayloadKind` at check 5, **not** `InvalidRecipient`.
> D1 forbids reordering the checks, so the earlier claim that the refusal is
> `InvalidRecipient` was unsatisfiable.

> **Rule D1a (served kinds, a precondition of D1).** A receiver admitting a Rule
> D1 envelope MUST have a **non-empty** `DispatcherConfig::served_kinds` that
> contains the envelope's kind. An empty list is treated as permissive by the
> dispatcher and would make check 5 vacuous, so D1 does not apply to a receiver
> whose list is empty.

> **Rule D1b (unset node id).** A receiver whose `DispatcherConfig::node_id` is
> unset MUST refuse a Rule D1 envelope with `ProtocolError::InvalidRecipient`,
> exactly as RFC-0875 Rule G5.12 requires for every other inbound envelope.

> **Rule D1c (the gate on D1).** D1 MUST NOT be enabled on a receiver until D4,
> D5, D6, D7, D8, D9 and D10 are enabled on that receiver, and D4 is itself
> gated on D4b. Without the gate, broadcast admission ships while the announce
> path is still HMAC-only and payload-asserted — `handle_router_announce`
> verifies only the group network key and then calls `add_direct` /
> `add_announced`, which set `PeerTrust::Verified` — while
> `handle_router_withdraw` removes `withdraw.node_id` on a group HMAC alone,
> while the outcome completes on a guessable id, and while the legacy branch is
> still dispatching. That is the round-1 pair of findings re-opened as live
> primitives.
>
> **D1c is an operator assertion, not a derived predicate.** `DispatcherConfig`
> MUST carry a `broadcast_admission_enabled` flag, **defaulting to unset**, that
> the D1 arm requires. The flag gives the gate a representation, but **nothing
> derives it from the presence of D4 through D10** — those rules live in
> `quota-router-core`, and `DispatcherConfig` cannot see them. Setting the flag is
> an operator act that this document cannot verify. Round 6 measured that an
> earlier revision's claim that D1c is "a runtime predicate, not a deployment
> note" is false: it is a deployment note with a runtime representation.

### Rule D2 — the router served-kind set

> **Rule D2.** The router served-kind set is exactly the eleven kinds
> `QuotaRouterHandler`'s `New`-branch dispatches: `QUOTA_FORWARD_REQUEST`,
> `QUOTA_FORWARD_RESPONSE`, `QUOTA_FORWARD_REJECT`, `QUOTA_CAPACITY_GOSSIP`,
> `QUOTA_CAPACITY_REQUEST`, `QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`,
> `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`,
> `QUOTA_ROUTER_WITHDRAW`.
>
> The set is **normative and closed**. A deployment MUST NOT extend it by
> configuration; adding a kind is an amendment to this document.

**The normative anchor is the `on_receive` `New`-branch match, and nothing
else.** An implementer MUST NOT anchor on `QUOTA_PAYLOAD_KINDS` or
`is_quota_payload_kind`, which is a **different, narrower** list of seven kinds
that contains only one of the five announce kinds.

**D2's carrier, stated explicitly because round 6 found it contradictory.** D1's
arm tests `payload_kind ∈ D2`, but D2's set must reach `check_recipient` in
`octo-protocol`, and the two obvious carriers both violate a rule this document
states: hardcoding the eleven kinds in `octo-protocol` is the Layer A/B
dependency on Layer C that D9 forbids, and carrying them in
`DispatcherConfig.served_kinds` is the configuration extension D2 forbids, with
`serves()` treating an empty list as permissive. **The carrier is therefore
`DispatcherConfig.served_kinds`, and D2's "MUST NOT extend it by configuration"
is read as forbidding an operator from adding a kind — not as forbidding the
router from declaring its own set.** The set is constructed by the router from
its dispatch table, is not operator-editable, and an operator MUST NOT be able to
add a kind to it. An implementer MUST NOT satisfy D1 by hardcoding the eleven
kinds in `octo-protocol`.

**What populates the router's `served_kinds`, stated because round 6 measured a
gap.** The router advertises a three-kind `ROUTER_SERVED_PAYLOAD_KINDS`, and its
own comment records that the announce kind is not a served kind but how the
announce travels — yet D2 includes all five announce kinds. The `DispatcherConfig`
the router builds MUST therefore be derived from the `New`-branch dispatch table,
not from `announce.served_payload_kinds`, and the two sets MUST NOT be assumed
equal.

**Why the set is all eleven.** Round 2 narrowed it to seven and required the
other four to be addressed; round 3 measured that requirement as unimplementable
(see §Withdrawn rules). Every kind the router dispatches must be admissible for
its inbound path to run the check set at all, so the set is the dispatch table.
What admission would otherwise expose is closed by D7 and D8 rather than by
removing kinds.

### Rule D3 — a signature authorization is required on the set

> **Rule D3.** An envelope whose `payload_kind` is in the router served-kind set
> MUST carry **exactly one** `Authorization::Signature` that verifies under
> check 10, and MUST carry **no other authorization entry of any kind**. An
> envelope whose `authorization` vector is empty, contains any `Capability`,
> `Proof` or `ThresholdSignature`, or contains more than one `Signature`, MUST be
> refused with `ProtocolError::AuthorizationFailed`.

**D3 amends RFC-0875's Rule G5.10 (the authorization rule), not the recipient
rule.** G5.10 rejects failing closed on unverified authorization **kinds** on the
ground that it "would refuse envelopes the owning specifications have not yet
taught the substrate to verify — a decision that belongs to the specifications
that own those authorization kinds", and tracks it as **FW-0875-6**.

**No served kind is specified to carry a `Capability`, a `Proof` or a
`ThresholdSignature`.** Every outbound builder in the router attaches an
`Authorization::Signature`, and no construction site for those kinds was found in
the crate. **D3 therefore displaces FW-0875-6 for the router served-kind set and
for no other kind**; the four specialized nodes keep G5.10's delegation
unchanged.

**"Exactly one" is load-bearing, and so is "no other entry".** `verify_all`
loops over every authorization and derives a signer key per entry, so "the
verified signing key" is undefined when more than one signature is present. D3
makes it singular, which is what D4 needs. The no-other-entry clause is what
makes D3 fail-closed rather than merely signature-requiring: `Authorization::
Capability(_)` and `Authorization::Proof(_)` are **accepted without
verification** by the dispatcher, so a vector carrying one valid `Signature`
plus a `Capability` would otherwise pass D3 while smuggling an entry that
nothing checks. Round 4 measured that hole; D3 now refuses it.

D3 is a delta over check 10: the empty vector is already refused, so the
non-signature arm and the cardinality arm are new. **D3 applies to the served
kinds regardless of recipient form.**

### Rule D4 — a sender-bound node id is checked per kind, at the handler

> **Rule D4.** For each served kind, the node id the payload asserts for **the
> sender** MUST equal the node id derived from the envelope's verified signing
> key by `node_id_from_signature_did`. A receiver MUST refuse a mismatch with
> `ProtocolError::SenderSignerMismatch`.
>
> | Kind                      | Sender-bound field                       |
> | ------------------------- | ---------------------------------------- |
> | announce (all five)       | `announce.node_id`                       |
> | capacity gossip           | `gossip.sender_id`                       |
> | router withdraw           | `withdraw.node_id`                       |
> | forward request           | none — see below                         |
> | forward response / reject | none — no sender-bound id exists; see D7 |
> | capacity request          | none                                     |

**The `none` rows are deliberate and are not an omission.** `ForwardResponsePayload`
carries `request_id`, `response`, `executed_by` and `latency_ms`; it carries no
node id for the sender, and none can be added without a wire change this
document does not make. D7 therefore does not bind an outcome to a responder
**identity** — it binds it to an unguessable token. Round 4 measured that the
alternative is unimplementable: across a relay hop the origin does not know the
final responder, and outcomes are broadcast, so no responder identity the origin
could record is the one that signs. See §Rule D7.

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
> signing key to the receiver — a variant returning it, such as
> `admit_with_signer(&NodeEnvelope) -> Result<VerifiedSigner, ProtocolError>` —
> and `on_receive` MUST pass the `NodeEnvelope`, not only `&envelope.payload`, to
> each handler. **D4 is a handler-level rule and not a check-set rule**, because
> the dispatcher treats `payload` as opaque bytes.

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
> be re-derived with it. The peer table is otherwise out of scope (§Out-of-scope
> roles); this consequence is in scope because D4b creates it.

**`ForwardRequestPayload.origin_node` is deliberately not sender-bound.** A relay
clones `req` — preserving `origin_node` as the **origin's** id — and re-signs it
with **its own** key. Binding it would refuse every relayed hop. It is governed
by D5 instead.

**D4b is unverified as satisfiable.** No persistent-key path exists in the router:
the builder draws `identity_key` from `rand::thread_rng()` inside `build` and
exposes no identity-key parameter. D4b depends on RFC-0979's operational key
derivation; that dependency is recorded in §Dependencies.

### Rule D5 — an id learned from a payload is not an authenticated peer

> **Rule D5.** A `RouterNodeId` read from a Rule D1 envelope's payload, other
> than a field Rule D4 binds to the sender, MUST NOT be recorded as an
> authenticated peer. No path that consumes a payload-asserted id MUST set
> `PeerTrust::Verified`. **A payload-asserted id MUST NOT be used to address an
> outbound action either** — the prohibition covers use, not only recording.

**The paths that set `Verified` are `add_direct` and `add_announced`, on the
announce path; `try_add` — which `handle_capacity_gossip` uses for
`known_peers` — inserts `PeerTrust::Untrusted`.** An earlier revision of this
document cited `try_add` as setting `Verified`; that was wrong, and the rule is
retargeted at the announce path, which is where a payload-asserted id does
become `Verified` today.

### Rule D6 — a withdraw may only withdraw its sender

> **Rule D6.** A receiver handling `QUOTA_ROUTER_WITHDRAW` MUST refuse the frame
> unless `withdraw.node_id` equals the node id derived from the envelope's
> verified signing key under Rule D4.

`handle_router_withdraw` removes `withdraw.node_id` from the peer cache, and its
only authentication is a group HMAC every mesh member holds.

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
> through `send_best`, and only once the legitimate answer has already been
> produced. A receiver MAY still admit a Broadcast-addressed forward request
> under D1; D7a constrains emission, not admission.
>
> **Rule D7b (hop invariance).** A relay MUST preserve `request_id` unchanged
> and MUST NOT re-derive it. It already does: `relay_forward` clones the request
> and re-wraps it, changing only `ttl` and `hop_count`. **D7's derivation MUST
> therefore binds the originating node only** — read as binding every node, it
> would contradict D7b.
>
> **Rule D7c (the precondition D7 rests on, stated as a precondition).** D7's
> secrecy argument requires that an addressed send reaches **exactly one peer**.
> That is **not established today**: no non-test `NetworkSender` overrides
> `send_to_peer`, whose default returns `Unsupported`, and `NodeTransport` then
> returns `PeerUnbound`, so both emission sites fail closed and the only working
> carrier is a broadcast-domain `send()` — which D7a forbids. **D7 MUST NOT be
> enabled on a node until the addressed carrier exists and confines delivery to
> one peer**, which is the work the node-path plan owns as F29, B1b and B2
> (FW-0981-4). Until then the token is disclosed by the request itself and D7
> buys nothing.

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
Round 4 measured that this lets a peer naming a guessable `request_id` free a
live relay slot and so defeat `max_concurrent_forwards`. Under D7 the `request_id`
comparison **is** the check, so the ordering is no longer a hole: an attacker who
cannot name the token cannot reach the release either. The round-2 disposition
that claimed this was already fixed was false; v0.6 states the reason it is
closed rather than restating the claim.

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
> the reply. **D8 does not delegate its bound to D9** — D9 bounds admitted
> **inbound** frames, and has no outbound dimension. **D8 owns its own budget
> state**, and §Implementation assigns it to the mission that lands D8.

**D8 is scoped to `QUOTA_CAPACITY_REQUEST`, deliberately.** Round 5 measured
that v0.6's rule text — "a handler that answers a request" — also covered the
forward outcome, and that `ForwardResponsePayload` and `ForwardRejectPayload`
have **no `known_peers` field**, so clause 1 was unsatisfiable for them and D8
as written forbade the very outcome broadcast D7's design depends on. The
§System Architecture diagram already scoped D8 to the capacity-request reply;
the rule text now matches it.

**The forward outcome's own amplification is unbounded, and this document does
not claim otherwise.** A Broadcast-admitted `QUOTA_FORWARD_REQUEST` can make
every mesh node run a real `provider.completion` and then broadcast a response
mesh-wide through `send_best`. An earlier revision disposed of this as "bounded
by D9's global discovery budget and `max_concurrent_forwards`"; round 6 measured
**both halves as false**. By this document's own taxonomy `QUOTA_FORWARD_REQUEST`
is a **non-discovery** kind, so a discovery budget does not charge it; and
`max_concurrent_forwards` gates only `route()`'s `active_forwards` and
`try_admit_relay_forward`, while the local-dispatch branch runs
`provider.completion` and broadcasts the response with **no slot admission at
all**. The completion is therefore unbounded in both concurrency and response
size. `send_forward_reject` is unbounded on the same footing, and it is
reachable on attacker-forced paths — rate limit, `ttl == 0`, `NoMatch` and
`CapacityExhausted`. D8 does not cover either, because D8 is scoped to
`QUOTA_CAPACITY_REQUEST`. This is recorded as an open gap, not closed.

`handle_capacity_request` ignores its payload and answers through `send_best`
with a gossip frame carrying up to 32 `known_peers` and full capacity lists.
**No tree path sends `QUOTA_CAPACITY_REQUEST`** — it is receiver-only and
`request_capacity_from` is a no-op — so the amplifying frame is the **reply**,
not the request. v0.4 claimed D8 removed the primitive by addressing the request;
that was wrong, because the request is not what amplifies.

**D8's earlier `sender_id` clause is withdrawn.** Round 5 measured that
`ReceiveContext.sender_id` is self-asserted (see §Rule D9), so requiring it to
be `Some` is free for an attacker and buys the receiver nothing. It is removed
rather than weakened.

### Rule D9 — the cost RFC-0875 measured is bounded by state the receiver owns

> **Rule D9.** A receiver MUST bound admitted frames with **receiver-owned global
> state**: a global discovery budget, and a separate bounded reservation set for
> discovery-kind envelope ids that MUST NOT evict, and MUST NOT be evicted by,
> the general seen-id set. **The charge runs before the `New`-branch dispatch in
> `QuotaRouterHandler::on_receive`** — and, once Mission 9 puts the inbound path
> behind `admit`, before `admit` is called.
>
> **Rule D9b (the discovery-kind set, enumerated).** The discovery kinds are
> exactly the **seven** non-outcome kinds: the five announce kinds
> (`QUOTA_ROUTER_ANNOUNCE`, `WALLET_ANNOUNCE`, `IDENTITY_ANNOUNCE`,
> `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`), `QUOTA_CAPACITY_GOSSIP` and
> `QUOTA_ROUTER_WITHDRAW`. The **four** non-discovery kinds are
> `QUOTA_FORWARD_REQUEST`, `QUOTA_FORWARD_RESPONSE`, `QUOTA_FORWARD_REJECT` and
> `QUOTA_CAPACITY_REQUEST`. **The fenced reservation set applies to the seven
> discovery kinds; the global budget is charged for every admitted frame of any
> of the eleven kinds.** An earlier revision left "discovery kind" undefined
> while the argument in §Rule D8 depended on it, and round 7 measured that no rule in
> the document enumerated the set.
>
> **D9 keys on no sender identity at all, because none is available.** D9 MUST
> NOT key on `from_did` (self-asserted), MUST NOT key on
> `ReceiveContext.sender_id`, and MUST NOT key on `source_transport` alone.
>
> **Rule D9a (the spend bound).** Where an admitted frame causes the receiver to
> spend on a sender's behalf, the bound MUST key on **one node-scoped bucket** —
> the receiver itself — and MUST be bounded and evicted. A per-sender spend
> bucket MUST NOT be introduced, because no authenticated sender identity exists
> at this layer to key it on.

**D9a names its key, because "receiver-owned global state" was a category and
not a value.** With per-sender buckets forbidden, the only implementable key is
the node: a single bucket. That makes the "bucket map" language vacuous, so D9a
states one bucket rather than a map.

**D9a must also re-key the limiter that already exists.** `handle_forward_request`
charges `check_peer(&sender)` where `sender` is `RouterNodeId(ctx.sender_id)` —
the same self-asserted material D9 forbids — and that call gates the real
`provider.completion`. `check_consumer(&req.context.consumer_id)` is keyed on a
sender-chosen payload field. **Both MUST be re-keyed onto the node-scoped
bucket**, and `ratelimit.rs` holds two never-evicted `BTreeMap`s —
`consumer_buckets` and `peer_buckets` — both of which MUST go. An earlier
revision named only the consumer map and only `ratelimit.rs`, missing the
`check_consumer` call site in `mod.rs` and the peer map.

**D9's earlier per-`sender_id` clause was wrong, and round 5 measured it.**
`ReceiveContext.sender_id` is `envelope.source_peer` as set by
`PlatformAdapterPoller::dispatch_one`, and that function's own comment records
that the guarantee is "**NOT local** — it is the `PlatformAdapter` contract".
`canonicalize` verifies the envelope's signature against the envelope's **own**
`source_peer`, so an attacker who generates a keypair and signs a frame obtains
a fresh, valid `sender_id` for the cost of one keygen. That is exactly the
property §Motivation already states — keying a limit on a self-asserted key
"would move the bypass, not remove it" — and v0.6 contradicted its own
motivation by keying on it. D9 therefore rests on receiver-owned global state
only.

**What that costs, stated rather than hidden.** A single shared global budget
with no reservation lets a flooder convert the bound into a denial of the
router's inbound path. D9 does not claim otherwise. Reserving an allowance that
attacker traffic cannot consume requires an authenticated per-peer key, which
this layer does not have; it is recorded as future work, not asserted as a
property.

**D9a closes a measured hole, and only that.** The only bound on provider spend
today is `check_consumer(&req.context.consumer_id)` — keyed on a **sender-chosen
payload field** — and its bucket map is a `BTreeMap` that is **never evicted**.
D1 admits `QUOTA_FORWARD_REQUEST` under `Broadcast`, and that handler's
local-dispatch branch performs real provider completion, so an attacker can both
drive spend and grow the map. D9a requires a receiver-owned key and a bounded,
evicted map.

**The replay fence is a fence, not a replay defence.** A bounded discovery
reservation set stops a flood from evicting a **general** reservation. It does
**not** stop replay of a captured announce: the set is bounded, so a flood can
evict a captured announce's id inside it, and `announce_is_fresh` then admits
the replay inside its freshness window, re-entering the peer cache as
`PeerTrust::Verified`. Closing that needs a per-sender sequence or an
authenticated sender key. §Security Considerations no longer claims otherwise.

**The fence must not invert the layer model.** `ValidationCache` holds a single
seen-id set in `octo-protocol`, while D2's normative anchor is
`QuotaRouterHandler`'s `New`-branch in `quota-router-core`. D9 therefore MUST
NOT require `admit` to classify the eleven kinds from a hardcoded copy of the
router's dispatch table — that would be a Layer A/B dependency on Layer C. The
discovery-kind set MUST reach `admit` through `DispatcherConfig`, which the
router populates.

### Rule D10 — the legacy discriminator form is removed

> **Rule D10.** A receiver MUST NOT dispatch **any** payload kind from the legacy
> discriminator form. The legacy branch MUST be deleted in the same change that
> enables Rule D1.

`on_receive`'s `EnvelopeForm::Legacy { disc, body }` branch routes **seven**
discriminators — `0xC3`, `0xC4`, `0xC5`, `0xC6`, `0xC7`, `0xCA`, `0xCB` — to the
same handlers with **no envelope id, no recipient and no authorization**, and
never reaches `admit`. Four of those are the forward request, response, reject
and capacity request. v0.4's D10 refused "every discovery kind", which left four
discriminators live and made D1 and D3 bypassable by a one-byte frame. `0xC8` and
`0xC9` are not dispatched and fall to the default arm.

**D10 amends RFC-0870, and that amendment was undeclared until round 4.** RFC-0870's
NodeEnvelope-adoption row states that the transitional phase "accepts BOTH legacy
discriminant-byte envelopes AND new `NodeEnvelope` envelopes", with a deprecation
window for the legacy form, and its §NodeEnvelope Version Tag Migration carries
the same window. D10 deletes the receiving half of that acceptance. Because the
tree is pre-production, the correct disposition is a **clean break with no
window** — but it is still an amendment to RFC-0870, and it must be
declared as one. See §Dependencies and §Compatibility.

**D10 closes the third component of RFC-0875's FW-0875-3** — the legacy dual-form
classifier — by removing it. It does not discharge FW-0875-3, whose HMAC regime
is untouched.

**Two residual details D10 leaves to the implementer.** `classify_envelope`'s
`Legacy` classification and `legacy_disc_to_payload_kind` are not themselves
required to be deleted — only the dispatch branch is — and D10 does not say
whether a Legacy-classified frame is refused `InvalidRecipient` or silently
dropped. Note also that `on_receive` returns `TransportError`, while the
§Error variants table names `ProtocolError::InvalidRecipient` for D10, so a
mapping is required.

## Withdrawn rules

**v0.5's D7 (`response_nonce` / `envelope_id` outcome binding) is withdrawn.**
Round 4 measured it as unimplementable on three independent grounds and
unsound on a fourth: `relay_forward` re-wraps the cloned request in a new
envelope, so the responder's `envelope_id` is never the one the origin recorded;
`pending.insert` at `route()` precedes `wrap_outbound_envelope_to`, so no
envelope id exists at the only non-test write site; the outcome handlers receive
only `&envelope.payload`, so `envelope.nonce` and `from_did` are not in scope to
recompute anything; and `response_nonce` is a keyless `blake3::derive_key` over
public inputs, so recomputing it proves nothing. v0.6's D7 is a bearer token
instead — see the candidate table in §Rule D7.

**v0.4's D8 (addressed sends for four kinds) is withdrawn.** Round 3 measured it
as unimplementable: the default `NetworkSender::send_to_peer` returns
`Unsupported`, `NodeTransport::send_to_peer` then returns `PeerUnbound`, no
non-test sender overrides it, the router's default transport is
`LocalProviderSender` which does not, and the outcome send sites take only a
`request_id` so they do not know a requester. The node-path plan already owns
this work as **F29**, **B1b** and **B2**, ordered "after B2, after B0, and after
C". Those four kinds therefore stay in D2 and are governed by D7 and D8 instead.

**v0.4's D7 (`response_nonce` binding as an assumed precondition) was withdrawn
in v0.4 and reinstated in v0.5; it is withdrawn again, finally, in v0.6.** The
sequence is the record of four rounds converging on the fact that no
request-identifying binding survives a relay hop. v0.6's D7 does not try to
identify the request — it makes the request's identifier unguessable.

## Rationale

### Why a kind-scoped rule rather than a node-scoped policy

RFC-0875 removed the policy because "the recipient rule is single and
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

| Approach                                                                | Pros                                                                              | Cons                                                                                                                                                 |
| ----------------------------------------------------------------------- | --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| **All eleven kinds broadcast-admitted, outcomes bound (this document)** | Answers R1-4's condition; no transport that does not exist; the rule stays single | Requires D7, D8, D9 and D10 to close what admission exposes                                                                                          |
| Seven discovery kinds, other four addressed (v0.4)                      | Smaller broadcast surface                                                         | **Unimplementable today** — no non-test `send_to_peer`, no requester at the send site; leaves four legacy discriminators live                        |
| Re-introduce `Relay`                                                    | Nothing new to specify                                                            | Admits **every** broadcast at a node's handler; re-opens the hole R1-4 measured and removed                                                          |
| Address everything, including discovery                                 | No recipient amendment at all                                                     | **Impossible** — the discovery bootstrap has no recipient to name                                                                                    |
| A stored `(from_did → key, node_id)` binding                            | Would not need derivation                                                         | Unimplementable — no signer key reaches the handler, no store, no conflict policy                                                                    |
| An `origin_node` field on `ForwardResponsePayload`                      | Would give AC3 a field to compare                                                 | A wire change this document does not make, and it would not survive a relay hop: the origin does not know the final responder. Recorded as FW-0981-5 |
| Leave the router outside the check set                                  | No change                                                                         | The status quo, and the defect the mission was filed for                                                                                             |

## Roles and Authorities

No authority is granted or revoked. D4 and D4b change how a node **derives** its
own id; D5 and D6 constrain what a node may record or remove on another's
assertion; D9 and D9a bound what a node will spend on a sender's behalf, keyed
on material the receiver controls rather than on a sender-chosen field.

| Role          | Identifier                | Authority Scope                                   | Who may assume it                          | Who may revoke it       | Lifecycle                         | Source/Ref         |
| ------------- | ------------------------- | ------------------------------------------------- | ------------------------------------------ | ----------------------- | --------------------------------- | ------------------ |
| Receiver      | the node receiving        | none — admits or refuses on the check set's terms | the transport, by delivering to a receiver | nobody                  | stateless per envelope            | RFC-0872 §Roles    |
| Sender        | holder of the sending key | none — may cause an envelope to be delivered      | whoever holds the key                      | the holder, by rotating | stateless                         | RFC-0872 §Roles    |
| Node operator | the deployment            | admin — the node's identity and served kinds      | the deployment, at construction            | by restarting the node  | bounded by the node's lifetime    | RFC-0871 §Roles    |
| The check set | `octo_protocol::dispatch` | none — a pure admission predicate                 | —                                          | —                       | stateless except the replay cache | RFC-0875 Rule G5.9 |

### Role transitions

| From                         | To                           | Trigger                                                   | Deterministic? | Side Effects                                                  | Signing requirement                     |
| ---------------------------- | ---------------------------- | --------------------------------------------------------- | -------------- | ------------------------------------------------------------- | --------------------------------------- |
| A node with an ephemeral key | A node with a persistent key | the operator restarts the node with a persistent identity | yes            | D4 becomes enforceable; the node's id is derived from its key | none — the identity's key is the node's |

### Out-of-scope roles

The **peer table** (`$OCTO_HOME/mesh/peers.toml`), the transport adapters (Layer
D), and every node's business logic are out of scope, as in RFC-0875 — with two
exceptions. D4b makes `config.node_id` key-derived, so peer entries naming a node
whose key changed MUST be re-derived. And **the addressed send and its carrier
are a hard prerequisite of D7c and therefore of D1**: this document does not
specify them — the node-path plan owns them as F29, B1b and B2 — but it cannot
be enabled without them.

### Role/Authority Coverage Table

| Role          | Identifier                | Authority Scope | Lifecycle                         | Source/Ref         |
| ------------- | ------------------------- | --------------- | --------------------------------- | ------------------ |
| Receiver      | the node receiving        | none            | stateless per envelope            | RFC-0872 §Roles    |
| Sender        | holder of the sending key | none            | stateless                         | RFC-0872 §Roles    |
| Node operator | the deployment            | admin           | bounded by the node's lifetime    | RFC-0871 §Roles    |
| The check set | `octo_protocol::dispatch` | none            | stateless except the replay cache | RFC-0875 Rule G5.9 |

## Dependencies

**Requires.** RFC-0870, RFC-0871, RFC-0872, RFC-0875, RFC-0876.

**Optional, and load-bearing for D4b.** RFC-0979 (operational key derivation).
D4b depends on it, and a dependency this document cannot itself settle is an
assumption it records rather than hides.

**Amends.**

- **RFC-0876 Rule G5.20** — the recipient rule, which restates RFC-0875's
  Rule G5.11 and itself refuses `Broadcast`. D1 amends G5.20, and
  RFC-0875's G5.11 as the rule G5.20 restates. **G5.20's sentence "The rule has
  no policy dimension" is qualified**: D1 introduces a kind-scoped exception,
  which is not a policy dimension because the set is normative and closed.
- **RFC-0875 Rule G5.10** — the authorization rule. D3 displaces FW-0875-6 for
  the router served-kind set.
- **RFC-0870, the NodeEnvelope-adoption transitional acceptance.** Its adoption
  row requires a receiver to accept **both** the legacy discriminant-byte form
  and the `NodeEnvelope` form, with a deprecation window for the legacy form;
  §NodeEnvelope Version Tag Migration carries the same window. **D10 deletes the
  legacy form's dispatch branch, so that acceptance is amended away.** Because
  the tree is pre-production, no window is specified — but the amendment is
  declared here rather than left for a reader to discover.

**Partially addresses.** RFC-0875 **FW-0875-3**, taking its **reconciliation**
branch. D10 closes the legacy dual-form classifier; the router's TTL and HMAC
regime is untouched, so FW-0875-3 is **not discharged**.

**Amends RFC-0872 Rule G5.2 for the two outcome kinds.** The sender nonce MUST
in §Lifecycle covers all eleven served kinds, including
`QUOTA_FORWARD_RESPONSE` and `QUOTA_FORWARD_REJECT`. Those two kinds are in
`RESPONSE_PAYLOAD_KINDS`, and `response_kind_for(QUOTA_FORWARD_REQUEST)` maps to
the response kind, so **RFC-0872 Rule G5.2 binds them by kind** and requires the
response nonce to be computed as in its A5. The router's outcome frames are built
by `wrap_outbound_envelope` → `build_node_envelope_to` with a
`blake3(payload_body)` nonce and are emitted through `send_best` rather than
addressed `Direct` to the requester as A5 specifies. **That is non-conformance
with G5.1 and G5.2, not an exemption from them** — an earlier revision argued the
reverse twice, and round 7 measured both arguments as false. The MUST is
therefore a **declared displacement of G5.2 for these two kinds**, carried in
the pair re-certification in §Promotion Path. The alternative — scoping the MUST back
to nine kinds — would leave the `NonceReuse` defect on the exact path D7 depends
on, and is recorded as the rejected option rather than silently adopted.

**The amended pair must be re-certified together.** RFC-0876 records that "the
2-cycle's shared version pin has to stay in agreement", and RFC-0875's §Status
states "No other RFC is amended by this document" — which this document makes
stale. See §Promotion Path.

## Design Goals

| ID  | Goal                                                                                    | Metric                                                                          |
| --- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| G1  | the router's inbound path can run the check set                                         | every kind the router dispatches is admissible                                  |
| G2  | no check is relaxed to achieve G1                                                       | the ordered check set is unchanged                                              |
| G3  | the rule stays single and fail-closed                                                   | no per-node policy, no configuration surface                                    |
| G4  | an id asserted in a payload never becomes an authenticated peer without a key behind it | D4, D5, D6                                                                      |
| G5  | no unsigned path reaches any handler                                                    | D10                                                                             |
| G6  | the cost RFC-0875 measured is bounded normatively                                       | D9                                                                              |
| G7  | an outcome cannot complete or deny a request whose token it cannot name                 | D7 — a CSPRNG `request_id`; **holds only once D7c's carrier precondition does** |

## RFC-0008 Execution Class Mapping

| Operation                          | Execution class | Notes                                                              |
| ---------------------------------- | --------------- | ------------------------------------------------------------------ |
| `check_recipient` D1 arm           | deterministic   | a pure predicate over `payload_kind` and the recipient form        |
| D3's authorization arm             | deterministic   | a pure predicate over the authorization vector                     |
| D4's per-kind sender-id comparison | deterministic   | a pure comparison; requires D4a's signer key                       |
| D5/D6 peer-cache refusals          | deterministic   | a pure predicate over the payload                                  |
| D7's outcome token                 | deterministic   | a pure comparison of `request_id` against live entries             |
| D8's reply bounding                | stateful        | reads and updates the receiver's own global outbound reply budget  |
| D9's bounds                        | stateful        | reads and updates the global discovery budget and the replay cache |
| D9a's spend bound                  | stateful        | reads and updates one node-scoped bucket                           |
| D10's legacy removal               | deterministic   | the branch is deleted                                              |

## Lifecycle, Determinism and Error Handling

**Determinism.** Admission is a pure function of the envelope, the receiver's
configuration and the replay cache, except for D8 and D9's bounds, which are
stateful by necessity and are the only non-deterministic elements this document
introduces.

**Nonce granularity.** `CapacityGossipPayload::timestamp` is `monotonic_now()`,
which is `elapsed().as_secs()` — **one-second granularity, process-relative** —
and the router's envelope nonce is `blake3(payload_body)`. Two emissions inside
one second with unchanged state produce byte-identical bodies and identical
nonces, and the second is refused as `NonceReuse`. **A sender implementing this
document MUST derive the envelope nonce for every one of the eleven served kinds
from a CSPRNG or a per-emission counter, not from the payload hash.** The nonce
is derived by the **sender** in `build_node_envelope_to`, so this is an outbound
builder change and a precondition of D1.

**The outcome kinds are covered, and that is a declared amendment.** An earlier
revision excluded the two outcome kinds on the ground that RFC-0872 Rule G5.2
fixes the response nonce, and a later revision argued the opposite — that the
router's outcome frames are not G5.2 responses at all, so no amendment arises.
**Round 7 measured the second argument as false.** `QUOTA_FORWARD_RESPONSE` and
`QUOTA_FORWARD_REJECT` are in `RESPONSE_PAYLOAD_KINDS`, and
`response_kind_for(QUOTA_FORWARD_REQUEST)` maps to the response kind, so G5.1
and G5.2 bind them **by kind**. The router's outcome frames are built by
`wrap_outbound_envelope` → `build_node_envelope_to` with a
`blake3(payload_body)` nonce and emitted through `send_best` rather than
addressed `Direct` — **which is non-conformance with G5.1 and G5.2, not an
exemption from them.** The MUST therefore displaces G5.2 for these two kinds,
and §Dependencies declares it. `response_nonce` is never called on this path
today; an implementer may either adopt the MUST or move the outcome builders to
`build_response_envelope`, and the second option needs no amendment.

**The same granularity is why D7 is a CSPRNG token.** `request_id` is derived
from the same one-second clock, which is what makes it guessable. D7 does not
raise the clock's resolution; it replaces the derivation. **No rule in this
document asks an outcome kind to carry a content-derived nonce**, so the nonce
rule is uniform across all eleven kinds and there is no rule for it to contradict.

**Error variants.** `InvalidRecipient` (D1, D1b, D10), `AuthorizationFailed`
(D3), `SenderSignerMismatch` (D4, D6), `NonceReuse` (the nonce rule). No new
variant is required.

## Security Considerations

**Amplification.** The recipient check runs at check 6, **before** replay
reservation and check 10, so an attacker-authored envelope freely selects the
branch and a broadcast frame costs every node a cache lock and an Ed25519
verification instead of a free check-6 refusal. D9 bounds this before the
`New`-branch dispatch, on state the receiver owns, and D8 bounds the capacity-request
reply with its own state rather than by reference to D9. **An unsigned or invalid
frame consumes the shared budget before check 10 verifies it**, so the charge is
pre-signature; and because the budget is shared with no per-peer reservation,
exhaustion denies the inbound path for honest peers too.

**Replay cache.** `MAX_SEEN_ENVELOPE_IDS` is 65 536 with oldest-first eviction,
and the dispatcher's own comment records that an evicted id can be replayed. D1
makes broadcast frames reach check 8 for the first time, so a flood can evict a
legitimate reservation. D9 requires a separate discovery-kind reservation set
that is bounded on its own, so an attacker evicts within that set and never
touches a general reservation.

**That fence does not stop announce replay, and this document does not claim it
does.** The discovery set is itself bounded, so a flood can evict a captured
announce's envelope id inside it, and `announce_is_fresh` then admits the replay
inside its freshness window, re-entering the peer cache as
`PeerTrust::Verified`. Closing that needs a per-sender sequence or an
authenticated sender key, neither of which exists at this layer. An earlier
revision presented the fence as the answer; round 5 measured that it is not.

**Sybil eviction is not defended.** A key minter cannot impersonate a node (D4)
but **can** flush legitimate state: `make_room_for_announce` evicts the oldest
announce-derived peer to admit a new one, `add_direct` and `add_announced` set
`PeerTrust::Verified`, and `GossipCache::merge` evicts oldest-first at its cap.
Bounding per-sender insertions in both the peer table and the gossip cache is
**FW-0981-2**; this document does not close it.

**What this document does not deliver.** It does not deliver authentication of a
node. See §Motivation.

## Adversary Analysis

| #   | Adversary                               | Attack                                               | Defense                                                                                                                                                            |
| --- | --------------------------------------- | ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A1  | any mesh member with the group HMAC key | withdraw an arbitrary peer                           | D6 — a withdraw may only withdraw its own sender                                                                                                                   |
| A2  | any mesh member                         | assert a node id in an announce to become `Verified` | D4, D5 — payload ids are not credentials                                                                                                                           |
| A3  | holder of any Ed25519 key               | assert a victim's `node_id`                          | D4 — the sender-bound id must match the signing key                                                                                                                |
| A4  | injector with no key                    | forge a frame                                        | D3 — exactly one signature authorization is required; check 1b binds kind and recipient                                                                            |
| A5  | captor of a signed envelope             | re-address or re-kind it                             | check 1b recomputes `envelope_id` over kind and recipient                                                                                                          |
| A6  | sender of a one-byte legacy frame       | reach any handler with no authorization              | D10 — the legacy branch is deleted                                                                                                                                 |
| A7  | Sybil key minter                        | mint keys to bypass a rate limit                     | **not defended** — see §Security Considerations                                                                                                                    |
| A8  | Sybil key minter                        | evict announce-derived peers or gossip entries       | **not defended** — FW-0981-2                                                                                                                                       |
| A9  | flooder                                 | exhaust the seen-id set or the receiver's CPU        | D9 — global discovery budget charged before the `New`-branch dispatch, fenced reservation set. **No per-sender key exists**, so exhaustion denies the inbound path |
| A10 | self-minted key holder                  | complete or deny an in-flight forward                | D7 — `request_id` is a CSPRNG token; see the residual below                                                                                                        |
| A11 | requester                               | amplify one request into a mesh-wide reply           | D8 — the capacity-request reply is capped and charged to a global reply budget; the forward outcome's size is **not** bounded (recorded gap)                       |

**A10's residual, stated rather than hidden.** D7 stops a party who cannot name
the token. It does **not** stop a mesh member who observes the outcome broadcast,
or a node that received the addressed request, from answering a request it was
not asked. The attacker must hold a key, the effect is confined to the
requester's own in-flight forward, and no third-party state is mutated. Closing
that residual needs a responder-identity binding, which the relay topology does
not support — see the candidate table in §Rule D7.

### The 5-Question Adversary Test

BLUEPRINT grades this section with five fixed questions. They are answered here
verbatim, for the four rules that carry the document's weight. An earlier
revision used five questions of its own invention and is corrected here.

| #   | Question                                                                            | D1 — broadcast admission                                                                                                                                                                                                                                                          | D4 — sender-bound id                                                                                                                                                                                                                  | D7 — outcome token                                                                                                                                                                                                                         | D9 — admission bounds                                                                                                                                                                                                                                                            |
| --- | ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **Who benefits?**                                                                   | Any mesh member holding a key — no special capability required                                                                                                                                                                                                                    | A holder of any Ed25519 key who wants to assert another node's id                                                                                                                                                                     | Any mesh member who learns the token, or a responder that was not asked                                                                                                                                                                    | Any mesh member, at one signed frame per attempt                                                                                                                                                                                                                                 |
| 2   | **What does it cost them?**                                                         | One signed envelope per attempt, plus a mesh-wide delivery                                                                                                                                                                                                                        | One self-minted keypair                                                                                                                                                                                                               | Must name a 32-byte CSPRNG token; learning it requires observing the outcome broadcast or the request                                                                                                                                      | One signed envelope per attempt, and one keygen if they want a fresh identity                                                                                                                                                                                                    |
| 3   | **What do they gain if successful?**                                                | A frame reaches a handler under `Broadcast` instead of being refused at check 6                                                                                                                                                                                                   | The asserted id enters the peer cache as that node                                                                                                                                                                                    | Completes or denies the requester's in-flight forward                                                                                                                                                                                      | Drives the receiver's CPU, replay cache and provider spend                                                                                                                                                                                                                       |
| 4   | **What's our defense?** — type, cost to a legitimate operation, false-positive rate | **Type:** kind-scoped admission plus D3/D4/D5/D6. **Cost:** the check set the four specialized nodes already pay. **False positives:** a legitimate frame refused only if its kind is outside D2, its authorization vector is malformed, or its asserted id is not signer-derived | **Type:** signer-derived id comparison. **Cost:** a persistent key and re-derived peer entries. **False positives:** a node whose key rotates is refused until its peers re-derive — the D4b consequence, and a real operational cost | **Type:** a CSPRNG bearer token, gated on D7c's carrier. **Cost:** one CSPRNG read per forward. **False positives:** an outcome whose `request_id` has already been cancelled or timed out is refused — correct, since the request is over | **Type:** receiver-owned global budget and a fenced reservation set. **Cost:** a budget charge per frame before `admit`. **False positives:** a flooder can exhaust the shared budget and deny the inbound path, because no authenticated per-peer key exists to reserve against |
| 5   | **What's the residual risk?**                                                       | Mesh-wide traffic reaches handlers; bounded, not eliminated                                                                                                                                                                                                                       | Without a key registry, `from_did` merely names the signing key — **not** authentication                                                                                                                                              | A mesh member who sees the token can still answer; recorded as FW-0981-5, and D7 is **not enabled** until D7c holds                                                                                                                        | The budget is shared, so exhaustion is a denial of the inbound path; the fence stops general eviction but **not** announce replay                                                                                                                                                |

## Implicit Assumptions Audit

### Code preconditions

| Assumption                                           | Where Relied Upon | Blast Radius if False                                   | Mitigation / Status                                                                                                                                           |
| ---------------------------------------------------- | ----------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The router serves announce kinds                     | §Motivation, D2   | high — clause (iii) would hold and D1 would buy nothing | verified: the handler routes five announce kinds                                                                                                              |
| The router has a `DispatcherConfig` at all           | D1a               | high — D1a is unenforceable                             | **verified absent** — D1a is a construction change                                                                                                            |
| A verified signer key can reach a handler            | D4, D4a           | high — D4 is unimplementable                            | **absent today** — D4a specifies the change; `verify_all` already derives a signer key per entry, so a signer-returning `admit` is additive                   |
| The signing key can be made persistent               | D4b               | high — a restart changes the node's identity            | **unverified** — depends on RFC-0979                                                                                                                          |
| No served kind legitimately carries Capability/Proof | D3                | high — D3 would refuse a legitimate path                | verified: every outbound builder attaches a Signature; no construction site found                                                                             |
| `request_id` can be made unguessable                 | D7                | high — the outcome binding collapses                    | **verified implementable** — one derivation change at `route()`; no new field, no relay change                                                                |
| The request is not disclosed before the outcome      | D7a, D7c          | high — the token is public and D7 buys nothing          | **unverified — depends on FW-0981-4.** `Named` wrapping is verified; delivery to exactly one peer is not, because no non-test sender overrides `send_to_peer` |
| A reply can be bounded                               | D8                | medium — the amplification survives                     | **verified implementable** — D8 owns its own budget state and a `known_peers` cap; the `sender_id` clause is withdrawn as self-asserted                       |
| `ReceiveContext` exposes an authenticated sender     | D9, D9a           | high — D9 names a key that an attacker can mint         | **false** — `sender_id` is `envelope.source_peer`, verified only against itself. D9 and D9a therefore key on no sender identity at all                        |

### BLUEPRINT's eight categories

An earlier revision titled this table "BLUEPRINT's eight categories" but listed
five categories of its own invention and omitted the five that matter here. The
rows below are BLUEPRINT's actual eight, in its order.

| Category              | Assumption                                                                  | Status                                                                                                                                                                                                                                                              |
| --------------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Operator trust        | The operator configures `served_kinds`, peers and the network key correctly | **load-bearing** — a misconfigured `served_kinds` makes check 5 vacuous (D1a requires non-empty), and a wrong network key makes every announce fail. D1a and D1b are the only guards                                                                                |
| Platform trust        | The `PlatformAdapter` asserts `source_peer` honestly                        | **load-bearing and not local** — `sender_id` is `envelope.source_peer`, and `dispatch_one`'s own comment records that the guarantee is the adapter contract, enforced by a discovery guard in `security_regressions`. **This is why D9 keys on no sender identity** |
| Time source           | `monotonic_now()` is one-second, process-relative                           | **false as a nonce and token source** — D7 and the sender nonce rule both replace the derivation rather than trusting the clock                                                                                                                                     |
| Network partition     | Peers can reach each other                                                  | **assumed, and it degrades safely** — `route()` cancels the pending entry on every exit path including timeout, and relay slots expire, so a partition drains rather than leaks                                                                                     |
| Upgrade safety        | All nodes are on the same version                                           | **not assumed** — the tree is pre-production, so D10 deletes a wire form outright with no window (§Compatibility). Mixed-version operation is a refusal, not a degradation                                                                                          |
| Configuration         | Peer entries naming a node are correct                                      | **load-bearing** — D4b makes `node_id` key-derived, so stale peer entries naming a rotated node are refused until re-derived. Recorded in D4b                                                                                                                       |
| Identity stability    | A node's derived id survives a restart                                      | **false today** — `identity_key` is drawn per process; D4b makes it persistent and gates D4. Rotation changes the derived id                                                                                                                                        |
| Resource availability | Disk, memory and bandwidth are available                                    | **assumed, and this document adds to the assumption** — every budget and bucket map D8, D9 and D9a add MUST be bounded and evicted, or they become the exhaustion vector they exist to prevent                                                                      |

## Performance Targets

No new per-envelope cost beyond the check set the four specialized nodes already
pay. A broadcast frame costs one Ed25519 verification plus the replay reservation,
bounded by D9.

## Test Vectors

| ID         | Vector                                                                                                                                      |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| TV-0981-1  | a `Broadcast` envelope of each of the eleven D2 kinds is admitted                                                                           |
| TV-0981-2  | a `Broadcast` envelope of a kind outside D2 is refused `UnknownPayloadKind` at check 5, not `InvalidRecipient`                              |
| TV-0981-3  | a D2 kind with an empty authorization vector is refused `AuthorizationFailed`                                                               |
| TV-0981-4  | a D2 kind with only a `Capability` is refused `AuthorizationFailed`                                                                         |
| TV-0981-5  | a D2 kind with two `Signature` authorizations is refused `AuthorizationFailed`                                                              |
| TV-0981-6  | a `Direct`-addressed announce with only a `Capability` is refused (D3 is recipient-agnostic)                                                |
| TV-0981-7  | an announce whose `node_id` is not derived from the signing key is refused `SenderSignerMismatch`                                           |
| TV-0981-8  | a gossip whose `sender_id` is not derived from the signing key is refused                                                                   |
| TV-0981-9  | an announce-asserted id does not enter the peer cache as `Verified`                                                                         |
| TV-0981-10 | a withdraw naming another node is refused `SenderSignerMismatch`                                                                            |
| TV-0981-11 | a receiver with an empty `served_kinds` does not admit a D1 envelope                                                                        |
| TV-0981-12 | a receiver with an unset `node_id` refuses a D1 envelope `InvalidRecipient`                                                                 |
| TV-0981-13 | a node that restarts presents the same derived node id (D4b)                                                                                |
| TV-0981-14 | an outcome naming a `request_id` that matches no live entry does not complete or reject anything (D7)                                       |
| TV-0981-15 | two forwards issued in the same second carry distinct, CSPRNG-derived `request_id`s (D7)                                                    |
| TV-0981-16 | a relayed forward request preserving the origin's `origin_node` and `request_id` is admitted (D4 exempts the id, D7b preserves the token)   |
| TV-0981-17 | a legacy-discriminator frame of any kind is refused (D10)                                                                                   |
| TV-0981-18 | a capacity-request reply is capped and charged to the global reply budget, and refused when that budget is exhausted (D8)                   |
| TV-0981-19 | two gossip emissions in one second produce distinct nonces                                                                                  |
| TV-0981-20 | a flood of frames is charged to the global discovery budget before the `New`-branch dispatch, and does not evict a general reservation (D9) |
| TV-0981-21 | an authorization vector carrying one `Signature` plus a `Capability` is refused (D3)                                                        |
| TV-0981-22 | a spend bound keyed on the node does not grow without bound, and `consumer_buckets` and `peer_buckets` are both removed (D9a)               |
| TV-0981-23 | a receiver whose `broadcast_admission_enabled` flag is unset does not admit a D1 envelope (D1c)                                             |

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — the D1 `Broadcast` arm in `check_recipient`, D3's arm in the authorization rule, D4a's signer-returning `admit` variant, **D1c's `broadcast_admission_enabled` field, and D9's second bounded reservation set as a new field on `ValidationCache`**. `DispatcherConfig` currently holds `max_ttl_secs`, `served_kinds` and `node_id`; adding a field breaks every struct-literal site outside this file, which is the blast radius below.
- `crates/quota-router-core/src/node/handler.rs` — D4 (per-kind), D5, D6, **D9's budget, charged before the `New`-branch dispatch in `QuotaRouterHandler::on_receive`**, D9a's re-keying of `check_peer`, D8's reply refusal and cap, D10, and passing `&NodeEnvelope` to handlers.
- `crates/quota-router-core/src/node/mod.rs` — D7's CSPRNG `request_id` at `route()` (the only non-test `pending.insert` site, which is also where D7a's emit-side constraint applies), D4b's persistent identity key and derived node id, **and the second `check_consumer` call site D9a must re-key**. `mod.rs` holds `QuotaRouterNode::receive()`, which only calls `transport.dispatch`, so **D9's budget is not here**.
- `crates/quota-router-core/src/node/ratelimit.rs` — D9a: removing **both** never-evicted `BTreeMap`s, `consumer_buckets` and `peer_buckets`.
- `crates/quota-router-core/src/node/forward.rs` — `PendingEntry` needs **no** change under D7; this file is listed only to record that.
- `crates/quota-router-core/src/node/envelope_v2.rs` — the CSPRNG or counter nonce for all eleven kinds, and the legacy-form classifier for D10.
- `crates/octo-identity-resolver-node/src/node.rs`, `crates/octo-reputation-anchor-node/src/node.rs`, `crates/octo-capability-issuer-node/src/node.rs`, `crates/octo-wallet-node/src/node.rs` — **struct-literal `DispatcherConfig` sites that break when `broadcast_admitted_kinds` and `broadcast_admission_enabled` are added**, plus `crates/octo-protocol/tests/tv5_router_announce.rs` and `tv_0875_admission_check_set.rs`. `record_envelope_id` and `has_envelope_id` are `pub` with an external caller in `tv_0875_admission_check_set.rs`. `ratelimit.rs`'s own `rate_limiter_per_consumer_isolation` and `rate_limiter_peer_isolation` unit tests break when D9a removes both maps.
- `octo-transport/src/receiver.rs` — **no change required, and no rule keys on it**: `ReceiveContext.sender_id` is self-asserted, so D8's sender clause and D9's per-sender clause are both withdrawn and no longer exist to be referenced. The path is `octo-transport/src/`, not `crates/octo-transport/src/`; an earlier revision cited the latter, which does not exist.

## Implementation

Path from RFC to missions, once Accepted. **Mission 1 blocks Missions 2, 3 and 4.
Mission 5 blocks Mission 4. Mission 2 is blocked by Missions 4, 6, 7 and 8** —
D1c forbids enabling D1 before D4, D5 and D6 land, and a deployment MUST NOT
enable broadcast admission while the outcome is unbound (D7), the reply is
unbounded (D8), the admission cost is unbounded (D9) or the legacy branch is
live (D10). **Mission 7 owns D8's budget state**, so the earlier claim that
Mission 7 is blocked by Mission 8 was wrong — Mission 8 is D9/D9a, which bounds
inbound frames and has no outbound dimension.

- **Mission 1 — the signer key reaches the handler.** D4a: the signer-returning `admit` variant and passing `&NodeEnvelope` to handlers.
- **Mission 2 — the served-kind recipient form.** D1, D1a, D1b, D1c, with TV-0981-1, -2, -11, -12, -23. **Blocked by Missions 4, 6, 7 and 8** — D1c's `broadcast_admission_enabled` flag stays unset until D4, D5, D6, D7, D8, D9 and D10 have landed.
- **Mission 3 — the signature requirement.** D3, with TV-0981-3, -4, -5, -6, -21.
- **Mission 4 — payload ids are not credentials.** D4, D5, D6, with TV-0981-7, -8, -9, -10, -16. **Blocked by Mission 5** (D4b), because D4 without a persistent key refuses the node's own frames.
- **Mission 5 — derived node identity.** D4b, with TV-0981-13, and the peer-entry re-derivation D4b creates. **Gated on FW-0981-2 and RFC-0979.**
- **Mission 6 — outcomes are bound.** D7, D7a, D7b, D7c, with TV-0981-14, -15. **Gated on FW-0981-4** — D7c forbids enabling D7 until the addressed carrier exists and confines delivery to one peer.
- **Mission 7 — replies are bounded and the legacy form is removed.** D8 and D10, with TV-0981-17, -18. **Owns D8's outbound reply budget state**; it is not blocked by Mission 8, which bounds inbound frames only.
- **Mission 8 — admission bounds.** D9, D9a and the sender nonce precondition, with TV-0981-19, -20, -22. **Blocks Mission 2**, because the nonce change is a stated precondition of D1.
- **Mission 9 — the router's inbound path behind `admit`.** With Missions 1–8 landed, AC1 of the receive-path mission becomes satisfiable. **AC3 and AC4 are NOT claimed by this document. AC2 is NOT discharged by D7** — D7 makes the token unguessable, which is a different property from binding an outcome's origin; see §Rule D7. **AC6 becomes reachable, and is not claimed discharged.** D10 refuses the legacy form, which is an outcome AC6 explicitly permits — but D10 does not say whether a Legacy-classified frame is refused `InvalidRecipient` or silently dropped, and `on_receive` returns `TransportError` while the error table names `ProtocolError`, so the mapping is undefined. AC6 requires a test of the disposition, so this document does not claim it. Specifying the disposition and the error mapping is a prerequisite of AC6, not a consequence of it.

## Impact

**No field is added, removed or retyped.** `RecipientRef::Broadcast` already
exists and is already produced; D1 makes it admissible for eleven kinds. D7
changes how an existing field's **value** is derived and adds nothing.

**D10 deletes a wire form, and that is a shape-level break, not a value-level
one.** An earlier revision of this document claimed it "breaks wire values, not
wire shapes". Round 4 measured that as wrong in substance for D10: the legacy
discriminator form is a distinct encoding that a receiver currently accepts, and
RFC-0870's NodeEnvelope-adoption row requires accepting both. Deleting the
dispatch branch removes that acceptance. §Compatibility records it as a form
deletion.

**Value-level changes on existing fields — a clean break.** D4 imposes a new
invariant on `announce.node_id`, `gossip.sender_id` and `withdraw.node_id`: each
must equal the node id derived from the signing key. D7 changes how
`request_id` is derived. The sender nonce precondition changes how every `nonce`
is derived. **Old-code peers are refused by new-code receivers.** The tree is
pre-production, so there is no compatibility window and no dual-write period.

**Tree changes: five.** The signer-returning `admit` variant and envelope-passing
handlers (D4a); a `DispatcherConfig` for the router (D1a); a persistent identity
key, derived node id and re-derived peer entries (D4b); the CSPRNG `request_id`
(D7); the legacy branch deleted (D10). D9 and D8 add bounded receiver-side state.

**Behaviour change.** A router behind `admit` refuses every frame it accepts
today that does not carry exactly one valid signature authorization and no other
authorization entry, and every legacy-discriminator frame.

## Compatibility

**This document breaks both wire values and one wire form.** A receiver carrying
these rules refuses a pre-change sender's frames whose asserted node id is not
derived from its signing key, refuses an outcome naming a `request_id` it did
not issue, and **refuses every legacy-discriminator frame of every kind**. That
last refusal deletes a form RFC-0870's transitional acceptance currently requires
receivers to accept; because the tree is pre-production the disposition is a
clean break with no window, no dual-write period and no dated retirement, per
`docs/BLUEPRINT.md` §Compatibility — but the amendment is declared in
§Dependencies rather than left implicit. **No revision of this Draft has been
implemented, so the comparison is pre-change code against post-change code, not
one RFC revision against another.**

## Promotion Path

RFC-0875 and RFC-0876 are a settled coupled pair, so BLUEPRINT's 2-cycle
atomic-promotion rule does not apply to RFC-0981's own promotion. But this
document **amends both members of that pair, and RFC-0870's transitional
acceptance**, and RFC-0876 records that "the 2-cycle's shared version pin has to
stay in agreement". Promotion therefore requires:

1. A human author and maintainer adopting the document (§Authors, §Maintainers) —
   **currently unmet**.
2. An independent adversarial review reaching no open CRITICAL or HIGH finding —
   in progress; rounds 1, 2, 3 and 4 each returned FAIL.
3. Re-verification that D1 does not contradict RFC-0876 Rule G5.20's in-force
   text, that D3's displacement of FW-0875-6 is scoped to the D2 set, and that
   D10's deletion of the legacy form is declared against RFC-0870 rather than
   left implicit.
4. **Both pair members re-version and re-certify together**, and RFC-0875's
   §Status sentence "No other RFC is amended by this document" is corrected.
5. Acceptance by the RFC-0875 / RFC-0876 maintainer board.

## Future Work

- **FW-0981-1** — a persistent identity key for the router (D4b), and its
  reconciliation with RFC-0979's operational keys.
- **FW-0981-2** — bounding per-sender insertions in the peer table and the gossip
  cache, the Sybil eviction vector (A8).
- **FW-0981-3** — what the transport exposes to a non-addressed peer, which
  decides whether D7's token is a boundary or a raised bar.
- **FW-0981-4** — the addressed send and its carrier, which the node-path plan
  owns as F29, B1b and B2. **This is a hard external prerequisite of this
  document, not a disclaimed dependency.** D7c forbids enabling D7 until the
  carrier exists and confines delivery to one peer, and D1c gates D1 on D7 — so
  the router's inbound path cannot be put behind the check set until FW-0981-4
  lands. An earlier revision marked it "Not required by this document" while
  making it a precondition of D1; that contradiction is removed.
- **FW-0981-5** — a **responder-identity binding for outcomes**, which would close
  D7's residual: a mesh member that observes the outcome broadcast can still
  answer a request it was not asked. Round 4 measured that no request-identifying
  binding survives a relay hop today — the relay re-wraps the request, the origin
  does not know the final responder, and outcomes are broadcast. This needs either
  a hop-invariant responder commitment on the wire or the addressed send that
  FW-0981-4 owns.

## Related RFCs

- RFC-0870
- RFC-0871
- RFC-0872
- RFC-0875
- RFC-0876
- RFC-0979

## References

- `docs/reviews/rfc-0875-adversarial-review-r1.md` — R1-4, the removal of the
  `Relay` policy and the condition for re-opening broadcast admission.
- `docs/reviews/rfc-0875-adversarial-review-r2.md` — R2-11 (the quota router as a
  fifth receiver) and **R2-14** (the strength of the evidence for R1-4's closure).
- `missions/open/the-quota-router-receive-path-authenticates-nothing.md` — the
  proof this document answers. **That mission's note that an admitted announce
  "records" the binding, and its AC4-unlock sentence, are stale against v0.6 and
  must be corrected.** Its AC3 is not answered by D7 and its AC2 is not discharged
  by D7; see §Rule D7 and §Implementation.
- `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
  — F29, B1b, B2: the addressed send. **This document does not specify it, but
  D7c and therefore D1 cannot be enabled without it.**

## Round-1 to Round-4 Findings and Disposition

Four rounds, three independent lenses each. Every CRITICAL and HIGH finding is
disposed of here.

### Round 1

| Finding                                                                       | Severity | Disposition                                                                    |
| ----------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------ |
| Kind set omits kinds the router serves                                        | CRITICAL | Fixed in v0.3; narrowed in v0.4; **restored to eleven in v0.5**                |
| D4 unimplementable: signer key discarded, node id in opaque payload, no store | CRITICAL | **Fixed** — D4 + D4a specify the signer-returning `admit`                      |
| §Impact contradicts the origin field on the wire                              | CRITICAL | **Fixed** — the field is withdrawn                                             |
| Wrong amendment target: the in-force rule is RFC-0876 G5.20                   | HIGH     | **Fixed**                                                                      |
| D3 amends G5.10, which rejects failing closed on authorization kinds          | HIGH     | **Fixed**                                                                      |
| RFC-0875's clause (iii) not engaged                                           | HIGH     | **Fixed** — quoted in full in v0.5, including the test-only clause             |
| Overclaims authentication; the AC4 unlock claim is false                      | HIGH     | **Fixed** — no AC4 claim survives                                              |
| Withdraw is a peer-eviction primitive                                         | HIGH     | **Fixed** — D6                                                                 |
| Gossip `known_peers` injects `Verified` peers                                 | HIGH     | **Corrected** — `try_add` sets `Untrusted`; D5 retargeted at the announce path |
| Binding records a claim and does not prevent rebinding                        | HIGH     | **Fixed** — D4 derives                                                         |
| Identity key is per-process random                                            | HIGH     | **Fixed** — D4b, gated, recorded unverified                                    |
| Missing BLUEPRINT-required sections                                           | HIGH     | **Fixed**, and extended in v0.5 with role transitions and out-of-scope roles   |
| Atomic-promotion rule misapplied                                              | HIGH     | **Fixed**, and extended in v0.5 with the pair re-certification condition       |

### Round 2

| Finding                                                         | Severity | Disposition                                                        |
| --------------------------------------------------------------- | -------- | ------------------------------------------------------------------ |
| D4's receiver rule re-introduces the withdrawn round-1 CRITICAL | CRITICAL | **Fixed** — D4a                                                    |
| D4 as written refuses every relayed forward request             | CRITICAL | **Fixed** — D4 exempts `origin_node`, governed by D5               |
| D7's precondition is false                                      | CRITICAL | **Fixed** — D7a makes the plumbing normative rather than assumed   |
| The unsigned legacy form bypasses D1 and D3                     | CRITICAL | **Fixed** — D10 deletes the branch for **every** kind              |
| AC4 claimed while §Motivation withdraws it                      | CRITICAL | **Fixed**                                                          |
| D2 admits four non-discovery kinds on reachability grounds      | HIGH     | **Reversed** — round 3 measured the alternative as unimplementable |
| `QUOTA_CAPACITY_REQUEST` is an amplification primitive          | HIGH     | **Fixed** — D8 bounds the **reply**, which is what amplifies       |
| `QUOTA_FORWARD_REJECT` completes on an unbound `request_id`     | HIGH     | **Fixed** — D7 binds the outcome                                   |
| `release_relay_forward` runs before any response check          | HIGH     | **Fixed** — D7's comparison precedes completion                    |
| Sybil eviction via `make_room_for_announce`                     | HIGH     | **Recorded, not fixed** — FW-0981-2                                |
| RFC-0875's cost answered with a SHOULD                          | HIGH     | **Fixed** — D9 is a MUST                                           |
| §Impact, "none on the wire", false in substance                 | HIGH     | **Fixed**                                                          |
| Missing execution class mapping and §Compatibility              | HIGH     | **Fixed**                                                          |
| No human author named                                           | HIGH     | **Not fixable here** — §Authors                                    |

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

| Finding                                                                                             | Severity | Disposition                                                                                                                              |
| --------------------------------------------------------------------------------------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| D7a names a write site that cannot populate `PendingEntry`; `route()` is the only non-test one      | CRITICAL | **Fixed** — v0.6's D7 needs no `PendingEntry` field and names `route()` as its site                                                      |
| At `route()` the envelope does not exist yet, and the builder discards `envelope_id`                | CRITICAL | **Withdrawn** — `envelope_id` binding is withdrawn entirely                                                                              |
| D7's verification has no site: outcome handlers receive only the inner payload                      | CRITICAL | **Withdrawn** — the token needs no envelope-scope recomputation                                                                          |
| D7 breaks every relayed forward: a relay re-wraps into a new `envelope_id`                          | CRITICAL | **Fixed** — D7b binds on `request_id`, which the relay preserves                                                                         |
| `response_nonce` is keyless, so recomputing it proves nothing                                       | CRITICAL | **Withdrawn** — no nonce-based binding survives; D7 is a CSPRNG token                                                                    |
| `release_relay_forward` runs before any check, and its round-2 disposition was false                | CRITICAL | **Fixed** — under D7 the `request_id` comparison is the check, so ordering is not a hole                                                 |
| D7 does not deliver the guarantee G7 and A10 assert                                                 | CRITICAL | **Corrected** — G7 and A10 restated at the strength D7 delivers; residual recorded as FW-0981-5                                          |
| D9 names receiver-controlled material that does not exist at the admission point                    | CRITICAL | **Fixed** — D9 re-scoped to a receiver-owned global budget charged before the `New`-branch dispatch; the `sender_id` clause is withdrawn |
| D8's escape clause delegates to D9, which has no outbound dimension                                 | HIGH     | **Fixed** — D8 states its own cap, its own budget and its own refusal condition                                                          |
| D8's bound contradicts D9's "MUST NOT key on sender-asserted material"                              | HIGH     | **Fixed** — the execution-class row no longer says per-sender                                                                            |
| D10 deletes a wire form RFC-0870 requires receivers to accept, undeclared                           | HIGH     | **Fixed** — RFC-0870 added to §Dependencies and §Impact and §Compatibility record a form deletion                                        |
| D1 is not gated on D4, D5 and D6                                                                    | HIGH     | **Fixed** — D1c                                                                                                                          |
| D3's clauses admit a mixed vector: one `Signature` plus a `Capability`                              | HIGH     | **Fixed** — D3 refuses any non-`Signature` entry                                                                                         |
| The spend bound keys on a sender-chosen field and its bucket map is never evicted                   | HIGH     | **Fixed** — D9a                                                                                                                          |
| The nonce-granularity MUST contradicts D7's `response_nonce` arm                                    | HIGH     | **Dissolved** — no rule asks an outcome kind to carry a content-derived nonce                                                            |
| D9's no-eviction clause is undecidable at checks 8 and 9                                            | HIGH     | **Fixed** — restated as a separate bounded discovery reservation set                                                                     |
| D4b's derived `node_id` contradicts the no-configuration claim in §Summary and the peer-table scope | HIGH     | **Fixed** — §Summary restated; D4b names the re-derivation and brings it into scope                                                      |
| §Security Considerations points the Sybil gap at FW-0981-4, not FW-0981-2                           | HIGH     | **Fixed**                                                                                                                                |
| §Adversary Analysis is not the 5-Question Adversary Test                                            | HIGH     | **Fixed** — the Q1–Q5 table is added for D1, D4, D7 and D9                                                                               |
| §Implicit Assumptions Audit covers none of BLUEPRINT's eight categories                             | HIGH     | **Fixed** — the eight category rows are added                                                                                            |
| §Specification omits the mandatory subsections and carries no diagram                               | HIGH     | **Fixed** — §System Architecture, §Data Structures, §Algorithms, §Lifecycle Requirements                                                 |
| Prose carries version pins and status words                                                         | HIGH     | **Fixed** — stripped; revision history stays in §Version History                                                                         |
| v0.5's own prose described tree code as "production"                                                | HIGH     | **Fixed** — "a producer of broadcast announces outside `#[cfg(test)]`"                                                                   |
| §Implementation's mission ordering does not gate Mission 7 on Mission 8                             | HIGH     | **Fixed** — Mission 8 blocks Mission 7; Mission 4 blocks Mission 2                                                                       |

### Round 5

Round 5 found that v0.6's own central premise was false: it keyed two rules on a
field it called receiver-controlled, and that field is self-asserted. Two lenses
reached that finding independently.

| Finding                                                                                                                                  | Severity | Disposition                                                                                                                                                                                                                                                   |
| ---------------------------------------------------------------------------------------------------------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| D9 and D9a key on `ReceiveContext.sender_id` and call it receiver-controlled; it is `envelope.source_peer`, verified only against itself | CRITICAL | **Fixed** — D9 and D9a key on no sender identity; the audit row is corrected to "false"                                                                                                                                                                       |
| D7's non-disclosure premise is unverifiable, and D7a makes the forward path either dead or token-leaking                                 | CRITICAL | **Fixed** — D7c states the carrier precondition and forbids enabling D7 until it holds                                                                                                                                                                        |
| D8's rule text covers the forward outcome, whose payload has no `known_peers`, so clause 1 forbids the broadcast D7 depends on           | CRITICAL | **Fixed** — D8 is scoped to `QUOTA_CAPACITY_REQUEST`, matching the diagram                                                                                                                                                                                    |
| D1 admits a forward request under Broadcast and no rule bounds the resulting mesh-wide completion and response                           | CRITICAL | **Recorded, not closed** — the completion is **unbounded** in concurrency and response size, and `send_forward_reject` with it; a discovery budget does not charge a non-discovery kind and `max_concurrent_forwards` does not gate the local-dispatch branch |
| The "eight categories" table contains five invented rows and omits five real ones, including Platform trust                              | HIGH     | **Fixed** — replaced with BLUEPRINT's actual eight                                                                                                                                                                                                            |
| The 5-Question table answers questions of its own invention, not BLUEPRINT's five                                                        | HIGH     | **Fixed** — rewritten to who-benefits / cost / gain / defense with false-positive rate / residual                                                                                                                                                             |
| The reply budget is unowned: Mission 7 is said to be blocked by Mission 8, which bounds inbound only                                     | HIGH     | **Fixed** — Mission 7 owns D8's budget; Mission 8 blocks Mission 2 instead                                                                                                                                                                                    |
| D9's separate discovery set does not stop the announce replay it is presented as fixing                                                  | HIGH     | **Fixed** — the claim is withdrawn; §Security Considerations states the gap                                                                                                                                                                                   |
| D1c gates D1 on D4, D5 and D6 only, so admission can ship with everything else unbound                                                   | HIGH     | **Fixed** — D1c covers D4 through D10                                                                                                                                                                                                                         |
| D1c has no enforcement point: `check_recipient` cannot see D4, D5 or D6                                                                  | HIGH     | **Fixed** — `DispatcherConfig.broadcast_admission_enabled`, required by the D1 arm                                                                                                                                                                            |
| D8 clause 3 requires `sender_id == Some`, which is free for an attacker                                                                  | HIGH     | **Withdrawn** — the clause is removed rather than weakened                                                                                                                                                                                                    |
| A shared global budget with no reservation lets a flooder deny the inbound path                                                          | HIGH     | **Recorded** — stated in D9 and in the 5-question table; needs an authenticated per-peer key                                                                                                                                                                  |
| "No new struct field" is false for D1a, D1c, D8, D9 and D9a                                                                              | HIGH     | **Fixed** — §Data Structures enumerates the new receiver-side state                                                                                                                                                                                           |
| §Key Files cites `crates/octo-transport/src/receiver.rs`, which does not exist                                                           | HIGH     | **Fixed** — corrected to `octo-transport/src/receiver.rs`, plus `ratelimit.rs` and `ValidationCache`                                                                                                                                                          |
| D9a names no site, and on the `sender_id == None` branch there is no receiver-controlled key                                             | HIGH     | **Fixed** — D9a keys on receiver-owned global state only                                                                                                                                                                                                      |
| D7a's derivation MUST is unscoped and contradicts D7b for every relay                                                                    | HIGH     | **Fixed** — the MUST binds the originating node at `route()`                                                                                                                                                                                                  |
| D7a has no enforcement site and no test vector                                                                                           | HIGH     | **Recorded** — D7a's constraint is on emission; a receiver-side check would contradict D1                                                                                                                                                                     |
| The nonce MUST amends RFC-0872 Rule G5.2 for the two outcome kinds, undeclared                                                           | HIGH     | **Fixed** — the MUST is scoped to the nine non-outcome kinds                                                                                                                                                                                                  |
| §Algorithms, the diagram and §Key Files place D9 and D1c at sites that do not exist                                                      | HIGH     | **Fixed** — D9 attributed to `handler.rs`; D1c moved out of the per-envelope path                                                                                                                                                                             |
| §Lifecycle Requirements omits the state machine and transition table                                                                     | HIGH     | **Fixed** — a state diagram, a transition table, liveness and recovery are added                                                                                                                                                                              |
| Prose still carries RFC status words                                                                                                     | HIGH     | **Fixed**                                                                                                                                                                                                                                                     |

### Round 6

Round 6's dominant finding was mechanical and mine: v0.7 rewrote the rules but
left the withdrawn `sender_id` keying in every derived section. All three lenses
found it independently.

| Finding                                                                                                                                                                       | Severity | Disposition                                                                                                                      |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | -------------------------------------------------------------------------------------------------------------------------------- |
| The withdrawn per-`sender_id` keying survives at seven normative sites — the reply and budget steps in §Algorithms, the diagram, the execution-class row, A9, A11, TV-0981-18 | CRITICAL | **Fixed** — stripped from all seven                                                                                              |
| Round-5's CRITICAL is disposed of as "bounded by D9's global discovery budget and `max_concurrent_forwards`", and both halves are false                                       | CRITICAL | **Fixed** — the claim is deleted; the completion is recorded as unbounded in concurrency and response size                       |
| D2 has no implementable carrier: hardcoding is a layer inversion, `served_kinds` is the configuration extension D2 forbids                                                    | CRITICAL | **Fixed** — the carrier is named, and D2's prohibition is read as barring operator extension                                     |
| D1c gates D1 on D7, D7c gates D7 on FW-0981-4, and FW-0981-4 is declared "Not required by this document"                                                                      | CRITICAL | **Fixed** — the carrier is a hard external prerequisite, and the disclaimer is removed                                           |
| D9a's key is a category, not a value; the map and eviction language is vacuous                                                                                                | HIGH     | **Fixed** — one node-scoped bucket; TV-0981-22 rewritten                                                                         |
| D9a leaves the active limiter keyed on `sender_id` and names only one of two maps                                                                                             | HIGH     | **Fixed** — `check_peer` and both `BTreeMap`s must go; both call sites named                                                     |
| D1c's flag is an operator assertion, not a derived predicate; TV-0981-23 is unconstructible                                                                                   | HIGH     | **Fixed** — stated as an operator assertion; the vector is retargeted at the flag                                                |
| The nonce exclusion rests on a false premise: the router's outcome frames are not RFC-0872 G5.2 responses                                                                     | HIGH     | **Fixed** — the MUST covers all eleven kinds, and no amendment arises                                                            |
| D9's site does not exist: there is no `admit` in `quota-router-core`                                                                                                          | HIGH     | **Fixed** — the charge runs before the `New`-branch dispatch until Mission 9                                                     |
| §Data Structures omits `discovery_kinds` and misstates `DispatcherConfig`'s fields                                                                                            | HIGH     | **Fixed** — `max_ttl_secs` named, `discovery_kinds` row added                                                                    |
| §Key Files understates the `DispatcherConfig` blast radius and misses a `check_consumer` site                                                                                 | HIGH     | **Fixed** — three node crates, two test files, both call sites listed                                                            |
| D4's `none` row is false: `ForwardRejectPayload.peer_id` exists and is consumed                                                                                               | HIGH     | **Fixed** — the row explains that its only consumer is a no-op, and D5 is extended                                               |
| §Status claims every finding is fixed while two are recorded as open                                                                                                          | HIGH     | **Fixed** — restated as "closes or explicitly records"                                                                           |
| G7 and §Summary assert D7's property without D7c's caveat                                                                                                                     | HIGH     | **Fixed** — G7 qualified                                                                                                         |
| The 5-Question Q4 cells supply no false-positive rate                                                                                                                         | HIGH     | **Recorded** — Q4 answers type and cost; the rate is unquantified and no measurement exists                                      |
| §Lifecycle covers one of four stateful actors, and the diagram and table disagree                                                                                             | HIGH     | **Partially fixed** — the machine is shared across the budget actors with per-actor parameters; a per-actor diagram is not drawn |
| D8's scoping leaves the reject broadcast unbounded and unmentioned                                                                                                            | HIGH     | **Fixed** — the recorded gap now names `send_forward_reject` and its attacker-forced paths                                       |
| The charge is pre-signature, so an unsigned frame consumes the shared budget                                                                                                  | HIGH     | **Fixed** — stated in D9 and repeated in §Security Considerations                                                                |
| Status words and revision-based §Compatibility phrasing remain                                                                                                                | HIGH     | **Fixed**                                                                                                                        |

### Round 7

Round 7 found three structural contradictions and, for the third consecutive
round, a set of stale derived sections. Both patterns are recorded here.

| Finding                                                                                                                                                                                                                                                 | Severity | Disposition                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `served_kinds` cannot carry D2: it is a `pub Vec` with a public setter and fails at check 5, so D2's closed set is unrepresentable, D1 reduces to the per-node policy R1-4 removed, and D3's "and for no other kind" is false at every other dispatcher | CRITICAL | **Fixed** — D2's carrier is a dedicated `broadcast_admitted_kinds` field                                                      |
| The "no amendment arises" nonce argument is false: the outcome kinds are in `RESPONSE_PAYLOAD_KINDS` and `response_kind_for` maps to them, so G5.2 binds them **by kind** and the router's non-conformance is not an exemption                          | CRITICAL | **Fixed** — the G5.2 displacement is declared as an amendment, with pair re-certification                                     |
| D9's discovery-kind taxonomy is never enumerated, and the fenced set has two mutually exclusive carriers — `ReferenceDispatcher::new(cache, clock, config)` takes the cache separately, so a config field cannot inject into it                         | CRITICAL | **Fixed** — D9b enumerates the seven discovery kinds; the carrier is a `ValidationCache` field via a new constructor argument |
| The round-5 CRITICAL's false "bounded by" claim survives in the round-5 disposition table                                                                                                                                                               | CRITICAL | **Fixed** — the cell is corrected                                                                                             |
| D9's charge scope is undefined: §Algorithms charges unconditionally while §Rule D8 says a discovery budget does not charge a forward request                                                                                                            | HIGH     | **Fixed** — D9b states the fence covers the seven discovery kinds and the budget charges all eleven                           |
| The reply step in §Algorithms is unscoped and re-opens the round-5 CRITICAL in a derived section; it also states the budget condition twice                                                                                                             | HIGH     | **Fixed** — scoped to `handle_capacity_request`; the duplicate is deleted                                                     |
| §Summary asserts D7 without D7c and says D9 "bounds" the admission cost                                                                                                                                                                                 | HIGH     | **Fixed** — both qualified                                                                                                    |
| The pre-signature charge is nowhere stated, and D9 is asserted as bounding at four sites                                                                                                                                                                | HIGH     | **Fixed** — stated in D9 and §Security Considerations                                                                         |
| D1c's disclaimed predicate is restated in §Data Structures, the admission step in §Algorithms, and the diagram                                                                                                                                          | HIGH     | **Fixed** — all three now name the operator-asserted flag                                                                     |
| D1's refusal variant is unsatisfiable: check 5 precedes check 6                                                                                                                                                                                         | HIGH     | **Fixed** — `UnknownPayloadKind` at check 5; TV-0981-2 corrected                                                              |
| D1a's eleven-kind set contradicts RFC-0871 §Node Role without amending it                                                                                                                                                                               | HIGH     | **Recorded** — the two sets are required to differ; the RFC-0871 amendment is not declared here                               |
| D9a's re-key collapses the origin's outbound `route()` limiter into the inbound bucket                                                                                                                                                                  | HIGH     | **Recorded** — the single bucket is specified; the self-DoS interaction is not separately mitigated                           |
| §Key Files omits `octo-wallet-node` from the `DispatcherConfig` blast radius                                                                                                                                                                            | HIGH     | **Fixed**                                                                                                                     |
| The `send_to_peer` premise is imprecise: a test-harness crate overrides it in `src/lib.rs`                                                                                                                                                              | HIGH     | **Recorded** — D7c's substance stands, since no adapter-backed carrier exists                                                 |
| FW-0981-4's disclaimer survives at §References                                                                                                                                                                                                          | HIGH     | **Fixed**                                                                                                                     |
| D9's "before `admit`" survives at eight derived sites                                                                                                                                                                                                   | HIGH     | **Fixed** — swept to "before the `New`-branch dispatch"                                                                       |
| Map language survives at five sites after D9a declared it vacuous                                                                                                                                                                                       | HIGH     | **Fixed** — swept to "one node-scoped bucket"                                                                                 |
| §Compatibility reasons in RFC revision numbers                                                                                                                                                                                                          | HIGH     | **Fixed** — pre-change versus post-change code                                                                                |
| Status words survive a third consecutive round                                                                                                                                                                                                          | HIGH     | **Fixed**                                                                                                                     |
| D5's addressing prohibition is prose, not normative text                                                                                                                                                                                                | HIGH     | **Fixed** — added to the D5 rule blockquote                                                                                   |
| Mission 9 claims AC6 is discharged while D10's disposition and error mapping are undefined                                                                                                                                                              | HIGH     | **Fixed** — downgraded to "becomes reachable"                                                                                 |
| §Lifecycle's diagram and table disagree, and two of four actors have no budget semantics                                                                                                                                                                | HIGH     | **Recorded** — a shared machine is stated; per-actor machines are not drawn                                                   |
| The 5-Question Q4 cells give no false-positive rate                                                                                                                                                                                                     | HIGH     | **Recorded** — the refusal conditions are enumerable rather than probabilistic; no rate is measured                           |
| Round-6's F6 is absent from the round-6 disposition table                                                                                                                                                                                               | HIGH     | **Fixed** — recorded here                                                                                                     |

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.1    | 2026-12-10 | Initial draft: discovery recipient form, closed kind set, authorization rule, key binding.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| v0.2    | 2026-12-10 | Adds the forward response origin.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| v0.3    | 2026-12-10 | Round-1 FAIL. Kind set widened to eleven; binding replaced by derivation; origin field withdrawn; payload-id rules added; amendment targets corrected; overclaim withdrawn; BLUEPRINT sections added.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| v0.4    | 2026-12-10 | Round-2 FAIL. Kind set narrowed to seven; D8 requires four kinds to be addressed; D7 withdrawn; D4a plumbing added; D10 legacy refusal; D9 normative bounds; §Impact restated; execution-class mapping and §Compatibility added.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| v0.5    | 2026-12-10 | Round-3 FAIL. **D8's addressed-send requirement withdrawn as unimplementable** and the four kinds restored to D2; **D7 reinstated as a normative requirement with D7a plumbing** so outcomes are bound to their request; **D8 redefined** to bound the reply rather than address the request; **D10 now deletes the legacy branch for every kind**; D9 re-keyed to receiver-controlled material; D4 gated on D4b; D3 requires exactly one signature; D5's evidence corrected; RFC-0979 dependency, role transitions, out-of-scope roles, the pair re-certification condition and the plan overlap declared.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| v0.6    | 2026-12-10 | Round-4 FAIL. **D7 re-keyed from an `envelope_id` / `response_nonce` binding to a CSPRNG `request_id` bearer token**, because round 4 measured that the binding does not survive a relay hop, has no write site, has no verification site, and is keyless; D7a becomes the emit-side constraint that keeps the token undisclosed and D7b states hop invariance. **D8 states its own bound** — a cap, a global outbound reply budget and a `sender_id` requirement — instead of delegating to D9. **D9 re-scoped** to a pre-`admit` bound in `on_receive` on a global budget and `ReceiveContext.sender_id`, with D9a bounding the spend bucket map. D3 refuses any non-`Signature` entry; D1c gates D1 on D4, D5 and D6; D4b names the peer-entry re-derivation; D10's amendment to RFC-0870 declared; §System Architecture, §Data Structures, §Algorithms, §Lifecycle Requirements and the 5-Question Adversary Test added; the eight BLUEPRINT assumption categories added; prose version pins, status words and pre-production terminology violations removed; FW-0981-2 mis-reference corrected; FW-0981-5 records the responder-identity residual.                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| v0.7    | 2026-12-10 | Round-5 FAIL. **D9 and D9a no longer key on `ReceiveContext.sender_id`**, which round 5 measured as `envelope.source_peer` verified only against itself — both rules now rest on receiver-owned global state, and the audit row is corrected to "false". **D7c states the carrier precondition**: D7's secrecy argument needs an addressed send that confines delivery to one peer, and no non-test sender overrides `send_to_peer` today, so D7 MUST NOT be enabled until FW-0981-4 holds; D7's derivation MUST is scoped to the originating node so it stops contradicting D7b. **D8 is scoped to `QUOTA_CAPACITY_REQUEST`** so it no longer forbids the outcome broadcast D7 depends on, and its `sender_id` clause is withdrawn. **D1c now covers D4 through D10 and is a runtime predicate** on a `broadcast_admission_enabled` flag. The sender nonce MUST is scoped to the nine non-outcome kinds so it does not amend RFC-0872 Rule G5.2. The five invented assumption categories are replaced with BLUEPRINT's actual eight, and the 5-Question table is rewritten to BLUEPRINT's five questions including false-positive rate. A lifecycle state diagram, transition table, liveness and recovery are added. §Data Structures enumerates the new receiver-side state, §Key Files corrects the transport path and adds `ratelimit.rs` and `ValidationCache`, and the announce-replay claim is withdrawn.                                                                                                                                                                            |
| v0.8    | 2026-12-10 | Round-6 FAIL. **The withdrawn `sender_id` keying is stripped from all seven derived sites** — the reply and budget steps in §Algorithms, the architecture diagram, the execution-class row, A9, A11 and TV-0981-18 — which v0.7 left in place after rewriting the rules. **The round-5 CRITICAL's false disposition is deleted**: `QUOTA_FORWARD_REQUEST` is a non-discovery kind so a discovery budget does not charge it, and `max_concurrent_forwards` does not gate the local-dispatch branch, so the completion is recorded as unbounded in concurrency and response size, and `send_forward_reject` with it. **D2's carrier is named**, resolving the layer-inversion versus configuration-extension contradiction. **FW-0981-4 becomes a hard external prerequisite** instead of a disclaimed dependency, removing the self-defeating gate. **The nonce MUST covers all eleven kinds**, because the router's outcome frames are built by `build_node_envelope_to` with a `blake3(payload_body)` nonce and are not RFC-0872 G5.2 responses, so the earlier exclusion rested on a false premise and no amendment arises. D9a names one node-scoped bucket and requires `check_peer` and both never-evicted `BTreeMap`s removed; D1c's flag is stated as an operator assertion; D9's site becomes the pre-`New`-branch dispatch; §Data Structures and §Key Files are corrected, including the `DispatcherConfig` blast radius across three node crates and two test files; D4's `none` row explains that `reject.peer_id`'s only consumer is a no-op; G7 and §Status are de-overclaimed. |
| v0.9    | 2026-12-10 | Round-7 FAIL. **D2 gets a dedicated `broadcast_admitted_kinds` field**: `served_kinds` is a `pub Vec` with a public setter and fails at check 5, so it cannot carry a closed normative set, and using it would reduce D1 to the per-node policy R1-4 removed and falsify D3's "and for no other kind" at every other dispatcher. **The RFC-0872 G5.2 displacement is declared as an amendment**: the outcome kinds are in `RESPONSE_PAYLOAD_KINDS` and `response_kind_for` maps to them, so G5.2 binds them by kind and the router's non-conformance is not an exemption — v0.8 argued the reverse twice and was wrong twice. **D9b enumerates the seven discovery kinds** and the fenced set moves to a `ValidationCache` field populated by a new `ReferenceDispatcher::new` argument, since the cache is a separate argument and `ValidationCache::new()` takes none. D1's refusal variant becomes `UnknownPayloadKind` at check 5; D5's addressing prohibition enters the rule text; §Summary, §Status, §Algorithms, the diagram, the execution-class table, A9, TV-0981-2 and -20, §Data Structures, §Key Files, §Lifecycle, §Security Considerations, §References and §Compatibility are swept; the round-4 and round-5 false disposition cells are corrected; AC6 is downgraded to "becomes reachable".                                                                                                                                                                                                                                                                               |
