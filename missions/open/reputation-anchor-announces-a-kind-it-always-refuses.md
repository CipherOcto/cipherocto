---
name: reputation-anchor-announces-a-kind-it-always-refuses
description: "The reputation-anchor node announces REPUTATION_ANCHOR_QUERY in its served payload kinds on every announce, while its handler refuses every well-formed DID because no RFC-0968 ReputationRegistry is wired. A peer that routes on the announcement selects this node and receives a refusal every time. The issuer node already pins the invariant that every declared served kind has a dispatch arm; nothing pins the half that matters here, that a declared kind can actually be answered. What is undecided is whether a node with no substrate should announce an empty served-kind list, or announce the kind and disclose the refusal — and RouterAnnouncePayload has no field in which to disclose."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-14T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0871
    - RFC-0968
---

# Mission `reputation-anchor-announces-a-kind-it-always-refuses` v1.0

## Status

Open. Filed with the measurement; no behaviour changed, because the
announcement shape belongs to RFC-0871 §Roles and Authorities.

## The finding

`ReputationAnchorNode` advertises `REPUTATION_ANCHOR_QUERY` as a served
payload kind in both announce paths:

- `node.rs` `broadcast_announce` — `NodeAnnounceBuilder::new(..)
.served_payload_kinds(crate::REPUTATION_PAYLOAD_KINDS.to_vec())`
- `node.rs` `NodeAnnounce` trait impl — the same builder call in
  `announce()`, plus `served_payload_kinds()` returning
  `crate::REPUTATION_PAYLOAD_KINDS`.

`REPUTATION_PAYLOAD_KINDS` is `[REPUTATION_ANCHOR_QUERY]`, and the node
serves exactly that kind in its dispatcher, so the announcement and the
dispatch table agree.

The dispatch arm does not answer. `QueryAnchorHandler::handle` validates
the canonical DID shape and then returns
`ProtocolError::AuthorizationFailed` for **every** well-formed DID,
because this node holds no RFC-0968 `ReputationRegistry`. The handler
says so in its own words: "A zero would be a claim about the subject, not
an absence of one." That refusal is correct and was deliberate.

What is not correct is the pairing: the node tells the network it serves
a kind whose handler can never produce a response. An announcement is a
routing claim. A peer that selects nodes by `served_payload_kinds` will
select this node, send the query, and be refused — every time, for every
subject, with no way to learn from the announcement that the outcome was
preordained.

## Measured

### 1. The refusal is total, not partial

`handle` has no success path at all. It returns `Err` on both arms —
`InvalidDid` for a malformed DID and `AuthorizationFailed` for every
well-formed one. Two tests pin this, including the anti-fabrication test
`a_well_formed_did_is_refused_rather_than_scored_zero`.

### 2. `RouterAnnouncePayload` has nowhere to disclose

The announce carries node id, network id and served kinds. There is no
field for "served but not answerable", and adding one is a wire-shape
change under RFC-0871. So the disclosure option that resolved the
equivalent octo-whatsapp question is not available here: there, the
disclosure lived in MCP tool descriptions and skill documents, which are
read by the caller. An announce is read by a router.

### 3. The tree already has half the invariant

`octo-capability-issuer-node` pins "every declared served kind has a
dispatch arm" and its converse ("nothing is declared that the node would
refuse as unsupported"). That invariant is about the dispatch table, and
the reputation node satisfies it. What no test anywhere asserts is the
third property: **a declared kind can be answered**. That is the property
this node violates, and it is the one a router depends on.

### 4. The empty-list reading is available

`served_payload_kinds` is a `Vec`, and `NodeAnnounceBuilder::build` is
infallible — it clones whatever list it was given and signs it, with no
check that the list is non-empty. A node that announces an empty list
still announces its node id and network id: it stays visible and
attributable, and simply claims no served kinds. The crate's own history
supports this direction: the node already refuses to announce at all
when no identity is bound, rather than minting a zero-key DID, on the
grounds that announcing something it cannot back is worse than not
announcing.

### 5. The other three announcing nodes answer

Four crates implement `NodeAnnounce` and announce their served kinds:
`octo-capability-issuer-node`, `octo-wallet-node`,
`octo-identity-resolver-node` and this one. The other three produce
response bodies — wallet and identity-resolver both build a response
envelope from `output.response_payload` and refuse only when the handler
produced none, and the identity resolver defaults to a
`LocalResolverBackend` rather than requiring a remote one. So the gap is
specific to this node rather than a pattern across the specialized-node
set.

## Why it matters

Every refusal here is a correct answer to the wrong question. The defect
is upstream of the handler: the node's public claim about itself is
false for as long as the substrate is absent. In a routing mesh that
means wasted round-trips and a node that looks unhealthy rather than
unimplemented — an operator debugging a refusal sees a peer that
advertised the kind and then declined it.

It is the same defect class the tree has been closing elsewhere: a
component that reports a capability it does not have. The difference is
that the report here is broadcast rather than returned.

## Scope

1. Decide whether a node whose only handler always refuses should
   announce an empty served-kind list, or announce the kind anyway.
2. If the kind stays announced, give the announce a way to say the node
   cannot answer — an RFC-0871 wire-shape question, not a code question.
3. Add the missing invariant: no node declares a served kind whose
   handler cannot produce a response. The issuer node's existing
   declared-vs-dispatched test is the natural place to extend.

## Acceptance criteria

- A peer routing on `served_payload_kinds` does not select a node that
  cannot answer the kind it was selected for.
- The announce does not claim a capability the node does not have.
- No node declares a served kind whose handler always refuses, enforced
  by a test rather than by review.

## Why this is filed rather than attempted

Both fixes are small in code and large in contract. Announcing an empty
kind list removes this node from reputation routing entirely, which is
the honest posture today but changes what RFC-0871 §Roles and Authorities
expects a specialized node to advertise, and interacts with whatever
mission 0968a-reputation-anchoring wires behind the handler. The
alternative — a disclosure field on the announce — is a wire-shape change
in an accepted RFC. Neither is derivable from the tree, and the
pre-production clean-break rule does not decide between them: it permits
either, and choosing one silently would be the mistake.
