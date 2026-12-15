# RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID

> **Status:** Accepted (2026-11-19), v1.6 — RFC-0137's amendment set is applied. v1.5 — pair alignment with RFC-0875's check 1b. v1.4 — the pinned borsh moves from 1.5.0 to 1.6.0, with byte-exact evidence. v1.3 — adversarial review round 2 applied. Round 1: 18 findings (2 CRITICAL, 4 HIGH, 6 MEDIUM, 6 LOW); round 2: 15 new findings (2 CRITICAL, 4 HIGH, 4 MEDIUM, 5 LOW). All closed. Review artifacts under `docs/reviews/`.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process. Review artifacts under `docs/reviews/`.
> **Origin:** The gap was hit downstream, by the wallet, and verified here against the code — see §Motivation.

## Status

Accepted (2026-11-19), v1.6. Amends **RFC-0875's Rule G5.11** (the recipient rule) and
RFC-0872's §Data Structures (the recipient-form table, by the addition of one variant). No
other RFC is amended by this document; where this document and RFC-0872 or RFC-0875 differ,
this document governs **which recipient a request may name**, and the other two govern
everything else about the envelope and about the checks a node runs.

**Revision 1.2 re-targeted the amendment, and that is a substantive change.** Revision 1.1
amended "RFC-0875's Rule G5.10" and carried a `Strict`/`Relay` recipient policy through seven
places. Both were wrong against the sibling: in RFC-0875, Rule G5.10 is the **authorization**
rule ("Check 10 verifies every authorization's signature and nothing else"), the recipient rule
is **Rule G5.11**, and RFC-0875 has **no** recipient policy at all — the `RecipientPolicy`
enum it proposed in revision 1.0 was **rejected**, and its recipient rule is single and
fail-closed. Revision 1.2 therefore amends **Rule G5.11**, and the amended rule is stated as
one rule with **no policy dimension** (§Algorithms, Rule G5.20).

**Rule numbering — deliberately continuous across the coupled pair.** RFC-0872 owns
Rules G5.1–G5.7; RFC-0875 owns Rules G5.9–G5.17 (its Rule G5.9 is the acceptance check set);
this document continues the pair's single numbering range **past RFC-0875's G5.17**, because
the two documents are a coupled pair whose rules are read together and whose amendment runs
from one into the other. This document's rules are therefore:

| Rule      | Subject                                                | Kind               |
| --------- | ------------------------------------------------------ | ------------------ |
| **G5.18** | the named request recipient (the receiver's rule)      | new                |
| **G5.19** | the sender's resolution obligation                     | new                |
| **G5.20** | RFC-0875's Rule G5.11 (the recipient rule), as amended | amended (RFC-0875) |

Revision 1.1 used G5.8, G5.10 and G5.11; **G5.10 and G5.11 collided** with RFC-0875's G5.10
(the authorization rule) and G5.11 (the recipient rule): in the coupled pair, two numbers
meant two different rules, and the document that was supposed to amend the recipient rule
named the authorization rule. The numbers are now disjoint from every other RFC in the tree.

**This document is two-sided.** It specifies the **receiver's** rule (a request may name the
receiver by its canonical DID) and the **sender's** obligation (a sender that names a peer
by its canonical DID MUST deliver the request to that peer and to no other). The sender's
half does not exist in the tree today — see §Motivation — and is therefore an implementing
obligation of this document, with its own phase (§Implementation Phases, Phase 2) and key
file (§Key Files to Modify).

**Ordering.** RFC-0875 is a **Draft**. This document's amendment to RFC-0875's Rule G5.11
takes effect only when RFC-0875 is Accepted, and the amendment is re-verified against
RFC-0875's accepted text before this document advances (see §Promotion Path).

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

A specialized node's **request** today may only be addressed to a node **id**, and the
dispatcher refuses a request addressed to a domain. But the node id is the node's public key,
and the identity form RFC-0873 elected is a **hash** of that key — so a peer that knows a node
only by its canonical DID cannot recover the node id, and therefore cannot address it at all.

This RFC closes that hole on **both** sides, with an explicit recipient form for each:

- **The receiver's rule (Rule G5.18).** A **request** MAY be addressed to
  `RecipientRef::Named(did)`, where `did` is the recipient's **canonical DID**. A receiver
  MUST accept it when `did` equals its own canonical DID **and** the envelope's payload kind
  is not a response kind, and MUST refuse it otherwise.
- **The sender's obligation (Rule G5.19).** A sender that addresses an envelope to
  `RecipientRef::Named(did)` MUST deliver it to the node whose canonical DID is `did`, and to
  no other node; if it cannot resolve `did` to a node it knows, it MUST NOT deliver the
  envelope.

**The sender's half has a stated precondition.** The resolution is a forward join over the
sender's peer cache, and that cache is keyed by **node id** — so resolution succeeds only for
a peer whose node id the sender holds. In practice that means a peer the sender has seen
**announce**: the announce payload carries the announcing node's node id
(`RouterAnnouncePayload::node_id`), and the canonical DID of a node id is derived locally. A
sender that holds **only** a canonical DID cannot resolve it and MUST NOT deliver the
envelope. §Motivation and §Algorithms state the limitation rather than implying a capability
the substrate does not have.

**`RecipientRef::Domain` keeps its meaning.** `Domain` is the substrate's fan-out scoping
form — and the identity resolver's live outbound request uses it — so it is **not**
re-purposed here. This document adds one new recipient variant instead of redefining an
existing one, because a Layer-B wire variant's _meaning_ is a compatibility surface at least
as much as its index is. What this document does change is **one use** of `Domain`: the
identity resolver's hop request moves from `RecipientRef::Domain(hop_did)` to
`RecipientRef::Named(hop_did)`, because RFC-0875's Rule G5.14 requires the resolver's
outbound request to be addressed with a form the receiver admits, and RFC-0875's recipient
rule admits `Named` only through this document (§Implementation Phases, Phase 2).

**A `Broadcast` is refused, and no policy is needed to refuse it.** The recipient rule is
single and fail-closed: `Direct(this node's node id)`, or `Named(this node's own canonical
DID)` on a request; every other form — including `Domain` and `Broadcast` — is refused with
`ProtocolError::InvalidRecipient`. The resolver's chain response carries
`RecipientRef::Broadcast` in the fixture, but the transport correlates that reply by the
request's envelope id and delivers it to the awaiting caller; it never reaches the node's
envelope path (RFC-0875 §Alternatives Considered), so this document's recipient rule does not
admit it and no policy is required for it.

## Dependencies

**Requires:**

- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope this rule governs
- RFC-0872 (Networking): Specialized Node Identity and Response Envelope — the recipient-form
  table this document extends and the response rule this document leaves alone
- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — the identity
  form, and the indistinguishability rule that governs the receiver's diagnostic
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the shape rules the receiver
  applies to a `Named` slot before comparing it, and the boundary decision on the legacy
  spellings that this document, as the artifact owner, makes
- RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set — the
  recipient rule this document amends (Rule G5.11), the fail-closed rule this document defers
  to (Rule G5.12), and the resolver obligation this document discharges (Rule G5.14)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical derivation

**Optional:**

- RFC-0870 (Networking): Distributed Quota Router Network — the mesh whose peer cache is the
  substrate for the sender-side resolution obligation

> **Dependency validation — a declared 2-cycle, on both edges required.** RFC-0875's
> §Dependencies lists RFC-0876 under **Requires** ("required for Phase 2 on the identity
> resolver"), and this document lists RFC-0875 under **Requires**. The union graph is
> therefore a **required 2-cycle**, which this document does not deny. BLUEPRINT §RFC
> Process rule 5 (2-Cycle Atomic Promotion) governs the coupled pair: both RFCs are reviewed
> in the same review cycle by a single board, and they either both reach Accepted in that
> cycle or both stay at Draft; asymmetry is a process defect. The reviewer board for the
> coupled pair is the maintainer review board (minimum two reviewers, per BLUEPRINT §RFC
> Acceptance Process). See §Promotion Path.
>
> **Ordering.** Because RFC-0875 is a Draft, this document's amendment to Rule G5.11 cannot
> take effect until RFC-0875 is Accepted, and the amendment text is re-verified against
> RFC-0875's accepted text before this document advances.

## 2-Cycle Atomic Promotion Tag

- **Sibling RFC:** RFC-0875
- **Cycle:** RFC-0875 and RFC-0876 were promoted from Draft to Accepted in the **same review
  cycle** (2026-11-19), as BLUEPRINT's 2-Cycle Atomic Promotion gate requires.
- **Pair-owning mission:** `missions/claimed/0875a-the-node-envelope-path-runs-the-dispatcher-check-set.md`
  (its YAML lists both RFC numbers under `depends_on` and carries the
  `pair: 2-Cycle Atomic Promotion` metadata block).
- **Shared version pin:** both RFCs' Status headers carried **v1.3** at promotion, so the
  pair's pre-commit cite validation surfaced the same pin on both sides. The pair moved
  together to v1.4 for the borsh pin, to v1.5 for RFC-0875's check 1b, and to v1.6 for
  RFC-0137's in-place amendment of RFC-0876. Both headers now carry **v1.6** and the pair
  pin agrees.

## Promotion Path

**Condition 1 — 2-cycle atomic promotion.** RFC-0876 and RFC-0875 form a **required
2-cycle**: each lists the other under **Requires**. Under **BLUEPRINT §RFC Process rule 5
(2-Cycle Atomic Promotion)**, the two RFCs are reviewed in the same RFC-review Cycle by a
single board, and they **either both reach Accepted in that Cycle, or both stay at Draft**;
asymmetry (one Accepted, the other Draft) is an explicit process defect flagged at the next
re-certification. The reviewer board that owns the coupled-pair promotion is the **maintainer
review board** (minimum two reviewers, per BLUEPRINT §RFC Acceptance Process).

**Condition 2 — the ordering inside the pair.** RFC-0876's amendment to RFC-0875's Rule
G5.11 takes effect only after the sibling's acceptance, and the amendment is re-verified
against the sibling's **accepted** text before it is applied:

1. RFC-0875 is Accepted.
2. RFC-0876's amendment to RFC-0875's Rule G5.11 is re-verified against RFC-0875's accepted
   text, and is then applied.
3. Phase 2 (the sender half, and the identity resolver's hop request) is enabled only after
   step 2.

**Condition 3 — the sibling's own obligations are not this document's.** RFC-0875's Rule
G5.14 (the resolver's outbound request) keeps its own clauses — a **finite expiry** within
the receiving node's ceiling and a **signature** authorization under the resolver's key — and
this document discharges only its **addressing** clause, by supplying the form RFC-0875 names
("the RFC-0876 form"). The expiry and authorization obligations remain RFC-0875's, and are
unchanged by this document.

## Design Goals

| Goal | Target | Metric                                                                                                                                                |
| ---- | ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | 0      | new configuration fields on the dispatcher (the canonical DID is derived, not carried)                                                                |
| G2   | 1      | new recipient variant on the wire (`Named`), and 0 changes to the meaning or encoding of the existing variants                                        |
| G3   | 0      | changes to the response rule (Rule G5.1 stands; the resolver's chain reply is correlated by the transport and never reaches the node's envelope path) |
| G4   | 1      | recipient check that accepts a named request naming this node and refuses one naming another                                                          |
| G5   | 0      | new crate dependencies                                                                                                                                |
| G6   | 1      | sender-side resolution obligation, discharged by the peer cache's canonical-DID join over **cached node ids**                                         |

## Motivation

**The gap, as the substrate's own code states it.** The dispatcher's configuration carries the
local node's id (`DispatcherConfig::node_id: Option<[u8; 32]>`,
`crates/octo-protocol/src/dispatch.rs`), and the recipient step refuses anything that is not
`RecipientRef::Direct` naming it (`crates/octo-protocol/src/dispatch.rs`):

> "An envelope that names another node — or a domain, which is a fan-out target and never
> a response target — is not for this receiver."

and the same reason is given in the configuration's own documentation
(`crates/octo-protocol/src/dispatch.rs`):

> "including a domain-addressed envelope, which is a fan-out target, never a
> response target."

The substrate's own test refuses a domain-addressed **request**
(`a_domain_addressed_envelope_is_rejected`, `crates/octo-protocol/src/dispatch.rs`) — the rule
is enforced as written; the question is whether it is right as written.

**The reason answers a question about responses, and the check is asked of requests too.**
A domain-addressed _response_ is genuinely wrong: one response would be delivered to every
node serving that domain, and each of them would believe it was the recipient. A
domain-addressed _request_ is not the same thing **if the domain names one node** — and that
is what a canonical DID is.

**The sender's half of the rule does not exist.** The 1.0 revision of this document claimed
that "the routing layer already implements this rule", citing the quota router's peer-cache
join `node_id_for_domain` (`crates/quota-router-core/src/node/mod.rs`). The citation is
accurate and the claim is **false**: the helper exists, but a repo-wide search finds only its
definition and its own unit test (`crates/quota-router-core/src/node/mod.rs`) as callers —
there is no production call site. The router's own outbound envelope uses
`RecipientRef::Broadcast` (`crates/quota-router-core/src/node/envelope_v2.rs`), and the
transport has no per-recipient path at all: `NodeTransport::request_response` walks every
healthy sender in order (`octo-transport/src/node_transport.rs`). RFC-0872's own version
history already recorded the same fact ("Phase 3's domain-form check in the router's forward
path stays open because the router has no domain-addressed forward path yet", RFC-0872
§Version History).

So a rule with only a receiver half is a rule no conforming sender can satisfy. **This
document therefore specifies both halves**, and the sender half is an implementing obligation
with its own phase and key file (Rule G5.19, §Implementation Phases Phase 2).

**What the sender's half can and cannot do — stated against the cache's real key.** The
peer cache is keyed by **node id** (`PeerCache::direct` and `PeerCache::discovered` are
`BTreeMap<RouterNodeId, PeerInfo>`, `crates/quota-router-core/src/node/mod.rs`), and the
canonical-DID join is a **forward** join over that key set: the sender derives each cached
peer's canonical DID and compares it with the named DID (`node_id_for_domain`,
`crates/quota-router-core/src/node/mod.rs`). The reverse — a node id from a canonical DID —
is not computable, because the canonical DID is a hash.

It follows that the sender's obligation resolves a name **only** to a peer whose node id the
sender already holds. The mechanism that produces that binding is the **announce**: the
announce payload carries the announcing node's node id (`RouterAnnouncePayload::node_id`,
`crates/octo-protocol/src/node.rs`), and the receiving node caches it under that node id
(`crates/quota-router-core/src/node/handler.rs`). The name is then derived from the cached
node id, locally.

So the honest statement of the benefit is this: **a peer that knows a node by name and holds
the node id it learned from that node's announce can now _address_ that peer by the name it
knows, instead of by the key it also happens to hold.** A peer that holds **only** a
canonical DID has no route: it cannot resolve the name, and under Rule G5.19 it MUST NOT
deliver the envelope. §Algorithms, Rule G5.19 states this as the resolution precondition
rather than leaving it to be discovered at implementation time.

**Why `Domain` cannot be re-purposed.** The fan-out reading of `RecipientRef::Domain` is the
variant's meaning, and it is used live:

- The identity resolver's backend builds `RecipientRef::Domain(WireDid(hop_did))` for its
  outbound request, and its own comment says the slot "scopes the **fan-out** to nodes
  serving the hop's domain (mesh narrows to the relevant subset) … Domain-scoping reduces
  the routing-layer attack surface" (`crates/octo-identity-resolver-node/src/backend.rs`).
- The resolver's own test asserts it: "Domain recipient MUST scope fan-out to the queried
  hop's DID" (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs`).
- RFC-0872 states the fan-out meaning in its own normative text and defers domain
  governance: "Addressing a domain — none" (RFC-0872 §Roles and Authorities).

Re-purposing `Domain` would silently turn a **security-motivated scoping device** into a
single-node address, in a live protocol, with an attacker-supplied value in the only
production use of the slot (`hop_did` comes straight from the requester's chain payload,
`crates/octo-ident/src/resolver_backend.rs`). This document does not do that. It adds a
**distinct** recipient form and leaves `Domain`'s meaning alone (§Alternatives Considered).

**But the resolver's own use of it changes — because the sibling requires it.** RFC-0875's
Rule G5.14 states that the resolver's outbound request "MUST be addressed with a form the
receiver admits: `RecipientRef::Direct(hop node id)` when the hop's node id is known, and
the RFC-0876 form when only the hop's canonical DID is known", and RFC-0875 records that the
current `Domain`-addressed request "is refused **twice** by the receiving node — at check 3,
because `u64::MAX` exceeds any TTL ceiling, and at check 6, because a `Domain` recipient is
refused by the single recipient rule" (RFC-0875 §Algorithms, Rule G5.14). The variant keeps
its meaning; the resolver stops using it for that one request and uses `Named` instead
(§Implementation Phases, Phase 2). That is a change of **use**, not of **meaning**.

**Why a peer that knows only a canonical DID cannot address a node.** The node id _is_ the
public key: `pub struct NodeId(pub [u8; 32])` (`crates/octo-protocol/src/node.rs`), and
`node_id_from_signature_did` returns exactly those key bytes
(`crates/octo-protocol/src/node.rs`). The canonical DID is the identity form RFC-0873 elected,
and it is a **hash** of that key — RFC-0010 §Algorithms, implemented by
`CanonicalCodec::mint` (`crates/octo-ident/src/lib.rs`). So the node id cannot be recovered
from the canonical DID; `node_id_from_canonical_did` says so in as many words
(`crates/octo-protocol/src/node.rs`). A peer that knows a node only as its canonical DID (RFC-0010 §Algorithms `mint`)
has no way to produce the
`RecipientRef::Direct([u8; 32])` the dispatcher requires. The only DID-shaped recipient in
the wire form is `RecipientRef::Domain`, and the dispatcher refuses it.

**The result is a hole in the addressing vocabulary, not a rule.** The substrate can address a
request by node id, and can name a node by DID, but cannot do both at once. The wallet hit
the hole, documented it, and worked around it — and its workaround is a **second
implementation** of a rule the substrate should own:

> "**A request may name us by our canonical DID.** This is the wallet's own divergence
> and it is deliberate … A peer of the substrate proper would be refused by the substrate's
> dispatcher for the same envelope."
> — the wallet's review response, §3

**Why the response rule must not move with it.** A response has one answer and one
recipient, and the substrate's own rule (RFC-0872 Rule G5.1) addresses it to the requester's
node id. This document does not touch that direction. Two facts are recorded so that the
argument is not read as stronger than it is:

1. **The resolver's chain response carries `Broadcast`, and it does not reach a node's
   envelope path.** The chain-response fixtures build `RecipientRef::Broadcast`
   (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs`), but the transport
   correlates that reply by the request's envelope id and delivers it to the awaiting caller;
   it never reaches `handle_envelope` (`octo-transport/src/request_response.rs`; RFC-0875
   §Alternatives Considered). The recipient rule therefore does not admit it, and no policy
   is required for it.
2. **The tree's one production requester does not send a signature-form `from_did`.** The
   resolver's backend builds a **canonical** placeholder `from_did` from the envelope id
   (`crates/octo-identity-resolver-node/src/backend.rs`), so the A4 reverse would decode hash
   bytes as a key and return a node id that is **not** the requester's. The resolver instead
   correlates its reply by `from_did == hop_did`
   (`crates/octo-identity-resolver-node/src/backend.rs`). This is a **pre-existing defect**,
   not a consequence of this document; it is recorded in §Implicit Assumptions Audit and
   §Future Work, and this document neither fixes nor depends on it.

What this document therefore claims about the response direction is only this: **the named
form is not available for responses, and the response's own addressing rules are unchanged.**

## Roles and Authorities

No authority is granted or revoked by this document. The roles below are the ones the
envelope already has, plus the one the new recipient form introduces.

| Role            | Identifier                                     | Authority Scope                                                                | Lifecycle | Source/Ref                      |
| --------------- | ---------------------------------------------- | ------------------------------------------------------------------------------ | --------- | ------------------------------- |
| Requester       | the holder of the sending key                  | none granted by this RFC; may address a request to a recipient it names        | stateless | RFC-0872 §Roles and Authorities |
| Receiver        | the node whose canonical DID the request names | none granted; accepts the request as addressed to itself                       | stateless | RFC-0872 §Roles and Authorities |
| Responder       | the node that answers                          | none granted; answers a `Direct`-addressed response to the requester's node id | stateless | RFC-0872 Rule G5.1              |
| Named recipient | `RecipientRef::Named(WireDid)`                 | none; a name, not an authority                                                 | stateless | this document §Data Structures  |
| Domain scope    | `RecipientRef::Domain(WireDid)`                | none; a fan-out scope, not an authority (meaning unchanged by this document)   | stateless | RFC-0872 §Roles and Authorities |

**Out-of-scope roles.** The **peer table** — the substrate's `$OCTO_HOME/mesh/peers.toml` — is
out of scope. It records an operator's claim about a peer's endpoint (`PeerRecord` carries a
`peer_did` and an endpoint URI, `crates/octo-mesh/src/peer_record.rs`), and the rule this
document defines says nothing about whether a peer is who it claims to be. The alternative
proposal below (a peer record carrying the node id beside the canonical DID) would change the
table's schema, and is a separate question, sized in §Alternatives Considered.

## Specification

### System Architecture

```mermaid
graph TB
    REQ["request<br/>to_node_id = Named(canonical DID)"] --> KIND{"is_response_kind(payload_kind)?"}
    KIND -->|"yes (a response)"| NO["Err(InvalidRecipient)"]
    KIND -->|"no (a request)"| DISP["dispatcher: recipient step"]
    DISP --> DERIVE["derive this node's canonical DID<br/>from its own node id"]
    DERIVE --> CMP{"named DID == my canonical DID?<br/>(raw bytes, no canonicalization)"}
    CMP -->|yes| OK["dispatch"]
    CMP -->|no| NO
    RESP["response<br/>to_node_id = Direct(requester's node id)"] --> DISP
    DISP --> DIRECT{"direct == my node id?"}
    DIRECT -->|yes| OK
    DIRECT -->|no| NO
    DOM["Domain(...)<br/>fan-out scope — meaning unchanged,<br/>refused by the recipient check"] --> NO
    BC["Broadcast<br/>refused — the rule is single and fail-closed"] --> NO
    NOID["node id unknown<br/>refuse every inbound envelope<br/>(RFC-0875 Rule G5.12)"] --> NO
```

The request/response split is drawn **before** the comparison: the `Named` branch is a
**request-only** branch, and the predicate that decides it is
`octo_protocol::payload_kind::is_response_kind` (`crates/octo-protocol/src/payload_kind.rs`),
which the dispatcher already calls a few lines below the recipient check
(`crates/octo-protocol/src/dispatch.rs`).

### Data Structures

**One new wire variant.** No other wire type changes.

```rust
pub enum RecipientRef {
    Direct([u8; 32]),
    Domain(WireDid),
    Broadcast,
    /// The one node whose canonical DID is this value.
    ///
    /// **Form (RFC-0873 Rule F1):** the canonical DID — the RFC-0010
    /// identity form (RFC-0010 §Algorithms `mint`). A `Named` slot names **one node**, by that
    /// node's canonical DID; it is not a fan-out scope and it is not a
    /// governance domain.
    ///
    /// A `Named` slot is an identity field: the receiver compares it with its
    /// own canonical DID and never records it as an identity it has not
    /// verified (RFC-0873 Rule F8).
    Named(WireDid),
}
```

**The borsh variant indices are safe, and the conditions are stated.** Borsh's **derive**
(the `borsh-derive` crate, resolved at 1.6.x) encodes an enum variant as its
**declaration index** unless the variant carries an explicit `#[borsh(discriminant = …)]`
attribute; `RecipientRef` carries no discriminant and no borsh attribute
(`crates/octo-protocol/src/recipient.rs`), so appending `Named` gives it index `3` and leaves
`Direct` = `0`, `Domain` = `1` and `Broadcast` = `2` byte-identical. Two conditions are
load-bearing and are therefore **requirements of this document**: the new variant MUST be
**appended last**, and no `#[borsh(discriminant = …)]` attribute may ever be added to
`RecipientRef` — either would renumber the existing variants. The `borsh` runtime crate is
pinned separately (`borsh = "=1.6.0"`, `crates/octo-protocol/Cargo.toml`), and the pin
moved from 1.5.0 to 1.6.0 on 2026-11-29 with byte-exact evidence: the phase-1 fixture was
written under 1.5.0 and is unchanged, the suite recomputes the bytes under 1.6.0, and they
match byte for byte. The derive's encoding did not move, so the two conditions above are
exactly as they were.

**Old readers fail closed on the new variant.** A reader built before this document
deserializes variant index `3` as an unknown variant and returns a decode error — it does
**not** fall back to any existing variant and does **not** mis-deliver the envelope. This is
the compatibility cost of this design and it is deliberate: a one-sided rollout produces
_delivery failure_ (the old reader refuses the envelope) and never _mis-delivery_. The
alternative — re-purposing `Domain` — has the opposite property: an old reader accepts a
`Domain` slot under the **new** meaning and delivers it to a node that the sender did not
name. That asymmetry is why this document adds a variant instead of redefining one
(§Alternatives Considered).

**Which forms the `Named` slot admits, and what a receiver does with each.** The slot is an
identity field, so RFC-0873 Rule F1 admits exactly one form — the canonical DID — and
RFC-0874's shape rules tell the receiver which shape it is looking at. RFC-0874's amended
Rule F3 assigns the accept-or-refuse decision for a retired spelling **at the boundary, to
the artifact owner**; **this document is that owner for the envelope path**, and its decision
is recorded in the table below.

| Shape in the slot                                                                                                     | Detectable?                                                                      | What the receiver does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The retired base32 spelling (`did:octo:b` + 52 base32-lowercase-no-padding characters, terminal character `a` or `q`) | yes — by shape (RFC-0874 §A2)                                                    | **Refuse** with `ProtocolError::InvalidRecipient` before any comparison, and the diagnostic **names the retired form**: the vocabulary's own retired-form error is `DidError::LegacyFormExpired` (RFC-0874 §Error Handling; `crates/octo-ident/src/lib.rs`), which `parse_identity_did` returns for exactly this shape (`crates/octo-ident/src/did_forms.rs`). No new error variant is needed and none is proposed                                                                                                                                                                                                                                                                                                                   |
| The legacy hex forms (`did:octo:0x<64 hex>` / `did:octo:<64 hex>`)                                                    | yes — by shape (RFC-0874 §A2)                                                    | **Refuse.** The vocabulary **reads** these forms — `parse_identity_did` returns the canonical DID of the hex key (`crates/octo-ident/src/did_forms.rs`) — but this boundary is **migrated**, so RFC-0874's amended Rule F3 requires the artifact owner to reject the retired spelling with a diagnostic that names it. The comparison is performed on the **raw slot bytes**, before any canonicalization, so a legacy-hex spelling never compares equal to the receiver's canonical DID; the receiver **MUST NOT** canonicalize the slot before the comparison. The diagnostic is the artifact owner's own (`ProtocolError::InvalidRecipient`), because the vocabulary's `LegacyFormExpired` names the retired **base32** form only |
| The canonical form and the signature form                                                                             | **no** — they are syntactically identical (`crates/octo-ident/src/did_forms.rs`) | Compare the slot's **raw bytes** with the ASCII bytes of the receiver's **own canonical DID**. Equal → accept (Rule G5.18). Not equal → refuse with a **shape-agnostic mismatch** that names only the expected canonical DID (RFC-0873 Rule F8). The receiver **MUST NOT** claim to know which of the two forms it was given                                                                                                                                                                                                                                                                                                                                                                                                         |

Three consequences follow, and the RFC states them because the substrate's code is what
makes them true:

1. **A signature-form `Named` slot is refused, and the refusal cannot name the form.** The
   signature form carries the key and the canonical form carries a hash of it, so the two
   never compare equal for one key (`crates/octo-ident/src/did_forms.rs`). But the bytes are
   identical in shape, so the receiver's only truthful diagnostic is the shape-agnostic
   mismatch of RFC-0873 Rule F8 — it names the **expected canonical DID** and stops there.
2. **The tree's retired-form diagnostic already exists and already names the retired form.**
   `parse_identity_did` refuses the retired base32 spelling with `DidError::LegacyFormExpired`
   (`crates/octo-ident/src/did_forms.rs`), and that variant's own documentation says it lets
   "a caller tell a retired form from a malformed string"
   (`crates/octo-ident/src/lib.rs`). RFC-0874's error table records the same mapping: the
   retired base32 spelling is the **only** input that yields `LegacyFormExpired`, and a
   legacy hex form at a migrated boundary takes "the artifact owner's own diagnostic". A
   receiver therefore has everything it needs today, and this document adds no error variant
   and no dependency on a future one.
3. **The receiver never records what it cannot verify.** A `Named` value that is refused, or
   that is read but not matched, is not written to any identity field (RFC-0873 Rule F8).

**The dispatcher's configuration, before and after this document.** Today's
`DispatcherConfig` (unchanged by this document except for its documentation):

```rust
pub struct DispatcherConfig {
    pub max_ttl_secs: u64,
    pub served_kinds: Vec<PayloadKindId>,
    /// This node's own node id, when the dispatcher knows it.
    ///
    /// [TODAY's text:] RFC-0872 Rule G5.1: a response is addressed to
    /// `RecipientRef::Direct` of the requester's node id … the dispatcher
    /// rejects any envelope whose recipient is not `RecipientRef::Direct(this
    /// node's id)` — including a domain-addressed envelope, which is a
    /// fan-out target, never a response target.
    ///
    /// `None` means "no recipient check" (the pre-RFC-0872 behaviour).
    pub node_id: Option<[u8; 32]>,
}
```

After this document's amendment (the **only** change is the documentation; **no** field is
added and none is removed):

```rust
pub struct DispatcherConfig {
    pub max_ttl_secs: u64,
    pub served_kinds: Vec<PayloadKindId>,
    /// This node's own node id, when the dispatcher knows it.
    ///
    /// The node id IS the node's public key, so the node's canonical DID is
    /// a pure function of it: `canonical_did_from_key(node_id)`. The
    /// dispatcher derives its canonical DID and carries no second field for
    /// it — a second statement of "who am I" could disagree with the first.
    ///
    /// With this field set, the dispatcher rejects any envelope whose
    /// recipient is not `RecipientRef::Direct(this node's id)` or
    /// `RecipientRef::Named(this node's own canonical DID)` on a request; a
    /// request addressed to a `Named` slot naming another node, a `Domain`,
    /// and a `Broadcast` are all refused with `ProtocolError::InvalidRecipient`
    /// (RFC-0876 Rule G5.18, RFC-0875 Rule G5.11 as amended by RFC-0876
    /// Rule G5.20).
    ///
    /// `None` means "no recipient check" (the pre-RFC-0872 behaviour).
    pub node_id: Option<[u8; 32]>,
}
```

### Algorithms

#### Rule G5.18 (new) — the named request recipient

> **Rule G5.18 (named request recipient).** A **request** MAY be addressed to
> `RecipientRef::Named(did)`, where `did` is the recipient's **canonical DID** (RFC-0010
> §Algorithms). A receiver MUST accept such a request when `did` equals its own canonical
> DID **and** the envelope's payload kind is **not** a response kind, and MUST refuse it
> otherwise with `ProtocolError::InvalidRecipient`.
>
> The comparison is performed on the **raw bytes** of the slot, against the ASCII bytes of
> the receiver's own canonical DID, **before any canonicalization**. A receiver MUST NOT
> canonicalize the slot before the comparison: a canonicalizing comparison would accept a
> legacy-hex spelling as an alias for the canonical DID, which RFC-0874's amended Rule F3
> forbids at a migrated boundary. A receiver MUST refuse a retired spelling **before** any
> comparison, with a diagnostic that names the retired form — `DidError::LegacyFormExpired`
> for the retired base32 spelling, and the artifact owner's own diagnostic for the legacy hex
> forms (RFC-0874 §Error Handling, §Data Structures).
>
> The named form applies to a **request** only. A **response** MUST NOT be addressed to
> `RecipientRef::Named`: a receiver MUST refuse a `Named`-addressed response with
> `ProtocolError::InvalidRecipient`. A response is addressed to `RecipientRef::Direct` of the
> requester's node id (Rule G5.1). This document does not change that.
>
> `RecipientRef::Domain` is **unchanged** by this document: it remains a fan-out scope, and
> the recipient check refuses it.
>
> **The response-kind registry is part of this rule.** The request-only limit above is
> enforced by `is_response_kind` (`crates/octo-protocol/src/payload_kind.rs`), which is a
> membership test over a fixed list. The payload-kind space is an additive extension
> surface, so this rule carries an **obligation on the registry**: a response kind added to
> the substrate MUST be added to the response-kind registry in the same change, and a
> deployment's served-kind set MUST be intersected with the response-kind registry at the
> recipient step. A `Named`-addressed envelope of a response kind that is missing from the
> registry would otherwise be admitted. §Implicit Assumptions Audit A16 records the
> assumption.

#### Rule G5.19 (new) — the sender's resolution obligation

> **Rule G5.19 (sender-side resolution).** A sender that addresses an envelope to
> `RecipientRef::Named(did)` MUST deliver that envelope to the node whose canonical DID is
> `did`, and to no other node. If the sender cannot resolve `did` to a node it knows, it MUST
> NOT deliver the envelope.
>
> **The resolution precondition.** Resolution succeeds only for a peer whose **node id** the
> sender holds — in practice, a peer whose announcement the sender has seen, because the
> announce payload carries the announcing node's node id and the canonical DID of a node id is
> derived locally. The resolution is therefore the forward join the peer cache already offers:
> the cache holds node ids, and the canonical DID of a node id is derived locally
> (`canonical_did_from_key`), so the join runs in the forward direction — the sender derives
> each cached peer's canonical DID and compares it with `did`. The reverse (node id from a
> canonical DID) is not computable and MUST NOT be attempted.
>
> **The honest limitation.** A sender that holds **only** a canonical DID has no route: it
> cannot resolve the name, and it MUST NOT deliver the envelope. This rule therefore does
> **not** give a name-only peer the ability to reach a node; what it gives is the ability to
> **address** a peer the sender already knows by node id, by the name the sender also knows.
> The announce carries the binding from a name to a node id.
>
> The envelope's `to_node_id` field is **not** rewritten on the wire: the resolution is a
> delivery decision, not a re-addressing.

#### Rule G5.20 (amended) — RFC-0875's recipient rule, as amended

RFC-0875's Rule G5.11 is the recipient rule; it is **single and fail-closed**, and this
document amends it to admit the named request form. RFC-0875 has **no** recipient policy: the
`RecipientPolicy` enum its revision 1.0 proposed was rejected, and there is no such type in
the tree.

> **Rule G5.20 (recipient rule, amended — RFC-0875's Rule G5.11).** The recipient of an
> inbound envelope MUST be `RecipientRef::Direct(the receiver's node id)`, compared as **32
> raw bytes**, **or** `RecipientRef::Named(the receiver's own canonical DID)` on a **request**
> (Rule G5.18), compared as raw bytes against the receiver's own canonical DID. Every other
> recipient form — including any other `Direct`, a `Domain`, a `Broadcast`, and a `Named`
> slot naming another node — MUST be refused with `ProtocolError::InvalidRecipient`.
>
> The rule has **no policy dimension**: there is no `Strict` and no `Relay`, and no
> configuration selects between them. Every form other than the two above is refused.

#### The recipient step (amended)

```text
if local_node_id is known:                       # else: RFC-0875 Rule G5.12, below
    is_response = is_response_kind(envelope.payload_kind)   # G5.18's role gate
    match envelope.to_node_id:
        Direct(target) if target == local_node_id           -> accept
        Direct(target)                                      -> Err(InvalidRecipient)
        Named(did) if not is_response
                     and did.as_str() == canonical_did_of(local_node_id) -> accept   # G5.18
        Named(did)                                          -> Err(InvalidRecipient)
        Domain(did)                                         -> Err(InvalidRecipient)   # unchanged
        Broadcast                                           -> Err(InvalidRecipient)   # G5.20
else:
    # No node id configured: RFC-0875's Rule G5.12 applies — fail closed.
    Err(InvalidRecipient)
```

**The role gate is load-bearing.** Without the `not is_response` conjunct the algorithm would
accept a `Named`-addressed response, which contradicts Rule G5.18's own text and TV-0876-3.
The information needed is present at the recipient step: the payload-kind registry exposes
`is_response_kind` (`crates/octo-protocol/src/payload_kind.rs`), and the dispatcher already
uses it a few lines below the recipient check for the response-authorization rule.

**Which forms the comparison sees.** The comparison is on the **raw slot bytes**, before any
canonicalization, and the receiver parses the slot **only** to detect the retired base32
shape — never to canonicalize it. The retired base32 spelling is refused **by name** (the
retired form), the legacy hex spellings are refused because they are retired spellings at a
migrated boundary and never compare equal, and the canonical/signature pair is compared by
byte equality with a **shape-agnostic** mismatch on inequality (RFC-0873 Rule F8). A
signature-form slot is therefore refused — as a mismatch, not as a named form.

**Why the canonical DID is derived and not configured.** The node id is the public key
(`crates/octo-protocol/src/node.rs`), and the canonical DID is `canonical_did_from_key(node_id)`
— the substrate's own producer (`crates/octo-ident/src/did_forms.rs`). A configuration field
would be a second statement of "who am I" that could disagree with the first, and a node whose
configured canonical DID differed from the canonical DID of its own node id would accept
requests addressed to a DID that is not its own — the exact confusion the rule exists to
remove. The derivation is **the codec's mint** (RFC-0010 §Algorithms `mint`), computed once per
dispatcher.

**The no-node-id case.** RFC-0875's **Rule G5.12** governs it, and this document defers to it
without amendment: a receiver that has **no node id MUST refuse every inbound envelope** with
`ProtocolError::InvalidRecipient`, and MUST report the misconfiguration at construction
(RFC-0875). The `Named` branch is therefore **never reached** in that state: a node that
cannot derive its own canonical DID has nothing to compare a `Named` slot against, and the
fail-closed answer is the correct one. This document does not amend Rule G5.12, and it does
not re-introduce the pre-RFC-0872 "no recipient check" behaviour.

**`Domain` and `is_fanout()` are unchanged.** The recipient type's documentation says a
domain is "any node serving the given DID's domain (fan-out)"
(`crates/octo-protocol/src/recipient.rs`) and `RecipientRef::is_fanout()` reports a domain as
a fan-out (`crates/octo-protocol/src/recipient.rs`). Both are **correct** under this
document, because `Domain` keeps its fan-out meaning. `is_fanout()` is **not** changed and
has no production caller to break — a repo-wide search finds only its definition and its own
unit test — so the Layer-B additive-only rule is not what keeps it; its meaning is simply
still true. This document adds one additive accessor, `RecipientRef::is_named()`, which
reports whether the recipient is the `Named` variant.

### Lifecycle Requirements

No state machine: the recipient check is a stateless comparison, and this RFC introduces no
stateful actor.

| Actor      | State                   | Transition | Trigger       | Deterministic | Side effect                         |
| ---------- | ----------------------- | ---------- | ------------- | ------------- | ----------------------------------- |
| Dispatcher | node id known / unknown | unchanged  | configuration | yes           | none                                |
| Sender     | none added              | —          | —             | yes           | delivery decision only (Rule G5.19) |

### Determinism Requirements

The receiver's check is a pure function of the envelope and of the dispatcher's own node id:
one string comparison against one derived DID. No clock, no randomness, no IO. The derived
canonical DID is deterministic under RFC-0010's derivation, so two nodes with the same key
derive the same name — which is what makes the comparison meaningful.

The sender's resolution is a pure function of the sender's peer cache and of the envelope:
the cache's node ids are enumerated, each one's canonical DID is derived, and the first match
wins. Two senders with the same cache contents and the same envelope resolve the same way.
A cache that changes between two resolutions may resolve differently — which is why the
sender's cache is an input to the decision and not a hidden state.

### RFC-0008 Execution Class Mapping

| Operation                        | Class     | Rationale                                                              |
| -------------------------------- | --------- | ---------------------------------------------------------------------- |
| Deriving the local canonical DID | A         | the codec's mint (RFC-0010 §Algorithms `mint`) — pure, no IO, no clock |
| The recipient check              | A         | one string comparison                                                  |
| The sender's resolution          | A         | one derived DID per cached peer, compared against the named DID        |
| The dispatch as a whole          | unchanged | the dispatcher's class is unaffected by this rule                      |

### Error Handling

| Condition                                     | Error                             | Notes                                                                                                                                                                                                            |
| --------------------------------------------- | --------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A `Named` slot naming another node            | `ProtocolError::InvalidRecipient` | the same error and the same variant as today's refusal                                                                                                                                                           |
| A `Named`-addressed **response**              | `ProtocolError::InvalidRecipient` | the named form is request-only (Rule G5.18)                                                                                                                                                                      |
| A `Named` slot in the retired base32 spelling | `ProtocolError::InvalidRecipient` | the diagnostic **names the retired form** — the vocabulary's `DidError::LegacyFormExpired` (RFC-0874 §Error Handling; `crates/octo-ident/src/lib.rs`), which `parse_identity_did` already returns for that shape |
| A `Named` slot in a legacy hex spelling       | `ProtocolError::InvalidRecipient` | the artifact owner's own diagnostic: this boundary is migrated, and the legacy hex forms are **read** by the vocabulary but refused here (RFC-0874's amended Rule F3)                                            |
| A `Named` slot in the signature form          | `ProtocolError::InvalidRecipient` | a **shape-agnostic** mismatch; the diagnostic names the expected canonical DID and does **not** name a form (RFC-0873 Rule F8)                                                                                   |
| A `Direct` recipient that is not this node    | `ProtocolError::InvalidRecipient` | unchanged                                                                                                                                                                                                        |
| A `Domain` recipient                          | `ProtocolError::InvalidRecipient` | unchanged — a fan-out scope is not this receiver's business                                                                                                                                                      |
| A `Broadcast` recipient                       | `ProtocolError::InvalidRecipient` | the recipient rule is single and fail-closed (RFC-0875's Rule G5.11 as amended by Rule G5.20)                                                                                                                    |
| A receiver with **no node id**                | `ProtocolError::InvalidRecipient` | every inbound envelope is refused (RFC-0875 Rule G5.12); the misconfiguration is reported at construction                                                                                                        |
| A `Named` slot naming this node, on a request | none — accepted                   | the new case                                                                                                                                                                                                     |

No new error variant. A caller that handles `InvalidRecipient` keeps working. The diagnostic
for a refused `Named` slot names the **expected canonical DID** and does **not** name a form
(RFC-0873 Rule F8): the receiver cannot tell the canonical form from the signature form, and
naming the form it did not see would be a false statement. The value seen is **not**
interpolated verbatim into the diagnostic — it is truncated to a bounded prefix, because the
slot's contents are attacker-supplied and an unbounded echo is a log-injection and
memory-growth surface.

## Performance Targets

| Operation                        | Target                          | Rationale                                                                       |
| -------------------------------- | ------------------------------- | ------------------------------------------------------------------------------- |
| Deriving the local canonical DID | once per dispatcher (cached)    | the codec's mint (RFC-0010 §Algorithms `mint`)                                  |
| The recipient check              | one string comparison           | as today                                                                        |
| The sender's resolution          | one derived DID per cached peer | the peer cache is small; the join is the same one the peer cache already offers |

No measurable change to the dispatch path.

## Implicit Assumptions Audit

| Assumption                                                                                                                                  | Where Relied Upon                                                       | Blast Radius if False                                                                          | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A1 — The node id is the node's public key, so the canonical DID is derivable from it                                                        | §Motivation, §Algorithms, §Data Structures, TV-0876-5                   | high — the whole rule depends on it                                                            | verified: `crates/octo-protocol/src/node.rs` (`NodeId(pub [u8; 32])`) and `node_id_from_signature_did`; the derivation is the substrate's own producer (`crates/octo-ident/src/did_forms.rs`)                                                                                                                                                                                                                                             |
| A2 — A `Named` slot carries the **canonical** DID, and a value in the signature form is refused                                             | §Data Structures, §Algorithms, TV-0876-6                                | medium — a signature-form slot would not compare equal to the receiver's canonical DID         | **the refusal is real; the diagnosis is not available.** The canonical and signature forms are syntactically identical (`crates/octo-ident/src/did_forms.rs`), so the receiver reports a **shape-agnostic mismatch** (RFC-0873 Rule F8) and names only the expected canonical DID. The RFC does **not** promise a form-naming diagnostic for this pair                                                                                    |
| A3 — A `Named` slot names exactly one node, so the per-receiver comparison is enough                                                        | §Algorithms, §Security Considerations, §Adversary Analysis              | high — the rule's whole argument                                                               | the named value is a canonical DID, and two nodes cannot hold the same canonical DID except by a BLAKE3 collision; the fan-out objection is answered by the **variant**, not by the comparison (R1-3's resolution)                                                                                                                                                                                                                        |
| A4 — The request's authorization is verified independently of its recipient                                                                 | §Security Considerations                                                | high — the check must not become the only gate                                                 | unchanged: the dispatcher's authorization step still applies (RFC-0871 A6)                                                                                                                                                                                                                                                                                                                                                                |
| A5 — The peer table's contents are an operator's claim, not a verified binding                                                              | §Roles and Authorities, §Security Considerations, Rule G5.19            | medium — a table entry does not make a peer who it says it is                                  | out of scope here; Rule G5.19 resolves a **delivery** target from the sender's peer cache, and the receiver's own check still decides whether to accept                                                                                                                                                                                                                                                                                   |
| A6 — A `Named` slot's canonical DID is comparable by byte equality after the shape rules                                                    | §Data Structures, §Algorithms                                           | medium — the shape rules are what make the forms distinguishable                               | the shape rules are RFC-0874's; the canonical form has one spelling (**base58btc** — the base32 spelling is the **retired** one), so equality is byte equality on the **raw slot bytes**. The retired spellings are refused **by name** (base32) or as retired spellings at a migrated boundary (hex), never compared                                                                                                                     |
| A7 — Candidate keys are not enumerable at the node's transport                                                                              | §Security Considerations (the confirmation oracle), §Adversary Analysis | medium — the rule creates an acceptance oracle for the identity a `Named` slot names           | accepted risk: the probe is a normal request and is subject to the envelope's authorization rules and the TTL ceiling. **This document relies on no rate limiting: the node transport implements none** (`octo-transport/src/node_transport.rs`), and the TTL ceiling bounds an envelope's lifetime, not a probe rate. The residual risk is unmitigated at this layer; FW-0876-4 tracks a rate-limit or proof-of-work rule as a candidate |
| A8 — A `Domain` slot is **not** re-purposed by this document, and its fan-out meaning keeps working                                         | §Motivation, §Data Structures, §Algorithms, Rule G5.18                  | high — re-purposing it would change a live security-motivated behaviour                        | the new `Named` variant is the only new form; `Domain`'s meaning and `is_fanout()` are untouched. What changes is **one use** of it: the identity resolver's hop request moves to `Named` because RFC-0875's Rule G5.14 requires an admitted form (§Implementation Phases, Phase 2)                                                                                                                                                       |
| A9 — **Upgrade safety.** A node running the pre-amendment dispatcher refuses a `Named`-addressed request that a post-amendment node accepts | §Compatibility, Rule G5.19                                              | medium — a mixed fleet differs in _acceptance_, so a rollout in the wrong order loses requests | the failure mode is **delivery failure, never mis-delivery**: an old reader refuses the new variant's index and cannot fall back to another variant. Rolling the **receivers** first is the safe order; §Implementation Phases Phase 3 sequences it                                                                                                                                                                                       |
| A10 — **Operator trust.** The rule does not depend on an operator having configured anything new                                            | §Design Goals G1, §Algorithms                                           | low — the receiver's check runs off the node id it already holds                               | no new configuration field; the derived canonical DID is not operator-supplied, so it cannot be misconfigured                                                                                                                                                                                                                                                                                                                             |
| A11 — **Platform trust.** The rule depends on no external platform beyond the substrate's own transport                                     | §Security Considerations                                                | low                                                                                            | the check is a local comparison; the transport's own properties (TTL ceiling) are unchanged and are named as the mitigation for A7                                                                                                                                                                                                                                                                                                        |
| A12 — **Time source.** The rule reads no clock                                                                                              | §Determinism Requirements                                               | low                                                                                            | the check is a comparison; the envelope's own TTL and expiry checks (RFC-0875's check set) remain the only clock-dependent gates                                                                                                                                                                                                                                                                                                          |
| A13 — **Network partition.** A `Named`-addressed request cannot be delivered during a partition                                             | Rule G5.19, §Security Considerations                                    | low — a request is lost, not mis-delivered                                                     | the sender's obligation is "deliver to the named node or do not deliver"; a partition produces the latter. This is a liveness cost, not a safety one                                                                                                                                                                                                                                                                                      |
| A14 — **Identity stability.** A node's canonical DID changes when its key changes, so a `Named` address is bound to one key epoch           | Rule G5.18, §Security Considerations                                    | medium — a request addressed to a rotated-away DID is refused                                  | the refusal is the safe outcome (the name no longer names this node); key rotation is out of scope (RFC-0009)                                                                                                                                                                                                                                                                                                                             |
| A15 — **Resource availability.** The check consumes no resource beyond one cached string                                                    | §Performance Targets                                                    | low                                                                                            | the derived DID is computed once per dispatcher; a dispatcher that cannot hold it is a dispatcher with no node id, which refuses every inbound envelope (RFC-0875 Rule G5.12)                                                                                                                                                                                                                                                             |
| A16 — **Registry completeness.** The response-kind registry covers every response kind the substrate knows                                  | §Algorithms (Rule G5.18), §Security Considerations                      | high — a `Named`-addressed **response** of a kind missing from the registry would be admitted  | the obligation is carried by Rule G5.18: a response kind added to the substrate MUST be added to the registry in the same change, and the served-kind set MUST be intersected with the registry at the recipient step. Today the registry (`crates/octo-protocol/src/payload_kind.rs`) covers the kinds in play, including the ones named in the test vectors                                                                             |

## Security Considerations

**What the rule changes about what a peer can reach.** Before it, a peer could address a
request to a node only by node id — which requires knowing the node's public key. After it, a
peer may address a request to a node by its canonical DID — which is a **hash** of that key,
and therefore _less_ information than the key. A canonical DID is not a capability: it cannot
be used to sign, and knowing one does not reveal the key (that is the preimage resistance of
BLAKE3). The rule lets a peer that knows only a _name_ **name** a node in a request; it does
not by itself let that peer **reach** the node, because the sender's resolution is a
node-id-keyed join (Rule G5.19).

**The confirmation oracle — the cost the rule actually creates.** The relevant property is
**not** preimage resistance; it is that the acceptance decision is an **oracle**. Before this
document, a peer holding only a canonical DID could not address the node at all. After it, the
node's acceptance of `Named(canonical DID)` confirms "the node at this transport endpoint
owns the identity whose canonical DID is X". An adversary that can enumerate candidate keys
— wallet nodes with human-chosen or seeded keys, keys derived from weak entropy, a leaked key
list — can compute each candidate's canonical DID and probe the node until one is accepted,
recovering the key **by confirmation** rather than by a preimage attack. Even without a key
search, the oracle turns a _name_ into a _reachable endpoint_.

Mitigation as this document specifies it: the probe is an ordinary request and is subject to
the envelope's own authorization rules and the TTL ceiling. **This document relies on no
rate limiting: the node transport implements none** (`octo-transport/src/node_transport.rs`
contains no rate-limit or throttle logic), and the TTL ceiling bounds an envelope's
**lifetime**, not a probe **rate**. The residual risk is therefore **unmitigated at this
layer**, and this document prices it rather than pretending it away: §Implicit Assumptions
Audit A7 records the assumption that candidate keys are not enumerable at the node's
transport, and FW-0876-4 tracks a rate-limit or proof-of-work rule as a candidate for a later
document.

**The privacy dimension.** A canonical DID is a **stable pseudonym**: it links every
named-addressed request to the same identity across senders, transports and time. Addressing
by `Direct(node id)` links the same way — the key is public — so the linkage is not new. It
is, however, new for a peer that holds only names, and the RFC states it rather than assuming
it away.

**The check is a comparison, not a grant.** The receiver accepts a named request only when the
named DID equals **its own** canonical DID, and refuses it otherwise with the same error as
any other wrong recipient. A peer cannot make a node accept a request addressed to somebody
else. The fan-out risk that motivated the original refusal is absent because the named form
is a **distinct variant**, not because the comparison is clever.

**The name carries no authority.** RFC-0872 §Roles and Authorities is explicit that
"Addressing a domain — none"; the same holds for `Named`. A name is not a capability, a
grant, or a proof of identity: it is a **routing label**. The envelope's authorization is
verified by the dispatcher's own step (RFC-0871 A6), unchanged, and the peer table's
`trust_level` remains an operator's claim about an endpoint rather than a verified binding.

**The sender is still authenticated by the envelope's own rules.** Addressing a request to a
node is not authorization to act as the requester. The recipient check answers "is this
envelope for me", and never "is this envelope authorized".

**The response direction is deliberately unchanged, and what this document does _not_ claim
about it.** RFC-0872 Rule G5.1 addresses a response to `RecipientRef::Direct` of the
requester's node id, recovered from the request's signature-form `from_did` by the A4 reverse
rule. This document does not touch that rule, and does not extend the named form to
responses. Two facts are recorded so that the argument is not read as stronger than it is:

1. **The resolver's chain response carries `RecipientRef::Broadcast`, and it never reaches a
   node's envelope path.** The chain-response fixtures build it that way
   (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs`), but the transport
   correlates the reply by the request's envelope id and delivers it to the awaiting caller;
   it never reaches `handle_envelope` (`octo-transport/src/request_response.rs`; RFC-0875
   §Alternatives Considered). The recipient rule therefore does not admit it, and no policy is
   required for it.
2. **The tree's one production requester does not send a signature-form `from_did`.** The
   resolver's backend builds a **canonical** placeholder `from_did` from the envelope id
   (`crates/octo-identity-resolver-node/src/backend.rs`), so the A4 reverse would decode hash
   bytes as a key and return a node id that is **not** the requester's. The resolver instead
   correlates its reply by `from_did == hop_did`
   (`crates/octo-identity-resolver-node/src/backend.rs`). This is a **pre-existing defect**,
   not a consequence of this document; it is recorded in §Implicit Assumptions Audit and
   §Future Work, and this document neither fixes nor depends on it.

What this document therefore claims about the response direction is only this: **the named
form is not available for responses, and the response's own addressing rules are unchanged.**

**The residual risk.** Two things remain, and they are priced rather than dismissed. (i)
**The confirmation oracle**: the acceptance decision confirms the identity behind an endpoint,
and this document adds no anti-enumeration mechanism and no rate limit (§Security
Considerations, A7, FW-0876-4). (ii) **A receiver with no node id configured refuses every
inbound envelope**, because RFC-0875's Rule G5.12 is fail-closed and this document defers to
it: that is a liveness cost for a misconfigured node, and the misconfiguration is reported at
construction. It is **not** an acceptance risk — a node that cannot compare a `Named` slot
admits nothing.

## Adversarial Review

Multi-round adversarial review per BLUEPRINT §Adversarial Review Process. Rounds are
recorded in `docs/reviews/`, and the final summary lands in §Version History.

| Round | Findings | CRITICAL | HIGH | MEDIUM | LOW | Outcome                                                                                                                   |
| ----- | -------- | -------- | ---- | ------ | --- | ------------------------------------------------------------------------------------------------------------------------- |
| 1     | 18       | 2        | 4    | 6      | 6   | 12 closed in revision 1.1; the other 6 were re-verified as **partially closed** in round 2 and are closed in revision 1.2 |
| 2     | 15 new   | 2        | 4    | 4      | 5   | all closed in revision 1.2 (see the closure table below)                                                                  |

**The counts, stated honestly.** The round-1 artifact carries **18** finding IDs
(`R1-1` … `R1-18`); its own tally says "19" because `R1-17` is counted twice. Revision 1.1's
Status header and Version History repeated that "19" and claimed "all closed"; revision 1.2
uses the count of findings that exist and states the six partial closures. The severity split
of the 18 round-1 findings is 2 CRITICAL, 4 HIGH, 6 MEDIUM, 6 LOW.

### Round 1 — finding closure

The round-1 artifact is `docs/reviews/rfc-0876-adversarial-review-r1.md`. Every code claim
in that artifact was re-verified against the tree before revision 1.1 was written; where the
artifact and the code disagree, the code governs and the disagreement is recorded in the
finding's row. The six findings that round 2 re-verified as **partially closed** carry a
second row: what revision 1.2 changed.

| Finding | Severity | How it is closed in revision 1.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R1-1    | CRITICAL | The "the routing layer already implements this rule" premise is **withdrawn**. §Motivation now states, with evidence, that `node_id_for_domain` has no production caller, that the router's own envelope is `Broadcast`, and that the transport has no per-recipient path; the sender's half becomes **Rule G5.11**, with Phase 2 and its own key file (§Key Files to Modify). The interoperability claim in §Compatibility is qualified accordingly.                                                                                                                                                |
| R1-2    | CRITICAL | The recipient algorithm is now **role-aware**: the `Named` branch carries `not is_response_kind(...)`, using the payload-kind registry's `is_response_kind`. Rule G5.8 states the request-only limit normatively, the mermaid diagram draws the role gate before the comparison, and TV-0876-3 names the payload kind that makes the envelope a response.                                                                                                                                                                                                                                            |
| R1-3    | HIGH     | **Option (b) is taken**: `RecipientRef::Domain` keeps its fan-out meaning, and a **new** variant `RecipientRef::Named(WireDid)` carries "the one node named by this canonical DID". §Motivation and §Data Structures record the live fan-out use (the resolver's backend and its test), §Alternatives Considered re-weighs the new-variant option against re-purposing an existing variant, and the borsh-index safety argument is in §Data Structures. §Implicit Assumptions Audit A8 tracks it.                                                                                                    |
| R1-4    | HIGH     | §Data Structures now states **precisely** which shapes the slot admits and what the receiver does with each: the retired base32 and legacy hex spellings are refused **by name** (RFC-0873 Rule F3, RFC-0874 Rule F3 — with the tree's current generic `UnrecognizedShape` diagnostic disclosed as not yet meeting that obligation), and the canonical/signature pair is refused as a **shape-agnostic mismatch** (RFC-0873 Rule F8). A2 is re-scoped, TV-0876-6 is re-worded, and the "base32 alphabet" confusion is removed (the canonical form is **base58btc**; base32 is the retired spelling). |
| R1-5    | HIGH     | The "responses stay `Direct`" premise is corrected: §Summary, Rule G5.8, §Security Considerations and §Compatibility now say the resolver's chain response is `Broadcast` (RFC-0875's `Relay` policy) and that this document changes neither that nor Rule G5.1. The resolver's placeholder `from_did` is recorded as a **pre-existing defect** (not a consequence of this document), with its blast radius in §Security Considerations and §Future Work. The adversarial analysis no longer relies on "the requester's node id recovered from the request".                                         |
| R1-6    | MEDIUM   | The "would break its callers" claim is **removed** — `is_fanout()` has no production caller, and it is retained because its meaning is still **true** under this document (`Domain` keeps the fan-out meaning). `is_named()` is added as an additive accessor.                                                                                                                                                                                                                                                                                                                                       |
| R1-7    | HIGH     | §Security Considerations gains **"The confirmation oracle"** — who decides acceptance (the receiver's dispatcher, against its own canonical DID, its recipient policy, the envelope's payload kind and the envelope's own authorization rules) and against what — plus the key-enumeration attack, the mitigation that exists (authorization rules, TTL ceiling, transport rate limits), and the explicit statement that this document adds no anti-enumeration mechanism. §Implicit Assumptions Audit A7 records the enumeration assumption; §Adversary Analysis prices the residual risk.          |
| R1-8    | MEDIUM   | §Data Structures states that a `Named` slot names **one node** by its canonical DID, that it is not a governance domain, that it carries no authority, and that the domain-governance question RFC-0872 deferred is not reopened. §Implicit Assumptions Audit A8 tracks it; §Adversary Analysis answers "What does it cost them?" accordingly.                                                                                                                                                                                                                                                       |
| R1-9    | MEDIUM   | The citations are corrected: the hash derivation is cited to **RFC-0010 §Algorithms** (implemented by `CanonicalCodec::mint`), the single canonical spelling to **RFC-0872's recipient-form table**, RFC-0873 Rule F8 is cited only for **indistinguishability**, and RFC-0874 Rule F3 only for the **retired-form boundary**. The "RFC-0873 Rule F8 is the hash property" attribution is gone.                                                                                                                                                                                                      |
| R1-10   | MEDIUM   | §Dependencies now **declares** the 2-cycle (RFC-0875 lists RFC-0876 as optional; this document lists RFC-0875 as required) and applies BLUEPRINT §RFC Process rule 5 (2-Cycle Atomic Promotion) with the reviewer board named. §Status states the ordering: RFC-0875 is a Draft, so the amendment takes effect only when RFC-0875 is Accepted, and the amendment text is re-verified against RFC-0875's accepted text before this document advances.                                                                                                                                                 |
| R1-11   | MEDIUM   | §Alternatives Considered is re-weighed: the new-variant option is **taken** (with the cost stated: an old reader refuses the new variant's index, which is a delivery failure and not a mis-delivery), and the "reuse `Domain`" row is corrected — the resolver's use of `Domain` is a **scope** supplied by the requester, not a node's name. The resolver's backend and its test are named in §Key Files to Modify as **not changed**.                                                                                                                                                             |
| R1-12   | LOW      | The mermaid diagram is split into a request branch (with the `is_response_kind` gate drawn **before** the comparison) and a response branch, and the `Domain` branch is marked as unchanged and refused.                                                                                                                                                                                                                                                                                                                                                                                             |
| R1-13   | LOW      | The `DispatcherConfig` listing is now presented as **"before"** and **"after"** this document's amendment, with today's text quoted as-is, so no reader thinks the tree already says this.                                                                                                                                                                                                                                                                                                                                                                                                           |
| R1-14   | LOW      | The derivation is described as **two BLAKE3 hashes over 32 bytes plus one base58btc encoding**, in §Algorithms, §Performance Targets and §RFC-0008 Execution Class Mapping.                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R1-15   | LOW      | G1's target is **0** new configuration fields, and RFC-0874 is added to §Dependencies with the reason (the retired-form and shape-discrimination obligations the receiver's diagnostic must honour).                                                                                                                                                                                                                                                                                                                                                                                                 |
| R1-16   | LOW      | §Implicit Assumptions Audit is restored to BLUEPRINT's four columns — Assumption, Where Relied Upon, Blast Radius if False, Mitigation / Status — and every row names where it is relied upon.                                                                                                                                                                                                                                                                                                                                                                                                       |
| R1-17   | LOW      | The audit now **considers every category** BLUEPRINT requires: operator trust (A10), platform trust (A11), time source (A12), network partition (A13), **upgrade safety** (A9), configuration (A10), identity stability (A14), resource availability (A15). A9 states that the mixed-fleet failure mode is **delivery failure, never mis-delivery**, and §Compatibility repeats the rollout-order consequence.                                                                                                                                                                                       |
| R1-18   | LOW      | §Compatibility qualifies the interoperability claim with the sender-side dependency (Rule G5.11) and adds a row for the resolver's chain protocol (`Broadcast`, unchanged) and one for the response direction (`Rule G5.1` unchanged, with the placeholder-`from_did` defect recorded as pre-existing).                                                                                                                                                                                                                                                                                              |

> **How to read this table.** It records what each round-1 finding's closure said **in
> revision 1.1**, and it is therefore a historical statement. Round 2 re-verified six of these
> closures and found them **partially closed**: the substance was addressed, but the settling
> text asserted something the tree or the sibling RFC contradicts. Those six are **superseded**
> by the corresponding row of the next table, which states how revision 1.2 closes them. The
> other twelve stand as written.

### Round 1 — the six partial closures, completed in revision 1.2

Round 2 re-verified the following six round-1 closures and found them **partially closed**:
the substance was addressed, but the settling text asserted something the tree or the sibling
RFC contradicts. Revision 1.2 closes each of them on its own terms.

| Finding | Severity | What was partial                                                                                                                                                                                                                                                                                                                                                                 | How it is closed in revision 1.2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R1-3    | HIGH     | The re-purposing was avoided and the new variant taken, but the justification was contradicted by the sibling in the same 2-cycle: RFC-0875 removed the `Relay` policy, refuses every broadcast, and its Rule G5.14 requires the resolver's outbound request to become `Direct` or "the RFC-0876 form" — while this document still listed the resolver's backend as "no change". | `Domain`'s **meaning** is untouched (still fan-out) and the new-variant decision stands. What revision 1.2 adds is the resolution of the contradiction: the resolver's hop request **moves** from `RecipientRef::Domain(hop_did)` to `RecipientRef::Named(hop_did)`, because RFC-0875's Rule G5.14 requires an admitted form and RFC-0875's recipient rule admits `Named` only through this document. §Motivation, §Implementation Phases Phase 2 and §Key Files to Modify now say so, and A8 tracks the change of **use** as distinct from the variant's **meaning**. |
| R1-4    | HIGH     | The signature/canonical pair was handled correctly, but the retired-form branch was wrong: it said `parse_identity_did` returns `UnrecognizedShape` for the retired base32 spelling and that RFC-0874's `RetiredForm` variant "is not in the tree yet". Both are false — the tree returns `DidError::LegacyFormExpired`, and RFC-0874 has landed.                                | §Data Structures, §Error Handling, TV-0876-7 and the audit now state the truth: the retired base32 spelling yields `DidError::LegacyFormExpired` (`crates/octo-ident/src/did_forms.rs`, `crates/octo-ident/src/lib.rs`), the diagnostic names the retired form **unconditionally**, no future variant is assumed, and the legacy-hex branch is made unambiguous by the raw-bytes comparison rule (see R2-4). FW-0876-5 is deleted.                                                                                                                                     |
| R1-5    | HIGH     | The `Broadcast` fact was stated, but every statement attached it to "RFC-0875's `Relay` policy" — a policy RFC-0875 v1.1 deleted — and RFC-0875 establishes that the chain response is correlated by the transport's pending map and never reaches `handle_envelope`.                                                                                                            | Every mention of the `Relay` policy is gone. The accurate statement is now used throughout: the resolver's chain response **carries** `RecipientRef::Broadcast` in the fixture, the transport correlates it by the request's envelope id, it never reaches the node's envelope path (RFC-0875), so this document's recipient rule does not admit it and **no policy is required for it**.                                                                                                                                                                              |
| R1-7    | HIGH     | The oracle analysis was there, but the mitigation it priced the risk with — "the rate limits the transport imposes" — does not exist: the node transport has no rate limiting and the TTL ceiling bounds an envelope's lifetime, not a probe rate.                                                                                                                               | §Security Considerations, A7 and §Adversary Analysis now state that **this document relies on no rate limiting**, that the node transport implements none, and that the residual risk is therefore unmitigated at this layer, with FW-0876-4 tracking a rate-limit or proof-of-work candidate.                                                                                                                                                                                                                                                                         |
| R1-10   | MEDIUM   | The ordering was stated correctly, but the 2-cycle was misdescribed: RFC-0875 lists RFC-0876 under **Requires**, not Optional, and Phase 4 scheduled an edit to a line that does not exist.                                                                                                                                                                                      | §Dependencies now describes the graph as a **required 2-cycle** (RFC-0876 requires RFC-0875, and RFC-0875 requires RFC-0876 — "required for Phase 2 on the identity resolver"). The "drops its optional reference" bullet and the matching §Key Files cell are deleted. §Promotion Path states the promotion conditions, including the board that owns the coupled-pair promotion.                                                                                                                                                                                     |
| R1-14   | LOW      | The hash count was fixed, but the **input size** was still wrong: the first hash covers a domain-separation string plus 32 bytes, not "32 bytes".                                                                                                                                                                                                                                | §Algorithms, §Performance Targets and §RFC-0008 Execution Class Mapping now say "two BLAKE3 hashes over a domain-separation string and 32 bytes each, plus one base58btc encoding".                                                                                                                                                                                                                                                                                                                                                                                    |

### Round 2 — finding closure

The round-2 artifact is `docs/reviews/rfc-0876-adversarial-review-r2.md`. It is a
**verification** review: every round-1 closure claim was re-checked against the v1.1 text and
against the tree, and the v1.1 text was then read fresh for new defects. Where v1.1 and the
code disagree, the code governs.

| Finding | Severity | How it is closed in revision 1.2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R2-1    | CRITICAL | **The amendment is re-anchored and the rules are renumbered.** §Status, §Dependencies, §Algorithms, §Compatibility, §Implementation Phases Phase 4 and §Key Files now name **RFC-0875's Rule G5.11 (the recipient rule)** instead of "Rule G5.10", and the amendment is stated as an explicit diff (Rule G5.20). This document's own rules are renumbered to **G5.18** (the named request recipient), **G5.19** (the sender's resolution obligation) and **G5.20** (the amended recipient rule) — deliberately continuing past RFC-0875's G5.17, because the two documents are a coupled pair whose rules are read together. §Status states the numbering and why.                                                                                                                                                |
| R2-2    | CRITICAL | **The policy dimension is removed from this document entirely.** RFC-0875 has no `RecipientPolicy`; the rule is single and fail-closed. Rule G5.20 states one rule with no policy: `Direct(this node's node id)`, or `Named(this node's own canonical DID)` on a request; everything else — `Domain`, `Broadcast`, any other `Direct`, a `Named` naming another node — is refused. The pseudo-code's `accept iff policy == Relay` is replaced by `Broadcast -> Err(InvalidRecipient)`, the `DispatcherConfig` documentation loses "under the `Strict` policy", the §Error Handling `Broadcast` row now cites the amended rule, and every "RFC-0875's `Relay` policy" phrase in §Summary, §Security Considerations, §Compatibility and FW-0876-3 is replaced with the accurate statement about the chain response. |
| R2-3    | HIGH     | **The retired-form vocabulary is corrected to the tree.** `parse_identity_did` refuses the retired base32 spelling with `DidError::LegacyFormExpired` (`crates/octo-ident/src/did_forms.rs`), and that variant exists (`crates/octo-ident/src/lib.rs`) — RFC-0874 has landed, and its own error table records the same mapping, with the retired base32 spelling as the only input that yields it. §Data Structures, §Error Handling and TV-0876-7 now state the obligation **unconditionally**; the "once RFC-0874's `RetiredForm` variant lands" phrasing is gone, and FW-0876-5 is deleted. The retired base32 shape is described with RFC-0874's current terminal-character rule (`a` or `q`).                                                                                                                |
| R2-4    | HIGH     | **The legacy-hex branch is made unambiguous.** §Data Structures and §Algorithms state that the comparison is performed on the **raw slot bytes**, before any canonicalization, and that the receiver MUST NOT canonicalize the slot before the comparison; the receiver parses the slot **only** to detect the retired base32 shape. The vocabulary **reads** the legacy hex forms (RFC-0874 Rule G1; `parse_identity_did` returns the canonical DID of the hex key), and RFC-0874's amended Rule F3 assigns the accept-or-refuse decision to the artifact owner — this document is that owner for the envelope path and refuses the retired spelling, with the artifact owner's own diagnostic, because the vocabulary's `LegacyFormExpired` names the retired **base32** form only.                             |
| R2-5    | HIGH     | **The sender's half is stated against what a node-id-keyed cache can deliver.** Rule G5.19 now carries the **resolution precondition** explicitly: resolution succeeds only for a peer whose node id the sender holds — in practice a peer whose announce the sender has seen, since the announce payload carries the announcing node's node id. The honest limitation is stated in the rule, in §Motivation and in §Adversary Analysis: a sender holding **only** a canonical DID has no route and MUST NOT deliver; the announce carries the binding from a name to a node id. The overstatement "a sender can now name a peer it has no node id for, and still deliver to exactly that peer" is removed, and §Compatibility's interoperability row inherits the corrected claim.                               |
| R2-6    | HIGH     | **The no-node-id case defers to RFC-0875's Rule G5.12.** §Algorithms, the recipient-step pseudo-code, §Error Handling and §Security Considerations now state that a receiver with no node id **refuses every inbound envelope** and that the `Named` branch is never reached in that state. This document does **not** amend Rule G5.12, and §Status says so. The residual risk is re-framed as a liveness cost of a misconfigured node, not an acceptance risk.                                                                                                                                                                                                                                                                                                                                                  |
| R2-7    | MEDIUM   | **RFC-0875's Rule G5.14 is discharged, and the expiry obligation is left standing.** §Implementation Phases Phase 2 and §Key Files to Modify now record that the identity resolver's hop request moves from `RecipientRef::Domain(hop_did)` to `RecipientRef::Named(hop_did)` (Rule G5.18), with `crates/octo-identity-resolver-node/src/backend.rs` and `crates/octo-identity-resolver-node/tests/cross_node_chain.rs` changing accordingly — the two entries that said "no change" are corrected. §Promotion Path Condition 3 states that RFC-0875's Rule G5.14 keeps its own clauses (a finite expiry within the receiving node's ceiling, and a signature authorization), and that this document discharges only its addressing clause.                                                                       |
| R2-8    | MEDIUM   | **The dependency graph is described correctly.** RFC-0875 lists RFC-0876 under **Requires** ("required for Phase 2 on the identity resolver"), and this document lists RFC-0875 under **Requires** — a **required 2-cycle**. §Dependencies, §Status, §Promotion Path and the R1-10 closure row all say "required"; Phase 4's "drops its optional reference" bullet and the matching §Key Files cell are deleted, because the reference they named does not exist.                                                                                                                                                                                                                                                                                                                                                 |
| R2-9    | MEDIUM   | **The role gate's registry dependence is stated as an obligation.** Rule G5.18 now carries the registry obligation (a response kind added to the substrate MUST be added to the response-kind registry in the same change, and the served-kind set MUST be intersected with the registry at the recipient step), and §Implicit Assumptions Audit **A16** records the assumption with its blast radius. The review's alternative — inverting the gate so that a kind with no response pairing counts as a request — was **not** taken: it would refuse a `Named` request of a kind with no response pairing, which is over-restrictive for the announce-shaped kinds RFC-0871 admits.                                                                                                                              |
| R2-10   | MEDIUM   | **The oracle's mitigation is restated to what exists.** §Security Considerations, A7 and §Adversary Analysis now say that this document relies on **no** rate limiting (the node transport implements none), that the TTL ceiling bounds an envelope's lifetime rather than a probe rate, and that the residual risk is unmitigated at this layer, with FW-0876-4 tracking the candidate rule.                                                                                                                                                                                                                                                                                                                                                                                                                    |
| R2-11   | LOW      | **The borsh claim is re-attributed and its conditions stated.** §Data Structures now says that borsh's **derive** (1.5.x) encodes a variant as its **declaration index** unless the variant carries an explicit `#[borsh(discriminant = …)]` attribute; that `RecipientRef` carries none; and that therefore `Named` MUST be **appended last** and no discriminant attribute may be added to the enum — either would renumber the existing variants. §Implementation Phases Phase 1 carries the same requirement as an implementation step.                                                                                                                                                                                                                                                                       |
| R2-12   | LOW      | **The hashed input is stated correctly.** §Algorithms, §Performance Targets and §RFC-0008 Execution Class Mapping stated "two BLAKE3 hashes over a domain-separation string and 32 bytes each, plus one base58btc encoding", naming `CanonicalCodec::mint`'s two inputs (`binding_domain ‖ key`, then `binding_domain_discriminator ‖ hash`). RFC-0137 §Statements corrected that description in the three places in place: each now cites RFC-0010 §Algorithms `mint` instead, so the derivation has one home.                                                                                                                                                                                                                                                                                                   |
| R2-13   | LOW      | **The diagnostic prose is corrected.** §Error Handling now says the diagnostic names the **expected canonical DID** and does **not** name a form (the slot is `Named`, not `Domain`), and that the value seen is **not** interpolated verbatim — it is truncated to a bounded prefix, because the slot's contents are attacker-supplied.                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R2-14   | LOW      | **The finding count is corrected.** The Status header and §Version History say **18** round-1 findings (the round-1 tally's "19" double-counts `R1-17`) and 15 round-2 findings, and the round table states the honest outcome: 12 closed in revision 1.1, 6 partially closed and completed in revision 1.2, 15 new findings all closed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R2-15   | LOW      | **§Promotion Path is added.** The section states **Condition 1** (BLUEPRINT §RFC Process rule 5 — 2-cycle atomic promotion, with the maintainer review board named as the board that owns the coupled-pair promotion), **Condition 2** (the ordering inside the pair) and **Condition 3** (the sibling's own obligations). The review's alternative — amending BLUEPRINT — is out of this document's ownership and is left to the process owner.                                                                                                                                                                                                                                                                                                                                                                  |

## Adversary Analysis

The 5-Question Adversary Test.

| Question                             | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | A peer that knows a node **by name** and holds the node id it learned from that node's **announce** — a wallet, or a peer that learned both from a third party. The beneficiary is a legitimate party that was previously unable to _address_ a node by the name it knew. The **sender-side** obligation (Rule G5.19) benefits them too: a sender can now name a peer it holds a node id for, and deliver to exactly that peer. A peer that holds **only** a canonical DID does **not** benefit from delivery: it cannot resolve the name, and Rule G5.19 requires it not to deliver.                                                                                                                                                   |
| **What does it cost them?**          | A probe is an ordinary request: it is subject to the envelope's own authorization rules and the TTL ceiling. Nothing else in the protocol changes for them.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| **What do they gain if successful?** | The ability to send a request to a named node, and — if they can enumerate candidate keys — to confirm which key a node holds. They gain no authorization: the envelope's own authorization step still applies, and the receiver's own name is what the `Named` slot must equal.                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| **What's our defense?**              | The per-receiver comparison (the named DID must equal this node's own canonical DID), the request-only gate (a named **response** is refused), the distinct variant (a `Named` slot is not a fan-out scope, so no delivery amplification), the envelope's authorization verification, the fail-closed no-node-id rule (RFC-0875 Rule G5.12), and the sender's obligation to deliver to the named node and to no other.                                                                                                                                                                                                                                                                                                                  |
| **What's the residual risk?**        | Three, and they are priced rather than dismissed. (i) **The confirmation oracle**: the acceptance decision confirms the identity behind an endpoint, this document adds no anti-enumeration mechanism, and the transport implements **no** rate limit — so the risk is unmitigated at this layer (§Security Considerations, A7, FW-0876-4). (ii) **A receiver with no node id configured** refuses every inbound envelope (RFC-0875 Rule G5.12): a liveness cost for a misconfigured node, and not an acceptance risk. (iii) **A mixed fleet** differs in acceptance: an old reader refuses the new variant, so the failure mode is a lost request, never a mis-delivered one. Acceptable, because every one of the three fails closed. |

**Adversaries considered and rejected.** A **spoofed recipient**: a peer that names a DID it
does not control gets its request refused by every node it might reach, because the named
DID equals no node's own canonical DID. A **fan-out amplification**: the objection that
motivated the original refusal — one response delivered to every node serving a domain —
cannot arise, because `Domain` keeps the fan-out meaning and the new `Named` form names
exactly one node, compared per receiver. A **peer that learns a canonical DID to attack**: a
canonical DID is a hash of the key; learning it reveals no key material, and RFC-0873's Rule
F8 already treats the canonical form as a name rather than a handle — but it does create the
oracle priced above. A **peer that re-purposes a `Named` slot as a scope**: it cannot; the
scope form is a different variant with a different rule. A **peer that re-spells the
recipient's name in a retired form**: it cannot gain anything — the retired spellings are
refused before any comparison, and the raw-bytes comparison means no retired spelling is ever
an alias for the canonical DID.

## Compatibility

- **Wire form.** One **additive** variant. `Direct` (index 0), `Domain` (1) and `Broadcast`
  (2) keep their indices and their meanings; `Named` takes index 3. Every envelope that
  exists today encodes and decodes byte-identically.
- **Old readers.** A reader built before this document decodes variant index 3 as an unknown
  variant and returns a decode error. It does not fall back to another variant and does not
  mis-deliver. The failure mode of a mixed fleet is therefore **delivery failure, never
  mis-delivery**.
- **Existing peers.** A node that today refuses a domain-addressed request is unaffected: it
  still refuses a `Domain`, and it refuses a `Named` request until it is upgraded. A peer that
  never sends a named request is unaffected in either direction.
- **The response rule.** Unchanged (Rule G5.1). The identity resolver's chain response
  **carries** `RecipientRef::Broadcast` in the fixture, and the transport correlates it by the
  request's envelope id and delivers it to the awaiting caller — it never reaches the node's
  envelope path (RFC-0875), so this document's recipient rule does not admit it and no
  policy is required for it. The resolver's placeholder `from_did` is a **pre-existing
  defect**, recorded in §Security Considerations and §Future Work, and not caused by this
  document.
- **The resolver's chain protocol.** Its `Domain` slot keeps its fan-out meaning, and the
  variant is not redefined — but the resolver's **outbound hop request** changes from
  `RecipientRef::Domain(hop_did)` to `RecipientRef::Named(hop_did)`, because RFC-0875's Rule
  G5.14 requires the outbound request to be addressed with a form the receiver admits, and
  RFC-0875's recipient rule admits `Named` only through this document
  (§Implementation Phases, Phase 2).
- **Cross-RFC.** RFC-0875's **Rule G5.11 (the recipient rule)** is amended by this document
  (as Rule G5.20); RFC-0872's recipient-form table gains the `Named` row. Every other section
  of RFC-0872 and RFC-0875 stands — in particular RFC-0875's Rule G5.12 (fail closed on a
  missing node id) and its Rule G5.14 (the resolver's outbound request), which this document
  defers to and partly discharges. The amendment to RFC-0875 takes effect only when RFC-0875
  is Accepted (§Promotion Path).
- **Interoperability.** A node that follows this document accepts a named request that names
  it, and a sender that follows Rule G5.19 delivers a named request to exactly that node —
  **provided the sender holds the node id**, which in practice means it has seen the
  recipient's announce. The two meshes stop disagreeing about the recipient **once both
  halves have landed** — the receiver half is Phase 1 and the sender half is Phase 2, and
  neither half is interoperable with a mesh that has not landed the other.

## Test Vectors

```text
TV-0876-1 — a named request naming this node is dispatched.
  local node id = K
  request.to_node_id = Named(canonical_did_from_key(K))
  request.payload_kind = a request kind (e.g. IDENTITY_RESOLVE)
  -> dispatch() succeeds

TV-0876-2 — a named request naming another node is refused.
  request.to_node_id = Named(canonical_did_from_key(other))
  -> dispatch() == Err(ProtocolError::InvalidRecipient)

TV-0876-3 — a named response is refused.
  response.to_node_id = Named(canonical_did_from_key(this node))
  response.payload_kind = a response kind (e.g. IDENTITY_RESOLVE_RESPONSE)
  -> dispatch() == Err(ProtocolError::InvalidRecipient)
  # the same envelope with a request payload kind is TV-0876-1

TV-0876-4 — a Direct-addressed request naming this node is still accepted.
  request.to_node_id = Direct(K)
  -> dispatch() succeeds

TV-0876-5 — the derived canonical DID equals the producer's.
  canonical_did_from_key(node_id) == the DID the node's own identity records carry

TV-0876-6 — a signature-form named slot is refused, with a shape-agnostic diagnostic.
  request.to_node_id = Named(signature_did_from_key(K))
  -> dispatch() == Err(ProtocolError::InvalidRecipient)
  # the diagnostic names the expected canonical DID and does NOT name a form:
  # the canonical and signature forms are syntactically identical
  # (RFC-0873 Rule F8)

TV-0876-7 — a retired spelling in a named slot is refused by name.
  request.to_node_id = Named(did:octo:b<52 base32 chars, terminal 'a' or 'q'>)
  -> dispatch() == Err(ProtocolError::InvalidRecipient)
  # the diagnostic names the retired form: the vocabulary's own
  # DidError::LegacyFormExpired, which parse_identity_did already returns for
  # that shape (RFC-0874 §Error Handling)

TV-0876-8 — a Domain slot is still refused (unchanged by this document).
  request.to_node_id = Domain(canonical_did_from_key(K))
  -> dispatch() == Err(ProtocolError::InvalidRecipient)

TV-0876-9 — the sender's resolution agrees with the receiver's check.
  a peer cache holding node id K resolves Named(canonical_did_from_key(K)) to K
  -> the resolved node is the node whose own check accepts the envelope
  # and a Named slot that no cached peer matches is NOT delivered (Rule G5.19)

TV-0876-10 — a legacy-hex spelling of this node's own key is refused.
  request.to_node_id = Named(did:octo:0x<64 hex digits of K>)
  -> dispatch() == Err(ProtocolError::InvalidRecipient)
  # the comparison is on the raw slot bytes, so the legacy spelling never
  # compares equal to the canonical DID; the receiver MUST NOT canonicalize
  # the slot before the comparison (RFC-0874's amended Rule F3)

TV-0876-11 — a receiver with no node id refuses every inbound envelope.
  DispatcherConfig::node_id == None
  -> dispatch() == Err(ProtocolError::InvalidRecipient)   # RFC-0875 Rule G5.12
  # the Named branch is never reached in this state

TV-0876-12 — a sender that cannot resolve the name does not deliver.
  a peer cache holding no node id whose canonical DID equals the named DID
  -> the envelope is NOT delivered (Rule G5.19)
```

## Alternatives Considered

| Alternative                                                                                                   | Why not                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Re-purpose `RecipientRef::Domain` as "the node named by this canonical DID"**                               | **Rejected.** The fan-out reading is the variant's meaning, and it is used live: the identity resolver's backend scopes a fan-out with it, on security grounds ("Domain-scoping reduces the routing-layer attack surface", `crates/octo-identity-resolver-node/src/backend.rs`), and the resolver's own test asserts that semantics (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs`). Re-purposing it would change a live protocol's meaning, with an attacker-supplied value in the slot (`hop_did` comes from the requester's chain payload), and would leave every old reader interpreting the slot under the **new** meaning — the one failure mode this document refuses to accept. |
| **Add a new recipient variant for "the node named by this canonical DID"**                                    | **Taken.** The 1.0 revision rejected this on the ground that "a borsh enum's variant indices are a compatibility surface", and cited the (false) claim that the routing layer already resolved `Domain` this way. The index argument applies with _more_ force to re-purposing an existing variant: appending a variant leaves `Direct`=0, `Domain`=1 and `Broadcast`=2 byte-identical, and an old reader refuses the new index rather than re-interpreting an old one. The cost of this choice is stated in §Data Structures and §Compatibility: an old reader fails closed on the new variant.                                                                                                         |
| Carry the local canonical DID in `DispatcherConfig` beside the node id                                        | Rejected: the node id _is_ the key, so the canonical DID is a pure function of a field the dispatcher already holds. A second field is a second statement of "who am I", and a node whose two statements disagreed would accept requests addressed to a DID that is not its own.                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Let the peer table carry the node id beside the canonical DID, and keep the recipient a node id everywhere    | Rejected **for this document**, and kept as the alternative: it is a bigger change to the table's schema, it asks the operator to learn a second thing about a peer they may only know by name, and the table is an operator's _claim_ rather than a verified binding — so making it load-bearing for addressing asks a peer to trust a claim. The two are not exclusive: this RFC fixes the vocabulary, and the table's schema can change later.                                                                                                                                                                                                                                                        |
| Allow a named **response** too, for symmetry                                                                  | Rejected: the fan-out objection is real for a response, and a response has one answer and one recipient. The substrate's rule addresses a response to the requester's node id (Rule G5.1). This document does not extend the named form to responses, and the resolver's chain reply — which **carries** `RecipientRef::Broadcast` — is correlated by the transport and never reaches the node's envelope path (RFC-0875), so no policy is required for it.                                                                                                                                                                                                                                              |
| Drop the recipient check for requests entirely                                                                | Rejected: the check is not what is broken; the _vocabulary_ is. A request that names nobody would be delivered by broadcast to everyone, which is the failure the check exists to prevent.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Let the requester name the recipient by the node id _or_ by the canonical DID, and have the receiver try both | Rejected: the comparison is against the receiver's own canonical DID either way, and saying so once is clearer than two branches.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Reuse `Domain` for a subject's _scope_ and for a node's _name_, distinguishing them by context                | Rejected: it makes the meaning of a slot depend on who reads it. The resolver's use of `Domain` is exactly such a **scope** — a requester-supplied hop identifier, not the receiving node's own canonical DID — and it is the reason this document adds a distinct variant instead.                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Keep the resolver's `Domain`-addressed hop request and let the recipient rule admit it                        | Rejected: it contradicts RFC-0875's Rule G5.14, which requires the resolver's outbound request to be addressed with a form the receiver admits, and RFC-0875's own recipient rule refuses `Domain`. The pair leaves the substrate's own traffic non-compliant otherwise. The resolver's hop request moves to `Named` instead (§Implementation Phases, Phase 2).                                                                                                                                                                                                                                                                                                                                          |
| Give the recipient check a policy (`Strict` / `Relay`) again                                                  | Rejected: RFC-0875 removed the policy and its recipient rule is single and fail-closed; a policy would be a new public type that RFC-0875 declined to add, and no live inbound path needs a broadcast admitted (RFC-0875 §Alternatives Considered). This document therefore states one policy-free rule (Rule G5.20).                                                                                                                                                                                                                                                                                                                                                                                    |

## Implementation Phases

### Phase 1 — the receiver (the dispatcher)

- `crates/octo-protocol/src/dispatch.rs`: add the `Named` variant's branch to the recipient
  step, gated on `!is_response_kind(envelope.payload_kind)`; derive the local canonical DID
  from `DispatcherConfig::node_id` (cached, once); compare the slot's **raw bytes** against
  the receiver's own canonical DID, with **no** canonicalization of the slot; refuse a retired
  spelling before the comparison, naming the retired form
  (`DidError::LegacyFormExpired` for the retired base32 shape); keep the `Direct`, `Domain`
  and `Broadcast` refusals and the `InvalidRecipient` error; make the diagnostic name the
  expected canonical DID and **no form**, with the value seen truncated to a bounded prefix.
- `crates/octo-protocol/src/recipient.rs`: add the `Named` variant **appended after
  `Broadcast`** — the variant MUST be appended last and **no** `#[borsh(discriminant = …)]`
  attribute may be used on this enum, either of which would renumber the existing variants —
  with its form documentation; add the additive `RecipientRef::is_named()` accessor; leave
  `is_fanout()` and the `Domain` documentation unchanged, because `Domain` keeps the fan-out
  meaning.
- `crates/octo-protocol/src/node.rs`: no change (the node id is already the key).
- `crates/octo-protocol/src/payload_kind.rs`: no change today — but a response kind added to
  the substrate MUST be added to the response-kind registry in the same change (Rule G5.18,
  A16).

### Phase 2 — the sender (the resolution obligation)

- `crates/quota-router-core/src/node/mod.rs`: the peer cache's canonical-DID join
  (`node_id_for_domain`) exists and is correct; give it a **production caller** in the
  forwarding path, so that a `Named` recipient resolves to a node id and a `Named` recipient
  that resolves to no cached peer is **not** forwarded. The resolution succeeds only for a
  peer whose node id the cache holds — that is, a peer the sender has seen announce
  (Rule G5.19).
- The mesh delivery path that carries a `NodeEnvelope` to a resolved peer: it must be able to
  address **one** peer rather than every healthy transport (`octo-transport`'s
  `NodeTransport::request_response` currently walks every sender in order). This is the
  substrate the sender's obligation needs, and it does not exist today.
- **The identity resolver's hop request moves from `RecipientRef::Domain(hop_did)` to
  `RecipientRef::Named(hop_did)`** (Rule G5.18), so that RFC-0875's Rule G5.14 is discharged
  for its addressing clause; `crates/octo-identity-resolver-node/src/backend.rs` and
  `crates/octo-identity-resolver-node/tests/cross_node_chain.rs` change accordingly.
  **RFC-0875's Rule G5.14 keeps its other clauses**: the outbound request MUST still carry a
  **finite expiry** within the receiving node's ceiling and a **signature** authorization
  under the resolver's own key. This document changes neither, and this document's Phase 2
  does not by itself discharge them.
- The wallet node's own divergence — its request that names the recipient by canonical DID —
  moves onto the `Named` variant, so the wallet and the substrate share one rule instead of
  two.

### Phase 3 — the nodes that serve requests, and the rollout order

- The nodes that serve requests configure their node id, so the recipient check is active:
  the wallet node, the capability issuer node, the identity resolver node and the
  reputation anchor node. A node with **no** node id refuses every inbound envelope
  (RFC-0875 Rule G5.12), so the configuration is a liveness requirement, not a hardening
  one.
- **Rollout order: receivers first.** A pre-amendment reader refuses the new variant's index
  and fails closed, so a mixed fleet differs by _lost requests_ and never by _mis-delivery_
  (§Implicit Assumptions Audit A9).

### Phase 4 — the documents

- RFC-0875's **Rule G5.11 (the recipient rule)**, on acceptance of this document — and,
  since RFC-0875 is a Draft, on acceptance of **RFC-0875** first (§Promotion Path). The
  amendment is Rule G5.20 of this document.
- RFC-0872's recipient-form table, on acceptance of this document: the `Named` row.
- The declared 2-cycle is **not** discharged by an edit to a dependency list: both members
  require each other, and BLUEPRINT §RFC Process rule 5 governs the promotion of the pair
  (§Promotion Path).

## Key Files to Modify

| File                                                                                 | Change                                                                                                                                                                 |
| ------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-protocol/src/recipient.rs`                                              | the `Named` variant (**appended last**, no `#[borsh(discriminant)]`); its form documentation; the additive `is_named()` accessor                                       |
| `crates/octo-protocol/src/dispatch.rs`                                               | the derived canonical DID; the `Named` branch of the recipient step, gated on the payload kind; the raw-bytes comparison; the retired-spelling refusal; the diagnostic |
| `crates/octo-protocol/src/dispatch.rs` (tests)                                       | TV-0876-1 … TV-0876-12                                                                                                                                                 |
| `crates/quota-router-core/src/node/mod.rs`                                           | a production caller for the peer cache's canonical-DID join, and the forwarding path's use of it (Rule G5.19)                                                          |
| `octo-transport/src/node_transport.rs`                                               | addressing **one** peer rather than every healthy transport, as the substrate the sender's obligation needs                                                            |
| `crates/octo-identity-resolver-node/src/backend.rs`                                  | the outbound hop request's recipient moves from `RecipientRef::Domain(hop_did)` to `RecipientRef::Named(hop_did)`, discharging RFC-0875's Rule G5.14 addressing clause |
| `crates/octo-identity-resolver-node/tests/cross_node_chain.rs`                       | the same change in the resolver's own test; the `Domain` variant's **meaning** is unchanged, only this use of it moves                                                 |
| `rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md`   | the recipient-form table's `Named` row, on acceptance of this document                                                                                                 |
| `rfcs/draft/networking/0875-the-node-envelope-path-runs-the-dispatcher-check-set.md` | **Rule G5.11** (the recipient rule), amended by this document's Rule G5.20, on acceptance of **this** document and of RFC-0875                                         |

## Future Work

- **FW-0876-1.** The peer table's `trust_level` vocabulary has no rule behind it, and this RFC
  makes addressing independent of it — a request may name a node the operator has not
  verified. Whether a named request from an untrusted peer should be answered at all is a
  policy question, not a protocol one, and belongs with the table's trust story rather than
  here.
- **FW-0876-2.** The alternative above — the peer record carrying the node id beside the
  canonical DID — would make the node id reachable from the name, and would remove the need
  for a DID-shaped recipient at all. It is a bigger change to a table that is currently an
  operator's claim; this document does not foreclose it. It is also the only route by which
  a peer holding **only** a canonical DID could resolve a delivery target; Rule G5.19 does
  not offer one.
- **FW-0876-3.** The identity resolver's chain response **carries** `RecipientRef::Broadcast`
  in the fixture, and the transport correlates it by the request's envelope id and delivers
  it to the awaiting caller — it never reaches the node's envelope path (RFC-0875). The
  resolver's backend also sends a **canonical placeholder** `from_did` derived from the
  envelope id (`crates/octo-identity-resolver-node/src/backend.rs`) — so the A4 reverse would
  decode hash bytes as a key and return a node id that is not the requester's. **This is a
  pre-existing defect, not a consequence of this document.** Making the chain response
  `Direct`-addressed, and making the requester's `from_did` a real signature-form DID, is
  the resolver's own work; this document changes neither.
- **FW-0876-4.** The confirmation oracle has no anti-enumeration mechanism today, and the
  node transport implements **no** rate limiting. A rate-limit or proof-of-work rule on
  named-addressed requests is a candidate, and it belongs to the transport's rate-limit story
  rather than to the recipient check.
- **FW-0876-5.** **Withdrawn in revision 1.2.** There is nothing left to track: the retired
  base32 spelling already yields `DidError::LegacyFormExpired` (`crates/octo-ident/src/lib.rs`,
  `crates/octo-ident/src/did_forms.rs`), and RFC-0874's proposed `RetiredForm` variant was
  withdrawn in its own revision 1.2 because the existing variant already carries the meaning.

## Rationale

A node's **name** and a node's **address** are different things, and the substrate has been
carrying the address everywhere. RFC-0873 elected a name that is a hash of the address's
key, so the name cannot be turned back into the address — and a protocol with one field for
both cannot express "I know this node by name". This RFC gives the addressing vocabulary
both forms: `Direct` for the machine address, `Named` for the human-facing name that a peer
may actually hold, with the receiver comparing the name against its own and refusing
anything else. The name costs a peer nothing to obtain and leaks nothing beyond what the
address already leaked, because the name is a hash of it.

Three disciplines shaped revision 1.2. First, a rule that only one side of the protocol
implements is not a rule: the receiver's half and the sender's half are specified together,
or the interoperability claim is false — and the sender's half must be specified against what
the substrate's **node-id-keyed** cache can actually resolve, not against a cache the rule
wishes existed. Second, a wire variant's **meaning** is a compatibility surface at least as
much as its **index** is: `Domain` means fan-out in a live protocol, so this RFC adds a
variant instead of quietly redefining one, and pays the honest price — an old reader refuses
the new variant rather than re-interpreting an old one. Third, an amendment must name the
rule it amends: the coupled pair's rule numbers are now disjoint, the amended rule is stated
as a diff, and the policy that the sibling deleted is gone from this document rather than
lingering in a pseudo-code branch.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-11-19 | Initial draft.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.1     | 2026-11-19 | **Adversarial review round 1 applied (18 findings: 2 CRITICAL, 4 HIGH, 6 MEDIUM, 6 LOW).** The load-bearing "the routing layer already implements this rule" premise is withdrawn and re-scoped: the RFC is now two-sided, with the sender's resolution obligation as Rule G5.11, its own implementation phase and its own key files (R1-1). The recipient algorithm is made role-aware, so a named **response** is refused (R1-2). `RecipientRef::Domain` keeps its fan-out meaning and a **new** variant `RecipientRef::Named(WireDid)` carries "the one node named by this canonical DID", with the borsh-index safety argument and the old-reader fail-closed cost stated (R1-3, R1-11). The `Named` slot's admitted shapes and the receiver's obligation for each are stated precisely, and the impossible "the diagnostic names the form it expected" promise is replaced by RFC-0873 Rule F8's shape-agnostic mismatch (R1-4). The "responses stay `Direct`" premise is corrected against the resolver's `Broadcast` chain response and its placeholder `from_did`, which is recorded as a pre-existing defect (R1-5). The false "would break its callers" claim about `is_fanout()` is removed (R1-6). §Security Considerations gains the confirmation oracle (R1-7). The `Named` slot's scope and authority are stated (R1-8). The hash and single-spelling citations are corrected to RFC-0010 §Algorithms and RFC-0872's form table, and the base32/base58 confusion is removed (R1-9). The RFC-0875 dependency 2-cycle is declared and governed by BLUEPRINT §RFC Process rule 5, with the acceptance ordering stated (R1-10). The mermaid diagram is split by request/response with the role gate (R1-12). The `DispatcherConfig` listing is shown before and after (R1-13). The derivation is described as two BLAKE3 hashes plus a base58btc encoding (R1-14). G1's target is corrected to 0 new fields and RFC-0874 is added to §Dependencies (R1-15). The audit is restored to BLUEPRINT's four columns (R1-16) and extended to every required category, including **upgrade safety** (R1-17). §Compatibility is qualified on the sender side and on the resolver's chain protocol (R1-18).                                                                                                                                                                                    |
| 1.2     | 2026-11-19 | **Adversarial review round 2 applied (18 round-1 findings — the round-1 tally's "19" double-counts R1-17 — and 15 new findings: 2 CRITICAL, 4 HIGH, 4 MEDIUM, 5 LOW; all closed).** The amendment is **re-anchored onto RFC-0875's Rule G5.11**, the recipient rule (R2-1), and this document's own rules are renumbered to **G5.18**, **G5.19** and **G5.20**, continuing past RFC-0875's G5.17 because the two documents are a coupled pair (R2-1). The `Strict`/`Relay` policy is **deleted** from the document — the sibling has no policy, and the recipient rule is single and fail-closed (R2-2). The retired-form vocabulary is corrected to the tree's `DidError::LegacyFormExpired`, which already names the retired form, and FW-0876-5 is withdrawn (R2-3, R1-4). The legacy-hex branch is made unambiguous: the comparison is on the **raw slot bytes**, before any canonicalization, so a legacy spelling is never an alias for the canonical DID (R2-4). The sender's obligation now carries its **resolution precondition** — a node-id-keyed join, so a sender holding only a name has no route and must not deliver — and the announce is named as the binding (R2-5, R1-10). The no-node-id case defers to **RFC-0875's Rule G5.12** and fails closed (R2-6). RFC-0875's **Rule G5.14** is discharged for its addressing clause by moving the resolver's hop request from `Domain(hop_did)` to `Named(hop_did)`, with RFC-0875's expiry and signature clauses left standing (R2-7). The 2-cycle is described as **required ↔ required** (R2-8, R1-10). The role gate's registry dependence becomes an obligation in Rule G5.18 with audit row **A16** (R2-9). The oracle's mitigation is restated to what exists — **no rate limiting** in the node transport — and the residual risk is priced as unmitigated (R2-10, R1-7). The borsh claim is re-attributed to the **derive** and its two conditions are stated (R2-11). The hashed input is corrected to "a domain-separation string and 32 bytes each" (R2-12, R1-14). The diagnostic prose is corrected and the seen value is truncated to a bounded prefix (R2-13). The finding count is corrected to 18 (R2-14). A **§Promotion Path** section is added, stating Condition 1 (BLUEPRINT rule 5 and the maintainer review board), Condition 2 (the ordering) and Condition 3 (the sibling's own obligations) (R2-15). |
| 1.3     | 2026-11-19 | **2-Cycle Atomic Promotion gate compliance.** The `## 2-Cycle Atomic Promotion Tag` section this document was missing is added, naming RFC-0875 as the sibling and recording the shared version pin (both RFCs at `v1.3`) and the pair-owning mission. No design change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.4     | 2026-11-29 | **The pinned borsh moves from 1.5.0 to 1.6.0, with byte-exact evidence.** The `borsh` runtime crate is pinned exactly because its encoding is wire format, and this document names both the pin and the resolved `borsh-derive` version. Both move. The evidence is the phase-1 byte-exact fixture: it was written under 1.5.0 and is unchanged, the suite recomputes the bytes under 1.6.0, and they match byte for byte. The derive's encoding did not move — the diff between the two versions adds an automatically-derived attribute to the derive and additive indexmap impls to the runtime — so the two load-bearing conditions on `RecipientRef` (append the variant last, and never add a discriminant attribute) are exactly as they were, and the old-reader fail-closed cost is unchanged. The sibling RFC moves with this one, so the 2-cycle's shared version pin stays in agreement. No design change.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 1.5     | 2026-12-07 | **Pair alignment with RFC-0875's check 1b.** No design change in this document. RFC-0875 adds check 1b — the receiver recomputes `envelope_id` and refuses a mismatch — and the 2-cycle's shared version pin has to stay in agreement, so this document moves with it. This document's recipient rule (Rule G5.20, amending RFC-0875's Rule G5.11) is unaffected: the id recomputation runs before the recipient check and changes no recipient rule, no wire field and no error variant this document names.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.6     | 2026-12-15 | **RFC-0137's amendment set is applied.** The writer's-note form sentence, the `Named` doc and the derivation's cost prose no longer state the canonical payload; each names RFC-0010 §Algorithms `mint` (the two cost rows say the codec's mint); the R2-12 closure row describes the corrected text, and the 2-Cycle shared-pin paragraph is restated as both headers move to v1.6. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |

## Related RFCs

- RFC-0010 (Process): Canonical OctoID Identifier Codec
- RFC-0870 (Networking): Distributed Quota Router Network
- RFC-0871 (Networking): Specialized Node Protocol Envelope
- RFC-0872 (Networking): Specialized Node Identity and Response Envelope — amended
- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape
- RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set — amended
