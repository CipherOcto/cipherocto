# RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set

> **Status:** Accepted (2026-11-19), v1.7 — post-implementation state applied: the four specialized nodes now call `admit` on their inbound path, and the quota router calls `admit_with_signer` on its `New` branch (RFC-0981 D11). v1.6 — pair alignment with RFC-0876's v1.6 after RFC-0137's in-place amendment. v1.5 — check 1b, the envelope-id recomputation, is added. v1.4 — the pinned borsh moves from 1.5.0 to 1.6.0, with byte-exact evidence. v1.3 — adversarial review round 2 applied. Round 1: 21 findings (3 CRITICAL, 6 HIGH, 8 MEDIUM, 4 LOW); round 2: 15 new findings (1 CRITICAL, 3 HIGH, 9 MEDIUM, 2 LOW). All closed. Review artifacts under `docs/reviews/`.
> **Author:** @mmacedoeu
> **Review model:** Multi-round adversarial review per BLUEPRINT §Adversarial Review Process. Review artifacts under `docs/reviews/`.
> **Origin:** The gap was hit downstream, by the wallet, and verified here against the code — see §Motivation.

## Status

Accepted (2026-11-19), v1.7. This document amends RFC-0872 (its dispatcher description and
its §Error Handling table), and discharges the receiver-side obligations RFC-0872 recorded as
unimplemented. It is amended in turn by RFC-0876 (its recipient rule, Rule G5.11), once both
reach Accepted in the same Cycle. No other RFC is amended by this document; where this document
and RFC-0872 differ, this document governs **which checks a node's envelope path runs**, and
RFC-0872 governs everything else about the envelope.

**Revision 1.1 changed the design, not only its prose.** Round 1 of the adversarial review found
that the specification as drafted (i) broke the identity resolver's own outbound envelope, (ii)
claimed an at-most-once property the code does not deliver, (iii) overstated what the
authorization check verifies, and (iv) justified admitting a mesh broadcast at a node's envelope
path that no live path needs. The admission of a broadcast is **removed**; the recipient rule is
now single and fail-closed; the replay reservation is specified as atomic; and the authorization
check is restated to say exactly what it verifies. See §Adversarial Review for the per-finding
closure table.

**Revision 1.2 re-baselines the coupled pair, and changes the design in three places.**

1. **The rule map.** RFC-0872 owns Rules G5.1–G5.7; this document owns Rules G5.9–G5.17
   (Rule G5.9 is the acceptance check set, Rule G5.10 the authorization rule, Rule G5.11 the
   recipient rule); RFC-0876 continues the pair's single numbering with **G5.18** (the named
   request recipient), **G5.19** (the sender's resolution obligation) and **G5.20** (this
   document's Rule G5.11, as amended). There is **one** recipient rule in the pair — this
   document's Rule G5.11, as amended by RFC-0876's Rule G5.20 — and it has **no policy
   dimension**.
2. **The dependency is bidirectional, and the promotion is atomic.** This document requires
   RFC-0876, and RFC-0876 requires this document. The union graph is a **required 2-cycle**,
   governed by BLUEPRINT rule 5 (2-Cycle Atomic Promotion): the two documents are
   reviewed in the same Cycle by a single board, and **either both reach Accepted in that Cycle or
   both stay at Draft**. Asymmetry is an explicit process defect. See §Promotion Path and
   §2-Cycle Atomic Promotion Tag.
3. **Two substantive tightenings.** Check 10 now refuses an envelope whose authorization vector
   is **empty** (Rule G5.10), which closes the authorization-stripped copy of a captured
   envelope; and the receiver path's dispatcher configuration is specified as an implementing
   obligation (Rule G5.12), because the registered receiver path today installs a permissive
   dispatcher that carries no node id.

**Ordering.** RFC-0876's amendment to this document's Rule G5.11 takes effect only after this
document is Accepted, and the amendment is re-verified against this document's accepted text
before it is applied. That ordering sits **inside** the atomic promotion above: neither document
advances alone (§Promotion Path, Conditions 1–3).

## Authors

- Author: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

The substrate has a **dispatcher** that implements the acceptance check set — wire-version gate,
DID well-formedness, TTL ceiling, expiry, served-kind, recipient, response-authorization
presence, envelope-id replay, nonce reuse, and signature verification. When this RFC was
written **no production node called it**: every specialized node's `handle_envelope` called only
`verify_all()`, which verifies authorizations and nothing else, so no node enforced the version
gate, the TTL ceiling, the expiry, the recipient, the served-kind set, the replay window, or the
nonce window. **That gap is now closed in the tree:** the four specialized nodes call
`ReferenceDispatcher::admit(envelope)?` at the head of `handle_envelope`, before selecting a
handler, and `verify_all` remains the authorizations-only helper.

This RFC specifies the **acceptance check set** as a named, ordered set of **ten** checks,
requires every **specialized node's** envelope path (the four node crates named in
§Implementation Phases) to run it before any handler sees a payload, and makes the recipient
check a single **fail-closed** rule: an envelope is admissible only when it is addressed to the
receiving node by that node's own node id.

**What this document does not deliver, stated up front.**

- **It does not deliver authentication.** The check set verifies `Authorization::Signature`
  authorizations only. A `Capability` or a `Proof` authorization is accepted **on presence alone**
  by the substrate today. An envelope whose authorization vector is **empty** is refused by check
  10 (Rule G5.10), but a request that carries only a capability, or only a proof, still passes
  the whole set and is therefore **not** authenticated. See §Algorithms (check 10) and
  §Security Considerations.
- **It does not deliver at-most-once across a restart.** The replay state is **process-local and
  in-memory**. At-most-once holds within one process lifetime, under the reservation lock. A
  restart empties the set. See §Lifecycle Requirements and §Future Work (FW-0875-1).
- **It does not deliver a second recipient form.** Only `Direct(this node's node id)` is
  admissible under this document's Rule G5.11. A request addressed by canonical DID arrives
  through RFC-0876's `Named` form, admitted only by RFC-0876's Rule G5.20, which amends Rule
  G5.11 — not by this document alone.

## Dependencies

**Requires:**

- RFC-0872 (Networking): Specialized Node Identity and Response Envelope — the dispatcher and the
  receiver-side obligations this document makes mandatory
- RFC-0871 (Networking): Specialized Node Protocol Envelope — the envelope the check set governs
- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — the identity
  forms and the field→form rules the recipient comparison depends on
- RFC-0870 (Networking): Distributed Quota Router Network — the wire-version gate and its
  verify-time contract, which check 1 makes a check of the check set
- RFC-0010 (Process): Canonical OctoID Identifier Codec — the canonical derivation the receiver
  uses when it compares a named recipient
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape — the shape rules that check 2 and the
  recipient comparison apply, and the boundary decision on the retired spellings
- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — **required**, and
  required in **both** directions: this document needs RFC-0876's `Named` form and its Rule G5.20
  (which amends this document's Rule G5.11) before the resolver's hop request is admissible
  (§Algorithms, Rule G5.14), and RFC-0876 lists this document under its own requirements

**Optional:**

- RFC-0957 (Economics): Capability Token Format (Macaroon v1) — the verification this document
  defers for `Authorization::Capability` (§Future Work, FW-0875-6)
- RFC-0958 (Proof Systems): ZK Capability Subclass — the verification this document
  defers for `Authorization::Proof` (§Future Work, FW-0875-6)

**Dependency validation — a declared required 2-cycle.** This document lists RFC-0876 under
**Requires**, and RFC-0876 lists this document under **Requires**. The union graph therefore
contains a cycle, which BLUEPRINT's Dependency Validation Rules forbid in general (rule 1: the
dependencies must form a DAG); the only exemption is **rule 5 (2-Cycle Atomic Promotion)**, and
this pair takes it. Under rule 5
the two RFCs are reviewed in the same RFC-review Cycle by a **single board**, and they **either
both reach Accepted in that Cycle, or both stay at Draft**; asymmetry — one Accepted, the other
Draft — is an explicit process defect flagged at the next re-certification. The reviewer board
that owns the coupled-pair promotion is the **maintainer review board** (minimum two reviewers,
per BLUEPRINT §RFC Acceptance Process). See §Promotion Path and §2-Cycle Atomic Promotion Tag.

**Ordering inside the pair.** RFC-0876's amendment to this document's Rule G5.11 takes effect
only after this document is Accepted, and the amendment is re-verified against this document's
**accepted** text before it is applied. Until that re-verification lands, an envelope addressed by
canonical DID is **refused** by the check set. That is not a bug in the check set; it is the
check set doing what the accepted RFC-0872 promised.

## Promotion Path

**Condition 1 — 2-cycle atomic promotion.** RFC-0875 and RFC-0876 form a **required 2-cycle**:
each lists the other under **Requires**. Under **BLUEPRINT rule 5 (2-Cycle Atomic
Promotion)**, the two RFCs are reviewed in the same RFC-review Cycle by a single board, and they
**either both reach Accepted in that Cycle, or both stay at Draft**; asymmetry (one Accepted, the
other Draft) is an explicit process defect flagged at the next re-certification. The reviewer
board that owns the coupled-pair promotion is the **maintainer review board** (minimum two
reviewers, per BLUEPRINT §RFC Acceptance Process).

**Condition 2 — the ordering inside the pair.** RFC-0876's amendment to this document's Rule
G5.11 takes effect only after the sibling's acceptance, and the amendment is re-verified against
the sibling's **accepted** text before it is applied:

1. RFC-0875 is Accepted.
2. RFC-0876's amendment to RFC-0875's Rule G5.11 is re-verified against RFC-0875's accepted
   text, and is then applied.
3. Phase 2 (the nodes) — and in particular the resolver's hop request — is enabled only after
   step 2.

**Condition 3 — the sibling's own obligations are not this document's.** RFC-0876's Rule G5.20
amends **this document's Rule G5.11** and nothing else: it admits the `Named` form on a request,
and it discharges **Rule G5.14's addressing clause** (the resolver's hop request becomes
`RecipientRef::Named(hop_did)`). Rule G5.14's **expiry** clause (a finite expiry within the
receiving node's ceiling) and its **authorization** clause (an `Authorization::Signature` under
the resolver's own key) remain **this document's**, and are unchanged by the amendment. The
sibling's own rules — G5.18 and G5.19 — govern the receiver's named-request rule and the
sender's resolution obligation, and this document says nothing about either.

## 2-Cycle Atomic Promotion Tag

| Field                              | Value                                                                                                                |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| This RFC                           | RFC-0875                                                                                                             |
| Coupled sibling                    | RFC-0876 — _A Request Names Its Recipient by Its Canonical DID_                                                      |
| Cycle kind                         | required 2-cycle (each lists the other under **Requires**)                                                           |
| Governing rule                     | BLUEPRINT rule 5 (2-Cycle Atomic Promotion)                                                                          |
| Reviewer board                     | the maintainer review board (minimum two reviewers, per BLUEPRINT §RFC Acceptance Process)                           |
| Atomicity                          | both reach Accepted in the same Cycle, or both stay at Draft; asymmetry is a process defect                          |
| Amendment carried across the pair  | RFC-0876's Rule G5.20 amends this document's Rule G5.11 (the recipient rule)                                         |
| Sibling's mirror of this condition | RFC-0876 §Promotion Path, Condition 1 (the same pair, the same board, the same atomicity)                            |
| Mission-side gate                  | BLUEPRINT §Mission Lifecycle (the 2-Cycle Atomic Promotion gate), which requires the sibling to carry the mirror tag |

## Design Goals

| Goal | Target | Metric                                                                                 |
| ---- | ------ | -------------------------------------------------------------------------------------- |
| G1   | 1      | named acceptance check set, run by every **specialized node's** envelope path          |
| G2   | 0      | changes to existing public signatures (the check set is exposed as an additive method) |
| G3   | 0      | changes to the envelope wire form                                                      |
| G4   | 0      | new error variants (the check set reuses `ProtocolError`'s existing variants)          |
| G5   | 1      | recipient rule — one rule, fail-closed, no per-node policy                             |
| G6   | 0      | new crate dependencies                                                                 |
| G7   | 1      | the replay reservation is atomic with the replay check, per process                    |

**G1's scope is the four specialized nodes, and the quota router is not one of them.** The metric
is "every **specialized node's** envelope path" — the four node crates named in
§Implementation Phases. The quota router is a **fifth receiver** of RFC-0871 envelopes with its
own inbound regime (§Implicit Assumptions Audit, A2). It remains outside G1's enumerated four
specialized nodes; its `New`-branch receive path now calls `admit_with_signer` and refuses the
legacy discriminator form under RFC-0981 Rule D11, while the reconciliation of the two regimes
remains FW-0875-3. A reviewer checking G1 against the implementation checks it against those
four crates.

G5 is deliberately smaller than in revision 1.0. Revision 1.0 introduced a per-node recipient
**policy** (`Strict` versus `Relay`) so that a relay node could accept a mesh broadcast. The
review showed that no live inbound path needs a broadcast accepted at a node's envelope path
(§Alternatives Considered), so the policy is removed and the rule is single. There is no such
type in the tree, and this document specifies none.

## Motivation

**The dispatcher is complete, and at the time this RFC was written the nodes did not use it.**
`ReferenceDispatcher`'s acceptance check set runs, in order: the canonical-DID re-validation of
`from_did` (step 1), the TTL ceiling (step 2), the expiry check (step 3), the served-kind check
(step 4), the recipient check (step 4b), the response-authorization-presence rule (step 4c), the
envelope-id replay check and the per-sender nonce check (step 5), the authorization verification
(step 6), and then the handler. The entry point is `ReferenceDispatcher::admit` (and
`admit_with_signer` where the verified signer is needed); `dispatch()` calls `admit` first.

**Every production node skipped steps 1–5 and 4c.** The four specialized nodes called
`verify_all()` and went straight to their handler:

| Node                   | Call site                                                          | State now                        |
| ---------------------- | ------------------------------------------------------------------ | -------------------------------- |
| Wallet node            | `crates/octo-wallet-node/src/node.rs` `handle_envelope`            | calls `admit` before the handler |
| Capability issuer node | `crates/octo-capability-issuer-node/src/node.rs` `handle_envelope` | calls `admit` before the handler |
| Identity resolver node | `crates/octo-identity-resolver-node/src/node.rs` `handle_envelope` | calls `admit` before the handler |
| Reputation anchor node | `crates/octo-reputation-anchor-node/src/node.rs` `handle_envelope` | calls `admit` before the handler |

`verify_all` in `crates/octo-protocol/src/dispatch.rs` verifies authorizations and nothing else.
Before this RFC's implementation landed, a production node would:

- accept an envelope whose `expires_at_unix_ms` is in the past;
- accept an envelope whose TTL exceeds the node's ceiling;
- accept an envelope addressed to a **different node**;
- accept an envelope of a `payload_kind` it does not serve;
- accept the **same envelope twice** (no replay defence);
- accept a **reused nonce** from the same sender;
- accept an envelope whose wire version is not the current one.

Those are the failures this RFC closes, and the four specialized nodes now call `admit` before
selecting a handler.

**Why this is the substrate's problem and not the wallet's.** The wallet hit the recipient half
of this: it built a rule of its own for naming a recipient, because the substrate's rule was
not merely wrong but _not running_. A wallet that talks only to a substrate node gets no
protection; a wallet that talks to another wallet gets the wallet's rules. The two meshes
disagree about the protocol, and the substrate's side of the disagreement is "no checks at all".
Fixing this in the wallet would fix one implementation of two.

**What RFC-0872 actually promised.** RFC-0872 promised **two** receiver-side obligations — the
recipient check (Rule G5.1) and the empty-authorization rule for responses (Rule G5.4) — and
recorded, in §Security Considerations, that the dispatcher did not yet perform them:

> "the recipient check of Rule G5.1 — the response's `to_node_id` names one node, and the
> receiver checks that it is the receiver — which the dispatcher does **not perform today** and
> which the implementing mission must add."

That is the whole of the promise. RFC-0872 did **not** promise that the replay, TTL, expiry,
served-kind, or version checks run on a node's inbound path; those checks live in the dispatcher
and were never on the node path. RFC-0872's error table marks `InvalidRecipient` as "a variant
that does not exist today; the implementing mission adds it", and its version history records that
the variant and the dispatcher's check were added. What was **not** added was the call: no
production node calls the dispatcher. The gap this document closes is that call — and it closes
the other checks on the way, because the dispatcher is the implementation that already exists.

## Roles and Authorities

No authority is granted or revoked by this document. The roles below are the ones the envelope
already has. Revision 1.0 added a **Relay** role, and a per-node choice of which recipients to
admit; revision 1.1 removes that role and that choice together (§Alternatives Considered).

| Role          | Identifier                          | Authority Scope                                                        | Who may assume it                                                          | Who may revoke it                                                     | Lifecycle                                                 | Source/Ref                      |
| ------------- | ----------------------------------- | ---------------------------------------------------------------------- | -------------------------------------------------------------------------- | --------------------------------------------------------------------- | --------------------------------------------------------- | ------------------------------- |
| Receiver      | the node that received the envelope | none — accepts or refuses an envelope on the check set's terms         | the transport, by delivering an envelope to the node's registered receiver | nobody; the receiver's admission decision is not withdrawable         | stateless per envelope; the node's lifetime as a receiver | RFC-0872 §Roles and Authorities |
| Sender        | the holder of the sending key       | none — may cause an envelope to be delivered                           | whoever holds the sender's key                                             | the holder, by rotating or discarding the key                         | stateless                                                 | RFC-0872 §Roles and Authorities |
| Responder     | the node that answers a request     | none — answers a `Direct`-addressed response                           | the receiver, by answering a request it admitted                           | nobody                                                                | stateless                                                 | RFC-0872 Rule G5.1              |
| Node operator | the deployment's operator           | admin (configuration) — the node's identity, served kinds, TTL ceiling | the deployment, at node construction                                       | the deployment, by restarting the node with a different configuration | bounded by the node's lifetime                            | RFC-0871 §Roles and Authorities |

**Role transitions.** No role in this document has an internal state machine: every role is
stateless per envelope, and the only state the document introduces is the node's replay cache
(§Lifecycle Requirements). The one transition that exists is the node's own configuration
transition:

| From                           | To                            | Trigger                                                    | Deterministic? | Side Effects                                                                        | Signing requirement                                         |
| ------------------------------ | ----------------------------- | ---------------------------------------------------------- | -------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| A node with no derived node id | A node with a derived node id | the operator restarts the node with an identity configured | yes            | the node's inbound path becomes enforceable; envelopes addressed to it are admitted | none — the identity's key is the node's, not the operator's |

**Out-of-scope roles.** The **peer table** — the substrate's `$OCTO_HOME/mesh/peers.toml` — is
out of scope, as are the transport adapters (Layer D) and every node's business logic. This
document governs _which envelopes reach a handler_, not _what a handler does_. The **quota
router** is out of scope for the check set because it runs a separate inbound regime over its own
envelope handling (§Implicit Assumptions Audit, A2) — not because it has no inbound path. The
**authorization regimes** of RFC-0957 and RFC-0958 are out of scope: this document states what
the substrate does **not** verify, and leaves those verifications to their own specifications
(§Future Work, FW-0875-6).

### Role/Authority Coverage Table

| Role             | Identifier                          | Authority Scope                   | Lifecycle                                                      | Source/Ref                                    |
| ---------------- | ----------------------------------- | --------------------------------- | -------------------------------------------------------------- | --------------------------------------------- |
| Receiver         | the node that received the envelope | none                              | stateless per envelope; the node's lifetime as a receiver      | RFC-0872 §Roles and Authorities               |
| Sender           | the holder of the sending key       | none                              | stateless                                                      | RFC-0872 §Roles and Authorities               |
| Responder        | the node that answers a request     | none                              | stateless                                                      | RFC-0872 Rule G5.1                            |
| Node operator    | the deployment's operator           | admin (configuration)             | bounded by the node's lifetime; revoked by restarting the node | RFC-0871 §Roles and Authorities               |
| The check set    | `octo_protocol::dispatch::admit`    | none (a pure admission predicate) | stateless except for the process-local replay cache            | this document, Rule G5.9                      |
| The quota router | the mesh's own inbound regime       | none (out of scope here)          | its own; FW-0875-3 tracks the reconciliation                   | this document, §Implicit Assumptions Audit A2 |

The scope vocabulary is BLUEPRINT's (`none`, `admin`): this document grants **no** authority and
revokes none. The operator's `admin` scope is over the node's **configuration** — its identity,
its served kinds, and its TTL ceiling — and Rule G5.12 is what makes that configuration
load-bearing: a node whose identity is absent refuses every inbound envelope.

## Specification

### System Architecture

```mermaid
graph TB
    IN["inbound envelope"] --> VER["check 1: wire-version gate"]
    VER --> ADMIT["checks 2-9: admission checks<br/>(the acceptance check set)"]
    ADMIT -->|reject| ERR["Err(ProtocolError::…)"]
    ADMIT -->|reserve| RES["replay reservation<br/>(atomic with checks 8-9)"]
    RES --> AUTH["check 10: authorization<br/>(signature verified; vector not empty)"]
    AUTH -->|fail| ROLL["release the reservation"]
    AUTH -->|pass| HANDLER["payload handler"]
    HANDLER --> RESP["response envelope<br/>(Direct, Rule G5.1)"]
    NOTE["the dispatcher's check set"] -.-> ADMIT
```

The **admission step** is a single choke point. It runs before any handler is selected, and a
handler is reached only through it. The dispatcher is one implementation of the step; a node MAY
have another implementation of the same step, but it MUST implement the same checks.

The reservation is drawn as its own step because it is the only step with a rollback: an envelope
that fails the authorization check gives its envelope id and nonce back.

### Data Structures

**No new wire type.** The check set operates on the envelope RFC-0871 already defines.

**No new public type.** Revision 1.0 proposed a `RecipientPolicy` enum on `ReferenceDispatcher`.
It is removed: the recipient rule is single and fail-closed, so there is nothing to configure
(§Alternatives Considered). The dispatcher keeps its existing private fields, and this
document adds no field to `DispatcherConfig`, so no existing public signature changes
(RFC-0981's D3 later adds `authorization_signature_only_kinds` for its own rule).

**Two existing constructors become test-only helpers, and their names stop describing their
behaviour.** `DispatcherConfig::permissive()` (`crates/octo-protocol/src/dispatch.rs:186-193`)
sets `node_id: None` and an empty served-kind list, and `test_dispatcher()`
(`crates/octo-protocol/src/dispatch.rs:1060-1062`) is built on it. Under Rule G5.12 a dispatcher
with no node id **refuses every envelope**, so after this document "permissive" describes the
constructor's _configuration_ — no node id, no served-kind restriction — and not its _verdicts_.
Phase 1 therefore marks both helpers **test-only** and deprecates them, and migrates the tree's
own call sites in the same change, so that no production wiring can reach them by accident
(§Implementation Phases, Phase 1). Deprecation is a documentation attribute and not a signature
change, so Design Goal G2 (0 changes to existing public signatures) still holds; the _meaning_
of the two constructors changes, and this paragraph is where that change is stated.

**One internal state change.** The replay cache's `seen_envelope_ids` set and `seen_nonces` map
gain an _in-flight_ reservation state. A reservation is an ordinary entry in the same set and map,
inserted under the same lock that performed the lookup, and removed again if the authorization
check fails. No new collection, no new public method, and no change to the cache's shape: the
reservation is the entry, and the rollback is its removal.

### Algorithms

#### The acceptance check set

> **Rule G5.9 (acceptance check set).** A receiver MUST run the acceptance check set on an
> inbound envelope **before** any handler for that envelope is selected or invoked. The check
> set is the ordered sequence of checks below, and a receiver MUST reject the envelope at the
> first check that fails. A receiver MUST NOT invoke a handler for an envelope that has not
> passed the check set.

| #   | Check                                                                                                                    | Fails with                           | Source                                                                                                          |
| --- | ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------ | --------------------------------------------------------------------------------------------------------------- |
| 1   | the envelope's `version_tag` is the current wire version (`VERSION_TAG_V2`)                                              | `ProtocolError::UnsupportedVersion`  | RFC-0870 §14.1; RFC-0871 §Data Structures; `NodeEnvelope::verify_version`                                       |
| 1b  | `envelope_id` equals `compute_envelope_id(&envelope)` — the id is a commitment to the envelope's own fields, not a claim | `ProtocolError::EnvelopeIdMismatch`  | RFC-0871 §Algorithms step 2; RFC-0872 Rule G5.5; `DeterministicEnvelope::verify` does the same for the DOT path |
| 2   | `from_did` is a syntactically well-formed DID                                                                            | `ProtocolError::InvalidDid`          | RFC-0871 §Adversary Analysis A7; RFC-0873 Rule F8                                                               |
| 3   | `expires_at_unix_ms` does not exceed the receiver's TTL ceiling                                                          | `ProtocolError::TtlCeilingExceeded`  | RFC-0871 §Adversary Analysis A4                                                                                 |
| 4   | the envelope has not expired                                                                                             | `ProtocolError::Expired`             | RFC-0871 §Test Vectors TV2                                                                                      |
| 5   | `payload_kind` is one the receiver serves                                                                                | `ProtocolError::UnknownPayloadKind`  | RFC-0871 §Adversary Analysis A5                                                                                 |
| 6   | the recipient is the receiver's own node id                                                                              | `ProtocolError::InvalidRecipient`    | RFC-0872 Rule G5.1; this document                                                                               |
| 7   | a response carries at least one authorization                                                                            | `ProtocolError::AuthorizationFailed` | RFC-0872 Rule G5.4                                                                                              |
| 8   | the envelope id has not been seen                                                                                        | `ProtocolError::ReplayDetected`      | RFC-0871 §Adversary Analysis A1, §Test Vectors TV3                                                              |
| 9   | the `(from_did, nonce)` pair has not been seen                                                                           | `ProtocolError::NonceReuse`          | RFC-0871 §Adversary Analysis A6                                                                                 |
| 10  | the authorization vector is not empty, and every `Authorization::Signature` in it verifies (logical AND)                 | `ProtocolError::AuthorizationFailed` | RFC-0871 §Adversary Analysis A6; this document, Rule G5.10                                                      |

**Check 1b — the envelope-id recomputation, added in v1.5.** `envelope_id` is
`BLAKE3-256(canonical_ser(envelope_without_id))`, so it is a **commitment** to
`nonce`, `expires_at_unix_ms`, `to_node_id`, `payload_kind`, `version_tag` and
the payload. A receiver that does not recompute it verifies a signature over a
**claimed** digest, and every one of those fields is unauthenticated: a captured
signed envelope can be re-addressed or re-kinded and still verify, and an
authorization vector containing no `Authorization::Signature` replays without
limit behind a fresh id and a fresh nonce, because checks 8 and 9 key on the id
and on `(from_did, nonce)` and nothing binds either to the sender.

The check runs **immediately after the version gate**, before the replay
reservation and before the authorization vector is trusted, so a forged id never
occupies a seen-set slot and never reaches a handler. `DeterministicEnvelope`,
the DOT transport envelope, has always recomputed `derive_envelope_id` before
verifying — which is what makes the m15 guard's assertion meaningful for
adapters. The `NodeEnvelope` path had no equivalent until this check.

**This is what makes RFC-0872's transitive-coverage claim true.** RFC-0872 states
that the expiry "is covered by the response's signature, transitively:
`compute_envelope_id` hashes the envelope with the expiry field included, and
the signature covers the envelope id". That held only if a receiver recomputed
the id, and none did. On every path that runs this check set it now holds. It
does **not** hold on a receive path that never calls `admit` at all — the
quota-router handler's receive path is one, and is tracked separately.

**The order is the dispatcher's order, with the version gate prepended.** The version gate is a
single byte comparison against a constant and is the cheapest check there is, so it runs first: a
pre-cutover receipt is rejected as an unsupported version rather than being examined for expiry
or authorship. The remaining nine checks keep the dispatcher's relative order — the TTL and
expiry checks are two integer comparisons against the receiver's clock and run before the
recipient check, so that an expired envelope is refused as expired rather than as misaddressed;
the replay and nonce checks run before the authorization check because they are the two that must
be consulted **even when the envelope is otherwise well-formed**, and because consulting them
before the (relatively expensive) signature verification keeps a replaying peer from spending the
receiver's verification budget.

**Check 1 is a version gate, and check 2 is a shape check.** `NodeEnvelope::build` validates the
version at _construction_; a received envelope is borsh-decoded and bypasses that validation, and
`NodeEnvelope::verify_version` (`crates/octo-protocol/src/envelope.rs:131-141`) — the runtime gate
that hard-rejects pre-cutover receipts — is called nowhere in the dispatch path today. Its
contract is RFC-0870 §14.1: `Ok(())` only for V2, `Err(UnsupportedVersion(v))` for V1 and for
any other value. Check 1 makes it a check of the check set.

Check 2 is `validate_canonical_did`, which is a **shape** check: `did:octo:z` followed by 43–44
base58 characters. The canonical form and the signature form are syntactically identical
(RFC-0872 Rule G1.2), so **check 2 cannot detect a form mismatch**, and it does not claim to. The
substrate's own module comment claiming that this step is a defence against "A7 DID spoofing via
legacy form" is not supported by the code and is not relied on by this document. The form rules
live in RFC-0873 Rule F8 and in the boundary that owns the field.

#### What check 10 verifies — and what it does not

> **Rule G5.10 (authorization verification is signature-only, and the authorization vector MUST
> NOT be empty).** Check 10 verifies every `Authorization::Signature` in the envelope, and
> nothing else. A `Capability` or a `Proof` authorization MUST NOT be treated as verified by this
> document's check set, and a receiver MUST NOT apply an envelope's effect on the strength of a
> `Capability` or a `Proof` authorization alone: the consuming handler MUST verify that
> authorization under RFC-0957 or RFC-0958 before the envelope's effect is applied.
>
> In addition, check 10 MUST refuse an envelope whose authorization vector is **empty**, with
> `ProtocolError::AuthorizationFailed`. The check set admits no envelope that carries no
> authorization at all.

The substrate's `verify_all` accepts `Authorization::Capability` and `Authorization::Proof` **on
presence alone** (`crates/octo-protocol/src/dispatch.rs:637-657` — "Layer 1 placeholder: accept
presence, defer to extension on dispatch"). `Authorization::ThresholdSignature` is checked only
structurally (the signers list is non-empty; no BLS verification runs). An envelope with **zero**
authorizations would pass the signature loop vacuously, because the loop iterates over an empty
vector; **the empty case is therefore closed by this rule**, and the empty vector is refused
rather than admitted.

Three consequences follow, and this document states each of them rather than letting a reader
infer the opposite:

1. **An envelope with no authorization at all is refused** — by check 10, with
   `AuthorizationFailed`. This is new in revision 1.2; revision 1.1 let it through, and the
   consequence was the authorization-stripping path (§Security Considerations (the replay-attack entry)).
2. **A capability-only envelope is admitted but is not authenticated by this check set.** A
   capability token that is expired, revoked, or aimed at another key passes all ten checks.
3. **A threshold-signature envelope is not cryptographically verified by this check set.**

This document does not change the substrate's verification behaviour for the authorization
**kinds** it can see; it states it accurately and records the gap as future work (FW-0875-6).
Making check 10 fail closed on unverified authorization _kinds_ is the alternative, and it is
rejected here only because it would refuse envelopes the owning specifications have not yet
taught the substrate to verify — a decision that belongs to the specifications that own those
authorization kinds, and which is tracked as FW-0875-6 rather than silently taken here. The
**empty** case is different: an envelope with no authorization has nothing to verify, and
admitting it is what makes an authorization-stripped copy of a captured envelope admissible.

#### The recipient check

> **Rule G5.11 (recipient).** The recipient of an inbound envelope MUST be
> `RecipientRef::Direct(the receiver's node id)`, compared as **32 raw bytes**. Every other
> recipient form MUST be refused with `ProtocolError::InvalidRecipient`.

**This rule is amended by RFC-0876's Rule G5.20**, and the amendment is the only change to it:
Rule G5.20 admits `RecipientRef::Named(the receiver's own canonical DID)` on a **request**, and
refuses everything else — including a `Domain` and a `Broadcast`. The rule remains **single**,
with no policy dimension and no per-node configuration, and it is still fail-closed. Until
RFC-0876's Rule G5.20 is applied (see §Promotion Path, Condition 2), this document's Rule G5.11
stands on its own terms.

The comparison is exact and involves **no DID form resolution**, because the form that carries a
node id is not a DID at all. RFC-0872 §Data Structures binds each field to one identity form:

| Field                                 | Identity form                | Payload                            |
| ------------------------------------- | ---------------------------- | ---------------------------------- |
| `RecipientRef::Direct`                | `IdentityForm::NodeId`       | the raw 32-byte public key         |
| `RecipientRef::Domain`                | `IdentityForm::CanonicalDid` | `mint(public_key)` → `raw_to_wire` |
| `NodeEnvelope.from_did`               | `IdentityForm::SignatureDid` | `base58btc(public_key)`            |
| `Authorization::Signature.signer_did` | `IdentityForm::SignatureDid` | `base58btc(public_key)`            |

So:

- **`Direct`.** The receiver's node id **is** its public key (`identity.public_key_bytes_array()`).
  The comparison is 32-byte equality against the receiver's own key. There is nothing to decode
  and no DID form to resolve.
- **`Domain`.** **Refused.** The slot carries a canonical DID (RFC-0873 Rule F1: a field whose
  meaning is "which identity" carries the canonical DID), whose payload is a BLAKE3 hash of the
  key — **not** the key. The hash is not invertible, so a receiver can never recover a node id
  from a `Domain` slot, and it MUST NOT try. A receiver performs **no comparison** against a
  `Domain` slot under this rule: the slot is refused at the recipient step, whatever it carries.
  `Domain` is a fan-out target, and fan-out is not what a node's envelope path admits.
- **`Named`.** Admitted only by **RFC-0876's Rule G5.20**, which amends this rule, and only on a
  request, and only when the slot names the receiver's own canonical DID. This document specifies
  no `Named` form of its own; the variant, its comparison, and its role gate are RFC-0876's
  (Rules G5.18 and G5.20).
- **`Broadcast`.** Refused. No live inbound path needs a broadcast admitted at a node's envelope
  path (§Alternatives Considered).
- **Any other `Direct`.** Refused: it names a node that is not this one.

> **Rule G5.12 (fail closed on a missing node id).** A receiver that has no node id MUST refuse
> every inbound envelope with `ProtocolError::InvalidRecipient`, and MUST report the
> misconfiguration at construction.
>
> **The receiver path's dispatcher MUST be configured from the node's own configuration.** A node
> MUST install on its registered receiver path a dispatcher that carries (i) **that node's own
> node id**, (ii) **that node's own served kinds**, in a list that is **not empty**, and (iii)
> **the node's configured TTL ceiling**. A node MUST NOT install a dispatcher whose `node_id` is
> `None`, and MUST NOT install a dispatcher whose served-kind list is empty, because an empty
> served-kind list is **permissive** in the substrate (`DispatcherConfig::serves` returns `true`
> for every kind when the list is empty) and the served-kind check would then be vacuous on the
> live inbound path.

The substrate's dispatcher sets `node_id` in the constructor as `Some(node.node_id)`
(`crates/octo-wallet-node/src/node.rs:193-211` and the same in the other three nodes), and its
recipient check is inside `if let Some(local_node_id) = self.config.node_id` — so a dispatcher
without a node id silently performs **no** recipient check, with no log line and no error.
Revision 1.0 recorded that as a misconfiguration risk; revision 1.1 makes it fail closed,
because the other nine checks running while the recipient check is quietly absent is a worse
posture than the RFC claims.

**Before Phase 2 the registered receiver path did not use the node's configured dispatcher.**
Each node's `self_clone_to_receiver` built a **fresh** node whose dispatcher was
`default_dispatcher()`
(`crates/octo-wallet-node/src/node.rs:547-566`, `crates/octo-capability-issuer-node/src/node.rs:497`,
`crates/octo-reputation-anchor-node/src/node.rs:480`,
`crates/octo-identity-resolver-node/src/node.rs:742`), and each `default_dispatcher` is built
from `DispatcherConfig::permissive()`
(`crates/octo-wallet-node/src/node.rs:154`, `crates/octo-capability-issuer-node/src/node.rs:208`,
`crates/octo-reputation-anchor-node/src/node.rs:195`,
`crates/octo-identity-resolver-node/src/node.rs:297`), whose `node_id` is `None` and whose
served-kind list is empty. Implementing Phase 2 literally would therefore have put **every**
inbound envelope into Rule G5.12's fail-closed case — all four nodes would refuse all
traffic — and would have left check 5 inert, because an empty served-kind list serves
everything.

**Phase 2 is implemented:** each node's `self_clone_to_receiver` installs the node's own
`dispatcher_for(node_id)` (`crates/octo-wallet-node/src/node.rs:193`,
`crates/octo-capability-issuer-node/src/node.rs:178`,
`crates/octo-reputation-anchor-node/src/node.rs:165`,
`crates/octo-identity-resolver-node/src/node.rs:252`, which also receives the resolver's
registry), so the dispatcher on the live inbound path carries the node's own served kinds and
its own node id, and Rule G5.12's second paragraph is the normative form of it. The TTL ceiling
the receiver installs is the node's configured ceiling; the substrate exposes it as the
`DispatcherConfig::permissive()` default of 3600 s (`crates/octo-protocol/src/dispatch.rs:186-193`)
and as a public field on `DispatcherConfig`, so a node MAY tighten it, but the receiver path
MUST NOT install a ceiling the node's own senders do not respect.

> **Rule G5.13 (the sender's obligations on the fields the check set reads).** A sender MUST set
> `from_did` to the **signature form** of its own key (RFC-0872 §Data Structures; and RFC-0873
> Rule F2, which reserves the signature form for the envelope's `from_did` and `signer_did`
> fields), and MUST set `expires_at_unix_ms` to a finite value within the receiving node's TTL
> ceiling. A sender that addresses an envelope to a node it can name only by canonical DID MUST
> use the form RFC-0876 defines.

`from_did` carries the signature form because the **response** path recovers the requester's
node id from it: `node_id_from_signature_did` (`crates/octo-protocol/src/node.rs:507-525`)
base58-decodes the DID payload and takes those bytes as the raw key. A sender that puts the
canonical form in `from_did` therefore has its response addressed to the _hash_ rather than to
the key, and the requester refuses that response with `InvalidRecipient`. Check 2 cannot detect
this — the two forms are syntactically identical (RFC-0872 Rule G1.2) — so it is a sender-side
conformance obligation, and this rule states it.

**The resolver's outbound envelope is a live violation of Rule G5.13, and this document says so.**
`RemoteResolverBackend::resolve_via` builds its outbound request as
`RecipientRef::Domain(WireDid::new(hop_did))` with `expires_at_unix_ms = u64::MAX` and
`authorization = vec![]` (`crates/octo-identity-resolver-node/src/backend.rs:200-206`). Under the
check set that envelope is refused **three times** by the receiving node — at check 3, because
`u64::MAX` exceeds any TTL ceiling; at check 6, because a `Domain` recipient is refused by
the single recipient rule; and at check 10, because it carries no authorization at all
(Rule G5.10). Its `from_did` is also a placeholder
derived from the envelope id rather than from a key
(`crates/octo-identity-resolver-node/src/backend.rs:147-160`).

> **Rule G5.14 (the resolver's outbound request).** The identity resolver's outbound request
> envelope MUST carry a finite expiry within the receiving node's ceiling, MUST carry a
> `Authorization::Signature` under the resolver's own key, and MUST be addressed with a form the
> receiver admits: `RecipientRef::Direct(hop node id)` when the hop's node id is known, and the
> RFC-0876 form when only the hop's canonical DID is known. Until RFC-0876 lands, the resolver
> cannot address a hop by canonical DID, and its remote chain walk over the network does not
> satisfy the check set.

Rule G5.14 is an implementing obligation of this document (§Implementation Phases, Phase 2). It
is stated here rather than deferred because the resolver's outbound envelope is the substrate's
own traffic, and a check set that its own substrate violates is not a check set.

**The addressing clause is discharged by RFC-0876; the other two clauses are not.** RFC-0876's
Rule G5.20 amends this document's Rule G5.11 to admit `RecipientRef::Named(the receiver's own
canonical DID)` on a request, and the resolver's hop request therefore becomes
`RecipientRef::Named(hop_did)` — that is the discharge of Rule G5.14's addressing clause. The
**expiry** clause (a finite expiry within the receiving node's ceiling) and the
**authorization** clause (an `Authorization::Signature` under the resolver's own key) remain
**this document's**, and RFC-0876 does not touch them: a `Named`-addressed request is still
refused at check 3 for an unbounded TTL and at check 10 for an empty authorization vector. The
two documents' audits agree on this: RFC-0876's A8 records that the resolver's backend changes
because of Rule G5.14, not because of RFC-0876 itself.

#### The replay reservation

> **Rule G5.15 (atomic reservation).** Checks 8 and 9 and the recording of the envelope id and
> the `(from_did, nonce)` pair MUST be performed **under one lock**, as a single operation. A
> receiver MUST reserve the envelope id and the nonce pair before the authorization check, and
> MUST release the reservation if the authorization check fails.

Before this rule was implemented, the dispatcher's code dropped the cache lock between the
lookup and the record: it looked up the envelope id and the nonce under the lock, dropped the
lock, verified the authorization, and then re-acquired the lock to record. Two concurrent
deliveries of the **same** envelope therefore both passed check 8, both verified, both recorded,
and **both reached the handler**. Revision 1.0 claimed at-most-once on the strength of "the id
is recorded before the handler runs"; that claim was false under concurrency, and this is the
case concurrency exists for. The implemented `admit_impl` (dispatch.rs:806-830) performs the
lookup, the reservation and the record under one lock.

Under Rule G5.15 the sequence is: take the lock; look up the envelope id and the nonce; if either
is present, refuse; insert the reservation for both; release the lock; verify the authorization;
on success the reservation stands, on failure the reservation is removed. A concurrent duplicate
sees the reservation and is refused with `ReplayDetected`.

> **Rule G5.16 (the concurrency guarantee, stated exactly).** Within one process, and subject to
> the reservation lock, **at most one delivery of a given envelope id reaches a handler**. The
> guarantee is per process and per envelope id. It does **not** hold across a restart: the replay
> state is in-memory and process-local (§Lifecycle Requirements), so after a restart the same
> envelope is admissible again and its effect may be applied twice.

Two limits of the reservation are stated rather than hidden:

- **The rollback is fail-closed in one direction.** If the authorization check fails, the
  reservation is released and the envelope id is admissible again — but a concurrent copy that
  arrived while the reservation was held was already refused with `ReplayDetected`. A peer may
  therefore see a refusal for an envelope whose first copy was refused for a different reason.
  This is the safe direction: the alternative (keeping the reservation) would let a forged
  envelope consume a legitimate envelope's id, which is what revision 1.0's ordering was for.
- **The reservation does not survive a crash.** A crash between the reservation and the
  handler's effect loses the reservation with the process.

#### The sender's retry obligation

> **Rule G5.17 (a retry is a fresh envelope).** A sender MUST NOT re-drive an envelope id or a
> `(from_did, nonce)` pair that the receiver has already admitted. A retry MUST use a **fresh
> envelope id and a fresh nonce**.

Once an envelope is admitted, its id and its nonce are spent: the id is in the replay set, and
the nonce is in the nonce map. A sender that retries with the same id is refused with
`ReplayDetected`; a sender that retries with a fresh id but the same nonce is refused with
`NonceReuse`. A sender that retries after a _refusal_ before admission consumed no state, but
the simplest conforming behaviour — and the one this document requires — is a fresh envelope
either way.

**The fresh-id requirement is a rule about sender discipline, not a property of the derivation.**
The envelope id is computed over the envelope **with the authorization cleared**
(`compute_envelope_id`, `crates/octo-protocol/src/signing.rs:43-50`: the envelope is cloned, its
`envelope_id` is zeroed, and its `authorization` is set to an empty vector before it is hashed).
So a **corrected** envelope — one whose signature is fixed, whose authorization is replaced, or
whose authorization is stripped — has the **same envelope id and the same nonce** as the original.
The id commits to the envelope's other fields, and to nothing about its authorization.

Two consequences follow, and both are stated here rather than left to the reader:

1. **A retry MUST use a fresh envelope id because the rule says so**, not because the derivation
   would produce one. An implementation that assumed "correcting the envelope changes the id"
   would let a corrected retry reuse an id the receiver has already seen, and be refused at
   check 8 for the wrong reason.
2. **An authorization-stripped copy of a captured envelope has the original's id and nonce.** It
   therefore passes checks 8 and 9, and it would reach a handler with no authorization at all —
   which is why Rule G5.10 refuses an empty authorization vector, and why the rollback in Rule
   G5.15 releases the id the stripped copy had reserved (§Security Considerations, "Replay
   attacks"; §Adversary Analysis).

If the envelope id is ever to commit to the authorization, that is a **wire-form** change owned by
RFC-0871, and it is tracked as FW-0875-9 rather than assumed here.

The requester owns the retry, and the node does not report the handler's outcome: a requester
that sees a transport-level failure cannot distinguish "the node refused the envelope" from "the
node admitted it and the handler then failed". That ambiguity is unchanged by this document and
is tracked as FW-0875-8.

#### The admission step as an additive API

The check set is exposed as one additive method on the dispatcher. The dispatcher already has a
public method surface; a new method is additive and breaks nothing:

```rust
impl ReferenceDispatcher {
    /// Run the acceptance check set (RFC-0875 Rule G5.9) and return `Ok(())`
    /// only if the envelope is admissible.
    ///
    /// `dispatch` is `admit` followed by the handler step. A node whose
    /// handlers are not the dispatcher's echo handler calls `admit` first
    /// and then dispatches by payload kind.
    pub fn admit(&self, envelope: &NodeEnvelope) -> Result<(), ProtocolError>;
}
```

`dispatch` becomes `admit` followed by the existing echo handler. The behaviour of `dispatch` is
unchanged; the check set is now separately callable, which is what a node with its own handlers
needs.

### Lifecycle Requirements

The check set is stateless except for the two caches it consults. Those caches are the
dispatcher's own, and this document gives them their lifecycle explicitly.

| Actor            | State                                     | Transition                                                                                    | Trigger              | Deterministic        | Side effect                                   |
| ---------------- | ----------------------------------------- | --------------------------------------------------------------------------------------------- | -------------------- | -------------------- | --------------------------------------------- |
| Receiver         | the admission step                        | no state                                                                                      | per inbound envelope | yes, given the clock | none beyond the two caches                    |
| Validation cache | the set of seen envelope ids              | reserve before the authorization check; release on an authorization failure; otherwise insert | an admitted envelope | yes                  | the set grows; the eviction policy is below   |
| Validation cache | the map of seen `(from_did, nonce)` pairs | reserve before the authorization check; release on an authorization failure; otherwise insert | an admitted envelope | yes                  | entries expire with the envelope's own expiry |

**The replay state is process-local and in-memory.** `ValidationCache::new()` is created per
dispatcher (`crates/octo-wallet-node/src/node.rs:203-208` and the same in the other three nodes), and
the cache holds two in-memory collections. A restart empties them. The consequence is stated
plainly and is not softened elsewhere in this document:

> **The at-most-once property holds within one process lifetime only.** After a restart, an
> envelope that was admitted before the restart is admissible again, and its effect may be
> applied a second time. A receiver that must survive restarts without re-applying an effect
> MUST persist or re-derive its replay state.

The persistence mechanism is **not** specified by this document: choosing it (a durable log, a
ledger, an epoch-scoped derivation) is a design question with its own trade-offs, and it is
tracked as FW-0875-1 together with the bound on the set's growth.

**The envelope-id set carries no expiry, and it is bounded by insertion order.** The substrate
caps it at `MAX_SEEN_ENVELOPE_IDS = 65_536` (`crates/octo-protocol/src/dispatch.rs:233`), evicting
the oldest id in `record_envelope_id`, so an evicted id is admissible again — the bounded replay
window v1.5 records. Persistence across a restart is still absent and remains FW-0875-1; the
residual is recorded in §Security Considerations and in §Implicit Assumptions Audit as a
resource-availability assumption.

### Determinism Requirements

The check set is deterministic given the receiver's clock, the receiver's configuration, the
receiver's replay state, and the envelope. The order of the checks is fixed by Rule G5.9, so two
receivers with the same clock, the same configuration and the same replay state reach the same
verdict on the same envelope. No check depends on randomness, on iteration order of a hash map,
or on network state.

The reservation (Rule G5.15) is the one place where the receiver's own state is consulted, and
the distinction is stated exactly. **Checks 1–7, 9 and 10 do not depend on whether another copy
of the same envelope is in flight.** **Check 8 does, by design** — the reservation is an
insertion under a lock, so a second copy of an envelope whose first copy is in flight finds the
id present and is refused with `ReplayDetected`. Two receivers with the same clock and
configuration reach the same verdict; one receiver and two concurrent copies of one envelope
reach **different** verdicts, and that is the point of the reservation.

### RFC-0008 Execution Class Mapping

| Operation                                | Class | Rationale                                                  |
| ---------------------------------------- | ----- | ---------------------------------------------------------- |
| Check 1 (wire version)                   | A     | byte comparison against a constant                         |
| Check 2 (DID well-formedness)            | A     | pure parse                                                 |
| Checks 3, 4 (TTL ceiling, expiry)        | A     | integer comparison against the clock                       |
| Check 5 (served kind)                    | A     | set membership                                             |
| Check 6 (recipient)                      | A     | 32-byte comparison against the receiver's own key          |
| Check 7 (response authorization present) | A     | emptiness test                                             |
| Checks 8, 9 (replay, nonce)              | A     | set and map membership, guarded by a mutex                 |
| Check 10 (signature authorization)       | B     | cryptographic verification, deterministic but cost-bearing |

The check set as a whole is Class A apart from check 10, which is Class B. The dispatcher's
overall class is unchanged by this document.

### Error Handling

Every check fails with a variant `ProtocolError` already has. **No new variant is added**, which
is a deliberate constraint: a caller that handles `ProtocolError` keeps working, and no
consumer needs a new match arm.

| Condition                                      | Error                                | Notes                                                                              |
| ---------------------------------------------- | ------------------------------------ | ---------------------------------------------------------------------------------- |
| The wire version is not the current one        | `ProtocolError::UnsupportedVersion`  | new **check**; the variant already exists (`crates/octo-protocol/src/error.rs:93`) |
| `from_did` is not a well-formed DID            | `ProtocolError::InvalidDid`          | unchanged from the dispatcher's step 1; a **shape** check, not a form check        |
| TTL above the receiver's ceiling               | `ProtocolError::TtlCeilingExceeded`  | unchanged                                                                          |
| The envelope has expired                       | `ProtocolError::Expired`             | unchanged                                                                          |
| A payload kind the receiver does not serve     | `ProtocolError::UnknownPayloadKind`  | unchanged                                                                          |
| A recipient that is not this node's node id    | `ProtocolError::InvalidRecipient`    | unchanged; the recipient rule is now single and fail-closed                        |
| A response with no authorization               | `ProtocolError::AuthorizationFailed` | unchanged                                                                          |
| An envelope id already seen                    | `ProtocolError::ReplayDetected`      | unchanged                                                                          |
| A `(from_did, nonce)` pair already seen        | `ProtocolError::NonceReuse`          | unchanged                                                                          |
| A signature authorization that does not verify | `ProtocolError::AuthorizationFailed` | unchanged; **this covers `Authorization::Signature` only**                         |
| An envelope with **no** authorization at all   | `ProtocolError::AuthorizationFailed` | new **check** in revision 1.2 (Rule G5.10); the variant already exists             |

**The diagnostic must name the expected recipient.** A refusal with `InvalidRecipient` should
say what the receiver expected (its own node id, and under RFC-0876 its own canonical DID), so
that a peer that names the wrong form sees the difference between "you named the wrong thing"
and "you named me correctly and I refused you for another reason".

**The error table does not imply authentication.** A caller that receives `Ok(())` from the
admission step knows that the envelope is admissible and that it carries **some** authorization.
It does **not** know that the envelope was authenticated: check 10 verifies
`Authorization::Signature` only, and a capability-only or proof-only envelope is admitted on
presence alone. See §Algorithms (check 10) and §Security Considerations.

## Performance Targets

| Operation                         | Target                                                                                                                                                   | Rationale                                                                                                                                                                                                                                                                                                                 |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The check set, excluding check 10 | < 50 µs per envelope at p99 on the reference node; at most two cache mutations on the admission path, and at most four on the authorization-failure path | ten checks: one byte comparison, one parse, two integer comparisons, two membership tests, one 32-byte comparison, one emptiness test, two cache lookups — no IO. The reservation inserts the envelope id and the nonce pair (two mutations) and, on an authorization failure, removes both again (two more) — Rule G5.15 |
| Check 10                          | one ed25519 verification per `Authorization::Signature`                                                                                                  | unchanged from today; the node already paid it                                                                                                                                                                                                                                                                            |
| The envelope-id set               | one insert per admitted envelope                                                                                                                         | unchanged in shape; the growth is now load-bearing                                                                                                                                                                                                                                                                        |
| Cache allocations                 | at most one `String` copy of `from_did` per admitted envelope, for the nonce map's key (`(String, [u8; 32])`)                                            | the nonce map's key owns the sender's DID; the envelope-id set allocates nothing                                                                                                                                                                                                                                          |

The admission step adds the checks the node was not running. The dominant cost is check 10, which
the node already paid. The remaining cost is a mutex-guarded set and map lookup, a couple of
integer comparisons, a 32-byte comparison, and one set membership test.

## Implicit Assumptions Audit

| Assumption                                                                                                                                       | Where Relied Upon                                          | Blast Radius if False                                                                                                                                                                                           | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The dispatcher's check set is the right check set                                                                                                | §Algorithms (Rule G5.9)                                    | high — this document makes it mandatory everywhere                                                                                                                                                              | verified against RFC-0871 §Adversary Analysis A1, A4, A5, A6 and §Test Vectors TV2, TV3, RFC-0872 Rules G5.1 and G5.4, RFC-0873 Rules F1, F2 and F4, and the dispatcher's own steps 1–6; the wire-version gate is added because `verify_version` exists but is called nowhere                                                                                                                                                                                                       |
| The four specialized nodes are the production receivers of RFC-0871 envelopes                                                                    | §Implicit Assumptions (this table), §Implementation Phases | high — a fifth node would be unenforced; this is why Design Goal G1 is scoped to the **specialized** nodes                                                                                                      | verified: the four node crates each register one receiver and call `admit` before their handler. **The quota router is a fifth receiver**, with a separate inbound regime over its own envelope handling (`crates/quota-router-core/src/node/handler.rs` `on_receive`, `crates/quota-router-core/src/node/envelope_v2.rs`); RFC-0981's D11 later makes its `New` branch call `admit_with_signer`, while the broadcast-admission reconciliation of the two regimes remains FW-0875-3 |
| The transport delivers envelopes to a node regardless of recipient                                                                               | §Algorithms (Rule G5.11)                                   | high — if the transport already filtered by recipient, the recipient check would be redundant                                                                                                                   | verified: the transport hands the payload to every registered receiver in registration order, and no `RecipientRef` reference exists anywhere in `octo-transport/src/`; the nodes register a receiver at `crates/octo-wallet-node/src/node.rs:198-200` and the receiver is what decides                                                                                                                                                                                             |
| The nodes' `handle_envelope` is the only inbound path                                                                                            | §Algorithms (Rule G5.9)                                    | medium — a second path would remain unchecked                                                                                                                                                                   | verified for the four nodes named above; each registers one receiver (`register_receiver`)                                                                                                                                                                                                                                                                                                                                                                                          |
| The clock the check set reads is the node's own                                                                                                  | §Algorithms (checks 3, 4)                                  | low — a skewed clock changes the TTL verdict                                                                                                                                                                    | ACCEPTED RISK: the TTL ceiling and expiry are already the dispatcher's semantics; this document does not change the clock's source. Deadline for closure: the substrate's clock RFC                                                                                                                                                                                                                                                                                                 |
| **Operator trust** — the operator configures the node's identity, served kinds, and TTL ceiling correctly                                        | §Algorithms (Rules G5.11, G5.12), §Implementation Phases   | medium — a node configured without an identity is refused by Rule G5.12 (fail closed), so the blast radius is availability, not confidentiality                                                                 | mitigated: Rule G5.12 fails closed and the construction-time misconfiguration is reported; the served-kind and TTL-ceiling settings remain operator-controlled                                                                                                                                                                                                                                                                                                                      |
| **Platform trust** — the design assumes no trusted external platform                                                                             | §Specification                                             | none — the check set runs on the node's own clock, its own key, and its own configuration                                                                                                                       | no external platform is consulted; no action needed                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| **Network partition** — the design assumes connectivity between roles                                                                            | §Algorithms (Rule G5.17), §Future Work (FW-0875-8)         | medium — a partition strands a request; the requester retries with a fresh envelope id and nonce, and cannot distinguish a refusal from a handler failure                                                       | ACCEPTED RISK: the retry ambiguity is unchanged by this document. Deadline for closure: FW-0875-8                                                                                                                                                                                                                                                                                                                                                                                   |
| **Upgrade safety** — the design assumes all peers tolerate the refusals the check set produces                                                   | §Compatibility, §Implementation Phases                     | high — during a mixed-version rollout, an enforcing node refuses envelopes that a non-enforcing peer still sends, and the peer sees a refusal where it saw acceptance                                           | see §Compatibility's upgrade-safety entry; the rollout is staged per node role, and a rollback is a **code rollback of that node** — this document specifies no on/off switch (there is none), so the check set is enabled or disabled by the version the node runs                                                                                                                                                                                                                 |
| **Configuration** — the node's identity is present and yields a 32-byte key, and the receiver path's dispatcher is built from that configuration | §Algorithms (Rule G5.12), §Implementation Phases           | high — a node without a usable identity refuses every inbound envelope; a receiver path that installs a dispatcher with no node id (or with an empty served-kind list) refuses everything, or serves every kind | mitigated: fail closed by Rule G5.12, with the misconfiguration reported at construction; the four nodes' constructors require an identity for the receiver role, and each node's `self_clone_to_receiver` installs the node's own `dispatcher_for(node_id)` — `default_dispatcher()` is a test-only helper after this document                                                                                                                                                     |
| **Identity stability** — the node's key does not change under a live envelope's flight                                                           | §Algorithms (Rule G5.11), §Algorithms (Rule G5.13)         | medium — key rotation changes the node id, so envelopes addressed to the old id are refused and responses addressed by the old `from_did` form are misaddressed                                                 | mitigated: a rotation is a new node id (RFC-0872 §Roles and Authorities); in-flight envelopes across a rotation are refused, which is the safe direction                                                                                                                                                                                                                                                                                                                            |
| **Resource availability** — the replay set's memory is available and bounded                                                                     | §Lifecycle Requirements, §Security Considerations          | high — the envelope-id set is bounded at 65 536 with oldest-first eviction, so an evicted id is replayable; persistence across a restart is absent                                                              | ACCEPTED RISK: persistence is FW-0875-1; the bound's replay residual is stated in §Security Considerations. Deadline for closure: FW-0875-1                                                                                                                                                                                                                                                                                                                                         |

## Security Considerations

**Consensus attacks.** None. This document governs admission of envelopes; it does not touch
consensus, stake, or a chain's state transitions.

**Economic exploits.** None directly. The check set admits or refuses envelopes before a handler
sees them; it does not move value. It does, however, become the place where a **replay** is
stopped, and a replay of a value-bearing request is an economic attack vector. The replay
window's limits are stated below.

**Proof forgery.** Out of scope for the check set as it stands. An `Authorization::Proof` is
accepted on presence alone (check 10), so a forged proof reaches a handler. RFC-0958 owns the
verification; FW-0875-6 tracks it.

**Replay attacks.** This is the check the document calls most valuable, and it is also the check
with the most qualified guarantee.

- _Within a process_, under the reservation lock, at most one delivery of a given envelope id
  reaches a handler (Rule G5.16). Concurrent duplicate delivery is refused with
  `ReplayDetected`.
- _Across a restart_, the guarantee is gone: the replay state is in-memory, so a captured
  envelope re-delivered after a restart is admissible again, and its effect may be applied twice.
  A receiver that must survive restarts MUST persist or re-derive its replay state (FW-0875-1).
- _Across a crash_ between the reservation and the handler's effect, the reservation is lost with
  the process, with the same consequence.
- The **envelope-id set is bounded at 65 536 with oldest-first eviction**, so a replayed
  envelope whose id was evicted is admitted again; the nonce map expires with the envelope's
  own expiry and is bounded by the TTL ceiling times the request rate.
- _**An authorization-stripped copy of a captured envelope.**_ The envelope id is computed over
  the envelope **with the authorization cleared** (`compute_envelope_id`,
  `crates/octo-protocol/src/signing.rs:43-50`), so a copy whose authorization has been removed
  carries the **original's** envelope id and nonce. Under revision 1.1 such a copy would pass
  checks 8 and 9, carry **no** authorization, pass check 10 **vacuously**, and reach a handler;
  and because it would then be admitted, its id would be spent, so the legitimate signed copy
  that followed would be refused with `ReplayDetected`. **Revision 1.2 closes that path**: check
  10 refuses an envelope whose authorization vector is empty (Rule G5.10), and the rollback in
  Rule G5.15 releases the id the stripped copy had reserved, so the legitimate copy is admitted
  afterwards. What remains is that the id is **not a commitment to the authorization**
  (FW-0875-9), and that the replay window defends against the byte-identical copy, not against
  every modified copy.

**Determinism violations.** None introduced. Every check is a pure function of the envelope, the
receiver's configuration, the receiver's clock, and the receiver's own state. Two receivers with
the same clock and the same configuration reach the same verdict on the same envelope.

**What changes about what an attacker can do.** Before this document, an attacker who could get
an envelope to a node could get anything in it to the node's handler: an expired envelope, an
envelope addressed to somebody else, an envelope the node does not serve, the same envelope
twice, a nonce reused by the same sender, and a pre-cutover receipt. Each of those is now
refused before the handler runs. The most valuable of these is the replay window: without it, a
captured request envelope can be re-delivered for as long as the attacker likes, and the
requester's own nonce discipline cannot prevent it because the attacker re-sends a byte-identical
envelope.

**The check set is not authorization, and the document says so where it counts.** Passing the
check set means "this envelope is admissible". It does **not** mean "this envelope is
authenticated". Check 10 verifies `Authorization::Signature` and nothing else; a capability-only
or proof-only envelope passes the whole set (§Algorithms, Rule G5.10). An envelope with **no**
authorization at all is now **refused** (Rule G5.10), so the residual gap is the _kind_ of
authorization, not its absence. Any deployment that relies on capability or proof authorization
for its security must enforce it in the handler until FW-0875-6 lands.

**The handler contract follows from that.** A handler that treats "the check set admitted it" as
"the envelope is authorized" is wrong in the same way in both halves: an admitted envelope may
carry only a capability or only a proof, which this layer does not verify. The handler MUST
verify the authorization it needs, before it applies the envelope's effect.

**The residual risks, stated plainly.**

- **The replay state is not durable** — at-most-once holds within a process lifetime only.
- **The envelope-id set grows without bound** and the check set makes the growth load-bearing.
- **The TTL ceiling is enforced against the receiver's clock.** A node whose clock is wrong
  refuses live envelopes or accepts dead ones. That is a property of the clock, not of the
  check set, and it is unchanged.
- **A node without a usable identity refuses every inbound envelope** (Rule G5.12). That is
  fail-closed and deliberate, and it is an availability cost, not a confidentiality one. The
  same applies to a receiver path that installs a dispatcher with **no node id** or with an
  **empty served-kind list** — the first refuses everything, the second serves every kind and
  makes check 5 vacuous (Rule G5.12).
- **Enforcing the check set changes what peers observe.** A peer that today sends an expired
  envelope, an envelope addressed to another node, a pre-cutover receipt, or the same envelope
  twice, will start seeing refusals. That is the point of the document, but it is a behaviour
  change on the wire and it is stated here so that it is not discovered as an outage.

## Adversarial Review

Multi-round adversarial review per BLUEPRINT §Adversarial Review Process. Rounds are recorded in
`docs/reviews/`, and the final summary lands in §Version History.

| Round | Findings | CRITICAL | HIGH | MEDIUM | LOW | Outcome                                                  |
| ----- | -------- | -------- | ---- | ------ | --- | -------------------------------------------------------- |
| 1     | 21       | 3        | 6    | 8      | 4   | all closed in revision 1.1 — see the closure table below |
| 2     | 15       | 1        | 3    | 9      | 2   | all closed in revision 1.2 — see the closure table below |

Round 2 re-verified revision 1.1 against the tree and re-judged the 21 round-1 findings:
**16 CLOSED, 5 PARTIALLY CLOSED** (R1-6, R1-7, R1-13, R1-20, R1-21), and 15 new findings
(1 CRITICAL, 3 HIGH, 9 MEDIUM, 2 LOW). All 20 are closed in revision 1.2; the five
partially-closed round-1 findings are completed here and marked as such in the round-1 table.

### Round 1 closure table

Every finding of round 1 (`docs/reviews/rfc-0875-adversarial-review-r1.md`) and how revision 1.1
closes it. "Disagree" marks the two findings whose _stated reason_ this document does not accept;
both are still closed. Five rows were re-judged **PARTIALLY CLOSED** by round 2 (R1-6, R1-7,
R1-13, R1-20, R1-21) and are **completed in revision 1.2**; those rows say so.

| Finding | Severity | Closure in revision 1.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| R1-1    | CRITICAL | Closed. The `backend.rs` citation is corrected: it builds the resolver's **outbound request** — `RecipientRef::Domain`, `expires_at_unix_ms = u64::MAX`, `authorization = vec![]` — not a broadcast response. The RFC now states that this envelope is refused three times (check 3, the TTL ceiling; check 6, the recipient; and, since revision 1.2, check 10, the empty authorization vector), carries the explicit implementing obligation **Rule G5.14**, and makes RFC-0876 a **required** dependency for Phase 2 on the resolver.                                                                                                                     |
| R1-2    | CRITICAL | Closed. **Rule G5.15** specifies the reservation as atomic with the lookup, under one lock, with a rollback on authorization failure; **Rule G5.16** states the concurrency guarantee exactly, and §Lifecycle Requirements states the restart limit.                                                                                                                                                                                                                                                                                                                                                                                                         |
| R1-3    | CRITICAL | Closed. **Rule G5.10** restates the check: `Authorization::Signature` only. `Capability`, `Proof`, and `ThresholdSignature` are stated to be unverified by this layer; FW-0875-6 tracks the RFC-0957 and RFC-0958 verifications. The **empty**-authorization case, which revision 1.1 merely disclosed, is **closed** in revision 1.2: Rule G5.10 refuses an envelope whose authorization vector is empty, and §Algorithms, §Error Handling and §Security Considerations say so.                                                                                                                                                                             |
| R1-4    | HIGH     | Closed by **removing the `Relay` policy** (see §Alternatives Considered for the evidence). No live inbound path needs a broadcast admitted at a node's envelope path.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| R1-5    | HIGH     | Closed. The RFC-0872 sentence is now quoted **in full** — including "which the dispatcher does **not perform today**" — and §Motivation narrows the claim to the two obligations RFC-0872 actually promised (the recipient check and the response-authorization rule).                                                                                                                                                                                                                                                                                                                                                                                       |
| R1-6    | HIGH     | Closed, and **completed in revision 1.2**. §Implementation Phases (Phase 2) enumerates the affected unit tests by name and file, states the fixture contract they must satisfy, and §Compatibility names the wire-visible error-variant change (`AuthorizationFailed` → `UnknownPayloadKind` for an unserved kind). Revision 1.1's enumeration held only the **21 node-crate tests**; revision 1.2 adds a second block — the substrate's own dispatcher tests in `crates/octo-protocol/tests/` — and a third — the resolver's chain-protocol test in `crates/octo-identity-resolver-node/tests/cross_node_chain.rs` — and adds both to §Key Files to Modify. |
| R1-7    | HIGH     | Closed, and **corrected in revision 1.2**. **Rule G5.11** specifies the comparison: `Direct` is 32 raw bytes against the receiver's own key, and every other form is refused. **The `Domain` bullet is corrected**: a `Domain` slot is **refused**, with no comparison performed and no attempt to resolve its payload (which is a hash, not a key); the form that names a node by canonical DID is RFC-0876's `Named`, admitted only by RFC-0876's Rule G5.20. **Rule G5.13** states the `from_did` obligation (signature form) that the response path depends on.                                                                                          |
| R1-8    | HIGH     | Closed. §Lifecycle Requirements states that the replay state is process-local and in-memory, and that at-most-once holds **within one process lifetime only**; FW-0875-2 is extended to cover durability as well as the bound.                                                                                                                                                                                                                                                                                                                                                                                                                               |
| R1-9    | HIGH     | Closed. §Implicit Assumptions Audit gains an **upgrade-safety** row, and §Compatibility gains an upgrade-safety entry covering rollout, mixed-version operation, and rollback.                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| R1-10   | MEDIUM   | Closed. The wire-version gate is added as **check 1** (§Algorithms), using the existing `ProtocolError::UnsupportedVersion`; the "full check set" wording is replaced by "named" and the count is now ten.                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| R1-11   | MEDIUM   | Closed. Check 2 is restated as a **shape** check that cannot detect a form mismatch, `ProtocolError::InvalidDid` is named in §Error Handling, and the "A7 DID spoofing" claim is dropped from §Implicit Assumptions Audit (A1).                                                                                                                                                                                                                                                                                                                                                                                                                              |
| R1-12   | MEDIUM   | Closed. **Rule G5.12** makes an unset node id **fail closed** with `InvalidRecipient` and requires the misconfiguration to be reported at construction. **Revision 1.2 carries the implementation consequence into the rule**: Rule G5.12's second paragraph requires the **receiver path's** dispatcher to be configured with the node's own node id, its own non-empty served-kind set, and the node's TTL ceiling, because the registered receiver path today installs a permissive dispatcher with no node id (§Algorithms, Rule G5.12).                                                                                                                 |
| R1-13   | MEDIUM   | Closed, and **corrected in revision 1.2**. **Rule G5.17** states the sender's retry obligation (a retry is a fresh envelope id and a fresh nonce), and the requester-side ambiguity is recorded as FW-0875-8. Revision 1.1 justified the rule with a claim the code contradicts; revision 1.2 states the code's actual behaviour — the envelope id is computed **with the authorization cleared** (`crates/octo-protocol/src/signing.rs:43-50`), so the fresh-id requirement is **sender discipline**, not a property of the derivation.                                                                                                                     |
| R1-14   | MEDIUM   | Closed. A2 now states that the quota router is a **fifth receiver** with a separate inbound regime, and is out of scope because it does not run the dispatcher's check set. **Disagree with the review's stated reason**: the quota router _does_ receive RFC-0871 `NodeEnvelope`s (`crates/quota-router-core/src/node/envelope_v2.rs` builds `octo_protocol::NodeEnvelope`), so the review's reason — "its envelope is not an RFC-0871 `NodeEnvelope`" — is wrong; the accurate reason is the separate check set. FW-0875-3 tracks the reconciliation.                                                                                                      |
| R1-15   | MEDIUM   | Closed. The audit table is re-shaped to BLUEPRINT's four columns (`Assumption`, `Where Relied Upon`, `Blast Radius if False`, `Mitigation / Status`) and the missing categories are added: operator trust, platform trust, network partition, upgrade safety, configuration, identity stability, resource availability.                                                                                                                                                                                                                                                                                                                                      |
| R1-16   | MEDIUM   | Closed. §Roles and Authorities gains, per role, who may assume it and who may revoke it; the **Relay** role is removed with the policy; a role-transition table is added; the out-of-scope statement is extended to name the quota router and the RFC-0957 / RFC-0958 authorization regimes.                                                                                                                                                                                                                                                                                                                                                                 |
| R1-17   | MEDIUM   | Closed. The RFC-0872 citation is now `RFC-0872 §Security Considerations`; file-and-line citations remain only for **code**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| R1-18   | LOW      | Closed. §Error Handling names `ProtocolError::InvalidDid` for check 2.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| R1-19   | LOW      | Closed. The transport claim now cites `crates/octo-wallet-node/src/node.rs:198-200` (the `register_receiver` call).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| R1-20   | LOW      | Closed, and **corrected in revision 1.2**. §Performance Targets corrects the check count and names the `String` allocation, and gives measurable targets (p99 latency and cache-mutation counts). Revision 1.1's mutation count ("at most two") contradicted Rule G5.15's rollback; revision 1.2 states **two mutations on the admission path and four on the authorization-failure path**.                                                                                                                                                                                                                                                                  |
| R1-21   | LOW      | Closed, and **replaced in revision 1.2**. §Dependencies drops the self-certification and states the ordering explicitly; RFC-0876 is a **required** dependency. Revision 1.1's three-step ordering described advancing one member of the pair alone, which BLUEPRINT rule 5 forbids; revision 1.2 replaces it with the **2-Cycle Atomic Promotion** statement (§Dependencies, §Promotion Path Condition 1, §2-Cycle Atomic Promotion Tag) and names the reviewer board.                                                                                                                                                                                      |

### Round 2 closure table

Every finding of round 2 (`docs/reviews/rfc-0875-adversarial-review-r2.md`) and how revision 1.2
closes it. The five round-1 findings that round 2 re-judged as PARTIALLY CLOSED (R1-6, R1-7,
R1-13, R1-20, R1-21) are completed here, and their round-1 rows above say so.

| Finding | Severity | Closure in revision 1.2                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| R2-1    | CRITICAL | Closed. The pair is re-baselined: this document's recipient rule is **Rule G5.11** (Rule G5.10 is the authorization rule), and **RFC-0876's Rule G5.20** amends Rule G5.11 — §Status states the rule map (RFC-0872 G5.1–G5.7, this document G5.9–G5.17, RFC-0876 G5.18–G5.20), §Algorithms (Rule G5.11) names the amending rule and states that the rule has **no policy dimension**, and §Dependencies states that the dependency is **required in both directions**. Every reference to a recipient policy, to RFC-0876 amending "Rule G5.10", and to RFC-0876 being optional is gone; `RecipientPolicy` survives only in the sentences that record its **removal** (§Data Structures, §Alternatives Considered, §Version History). The three-step ordering is replaced by BLUEPRINT rule 5's atomic promotion (§Promotion Path, §2-Cycle Atomic Promotion Tag).                                                         |
| R2-2    | HIGH     | Closed. Rule G5.12 gains a second normative paragraph: the **receiver path's** dispatcher MUST be configured with the node's own node id, its own **non-empty** served-kind set, and the node's TTL ceiling, and MUST NOT be a `default_dispatcher()`/`DispatcherConfig::permissive()` one. The evidence is named (`self_clone_to_receiver` in all four node crates, `default_dispatcher()`, `DispatcherConfig::permissive()` with `node_id: None` and an empty served-kind list, `DispatcherConfig::serves` returning `true` for an empty list), and the fix each crate already half-writes (`dispatcher_for(&config)`) is named. §Data Structures states that `permissive()` and `test_dispatcher()` become test-only helpers, and §Implementation Phases Phase 2 and §Key Files to Modify carry the obligation with the files named.                                                                                    |
| R2-3    | HIGH     | Closed, and the design changes with it. Rule G5.17's justification is corrected to the code: the envelope id is computed **with the authorization cleared** (`crates/octo-protocol/src/signing.rs:43-50`), so a corrected or stripped envelope keeps the original's id and nonce, and the fresh-id requirement is **sender discipline**. The **authorization-stripped** copy is now closed by a normative rule: Rule G5.10 refuses an envelope whose authorization vector is **empty**, and Rule G5.15's rollback releases the id the stripped copy reserved. §Security Considerations carries the attack in the replay section, §Adversary Analysis carries it as an adversary, §Summary and §Error Handling are updated, and TV-0875-13 and TV-0875-14 are added. The consequence that the envelope id is not a commitment to the authorization is tracked as **FW-0875-9**, with the wire-form change left to RFC-0871. |
| R2-4    | HIGH     | Closed. Phase 2's test table gains two blocks: the **substrate's own dispatcher tests** (`crates/octo-protocol/tests/tv2_expired.rs`, `tv3_replay.rs`, `tv4_mixed_auth.rs`, `tv5_router_announce.rs`, `tv7_cross_domain.rs`, `tv_0870_version_tag.rs`) and the **resolver's chain-protocol test** (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs`, `remote_backend_asserts_domain_recipient_in_outbound_envelope`). Both are added to §Key Files to Modify, and §Compatibility names `tv7_cross_domain.rs` as a test whose subject this document forbids.                                                                                                                                                                                                                                                                                                                                                  |
| R2-5    | MEDIUM   | Closed. Rule G5.14's **addressing** clause is discharged by RFC-0876's Rule G5.20 — the resolver's hop request becomes `RecipientRef::Named(hop_did)` — and the discharge is stated in §Algorithms (Rule G5.14) and §Promotion Path Condition 3, which also states that the **expiry** and **authorization** clauses of Rule G5.14 remain **this document's** and are untouched by the amendment. RFC-0876's own A8 already records that the resolver's backend changes because of Rule G5.14.                                                                                                                                                                                                                                                                                                                                                                                                                             |
| R2-6    | MEDIUM   | Closed. The `Domain` bullet under Rule G5.11 is replaced: a `Domain` slot is **refused**, no comparison is performed, and the receiver MUST NOT try to resolve its payload. The bullet on `Named` says that only RFC-0876's Rule G5.20 admits it. The R1-7 closure row above is corrected to match.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| R2-7    | MEDIUM   | Closed. §Performance Targets now states **at most two cache mutations on the admission path and at most four on the authorization-failure path** (two inserts and two removals, Rule G5.15), which is the count the specified algorithm actually performs.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R2-8    | MEDIUM   | Closed. Every live reference to the bound-and-durability item is repointed from the reserved stub to **FW-0875-1** (§Summary, §Lifecycle Requirements, §Implicit Assumptions Audit, §Adversary Analysis, §Security Considerations, §Alternatives Considered), and **FW-0875-2** is restated in the closed idiom used by FW-0875-7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| R2-9    | MEDIUM   | Closed by dropping the unsupported claim: §Compatibility's upgrade-safety entry no longer says a stage is reversible by configuration. This document specifies **no** on/off switch — the check set is enabled or disabled by the **code version** a node runs — and the rollback is stated as a **code rollback of that node**, which weakens that node only, because the replay cache is process-local and holds nothing another node needs. The upgrade-safety row under §Implicit Assumptions Audit is corrected to match.                                                                                                                                                                                                                                                                                                                                                                                             |
| R2-10   | MEDIUM   | Closed. The cycle is **declared**: §Dependencies states that the pair is a **required 2-cycle**, cites **BLUEPRINT rule 5 (2-Cycle Atomic Promotion)**, names the **maintainer review board** as the board that owns the coupled-pair promotion, and states that the two documents **either both reach Accepted in the same Cycle or both stay at Draft**. The new **§Promotion Path** (Conditions 1–3) and **§2-Cycle Atomic Promotion Tag** sections carry the same.                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| R2-11   | MEDIUM   | Closed. Design Goal **G1** is restated as "run by every **specialized node's** envelope path", with the four node crates named in the Phase 2 list under §Implementation Phases, and with the quota router's separate regime named and tracked by FW-0875-3; §Summary and the §Adversary Analysis claim are qualified the same way; and assumption A2 under §Implicit Assumptions Audit records that the quota router is a fifth receiver.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| R2-12   | LOW      | Closed. §Roles and Authorities gains a **Role/Authority Coverage Table** with BLUEPRINT's five columns (`Role`, `Identifier`, `Authority Scope`, `Lifecycle`, `Source/Ref`), the scope values are drawn from the required vocabulary (`none`, `admin (configuration)`), and the main roles table's scope column leads with the same vocabulary.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| R2-13   | LOW      | Closed. §Status's first paragraph now says both things: the document **amends RFC-0872**, and it **is amended by RFC-0876** (its recipient rule), once both reach Accepted in the same Cycle. "No other RFC is amended" is retained, unambiguously.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| R2-14   | MEDIUM   | Closed. The `Relay` row's evidence is restated at the strength it has: clause (i) now distinguishes the transport's two inbound paths — the `request_response` path, where the reply is correlated by the pending map, and the mesh path, where a reply reaches every registered receiver and is refused at check 5 (the requester does not serve the chain-response kind) and at check 6 — and clause (iii) says "the only Broadcast-addressed envelopes the tree **produces in production** are the announce envelopes", naming the test-only Broadcast fixtures in the resolver's chain test.                                                                                                                                                                                                                                                                                                                           |
| R2-15   | MEDIUM   | Closed. §Determinism Requirements now opens with "the receiver's clock, the receiver's configuration, **the receiver's replay state**, and the envelope", and the reservation paragraph distinguishes the checks that do not depend on an in-flight copy (1–7, 9, 10) from the one that does (check 8, by design).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

## Adversary Analysis

The 5-Question Adversary Test.

| Question                             | Answer                                                                                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Who benefits?**                    | Every node that receives envelopes, and every peer that is on the receiving end of a replay. The attackers who lose are the ones relying on the unenforced state: a peer that re-sends an expired envelope, a peer that misaddresses, a peer that reuses a nonce, a peer that sends a pre-cutover receipt.                                                                                    |
| **What does it cost them?**          | One mutex-guarded set lookup, one map lookup, one 32-byte comparison, and a few integer comparisons per envelope — the cost the node was already paying in the dispatcher's tests.                                                                                                                                                                                                            |
| **What do they gain if successful?** | Nothing from the checks themselves: the check set refuses. An attacker gains exactly the cases the check set closes, and the check set closes all ten — **within one process**, and **per receiver**. Across a restart the replay window reopens (FW-0875-1), and the authorization kinds the check set does not verify remain open to a forged capability or proof (FW-0875-6).              |
| **What's our defense?**              | The ten checks of Rule G5.9, run in a fixed order before any handler, with the replay reservation atomic under one lock (Rule G5.15), the recipient rule single and fail-closed (Rules G5.11, G5.12), and an empty authorization vector refused (Rule G5.10).                                                                                                                                 |
| **What's the residual risk?**        | The replay state is not durable (at-most-once dies at a restart); the envelope-id set grows without bound; the clock's accuracy bounds the TTL verdicts; capability and proof authorizations are not verified by this layer; a node without an identity is unavailable. Each is stated in §Security Considerations, and the first, second, and fourth are tracked as FW-0875-1 and FW-0875-6. |

**Adversaries considered and rejected.** A **replay attacker**: re-sends a captured envelope
unchanged — refused by check 8, and by check 9 if only the nonce is fresh; a **concurrent**
duplicate is refused by the same check, because the reservation is taken before the authorization
check (Rule G5.15). A **misaddressing attacker**: sends an envelope naming another node — refused
by check 6. A **broadcast smuggler**: sends a broadcast envelope — refused by check 6, because no
live path needs one admitted. An **expired-envelope attacker**: sends a stale envelope hoping the
node's handler does not check — refused by check 4. A **kind-confusion attacker**: sends a payload
kind the node does not serve — refused by check 5. A **version-replay attacker**: re-sends a
pre-cutover receipt — refused by check 1. An **authorization-stripping attacker**: captures an
in-flight request, removes its authorization, and re-delivers the modified copy — the copy keeps
the original's envelope id and nonce, because the id is computed with the authorization cleared
(`crates/octo-protocol/src/signing.rs:43-50`), and it therefore passes checks 8 and 9; it is
**refused at check 10**, because the authorization vector is empty (Rule G5.10), and the
reservation it took is rolled back (Rule G5.15), so the legitimate signed copy is admitted
afterwards. A **crash-and-replay attacker**: lets a node crash
after the handler ran — **not** prevented across a restart; the replay state is in memory, so the
envelope is admissible again (FW-0875-1). Within a process, the crash cannot happen between the
reservation and the handler without also losing the reservation, and the reservation is what the
second delivery would trip over — but only for as long as the process lives.

## Compatibility

- **Wire form.** Unchanged. This document governs what a node does with an envelope it has
  received, not what the envelope looks like. The check set adds **no** field and changes **no**
  encoding.
- **Existing peers.** A peer that sends well-formed, live, correctly-addressed, signed envelopes
  is unaffected. A peer that sends expired envelopes, re-sends an envelope, misaddresses, sends
  a pre-cutover receipt, or broadcasts will start seeing refusals.
- **The wire-visible error variant changes for an unserved kind.** A node that today refuses an
  unserved payload kind with `ProtocolError::AuthorizationFailed` will, once the check set runs,
  refuse it with `ProtocolError::UnknownPayloadKind` (check 5 precedes check 10). Both are
  `ProtocolError` variants, so a caller that matches on the enum keeps compiling; a caller that
  matches on the **variant** sees a different variant for the same condition.
- **The recipient rule narrows.** Revision 1.0 proposed a `Relay` policy that would let a node
  admit mesh broadcasts. It is removed: the only admissible recipient is `RecipientRef::Direct` of
  the receiver's own node id. A peer that addressed a node by canonical DID is refused until
  RFC-0876's **Rule G5.20** is applied to this document's **Rule G5.11**, and RFC-0876 is a
  required dependency of Phase 2 for the resolver. The amendment is the only change: the rule
  stays single and fail-closed, with no policy dimension.
- **The resolver's own outbound envelope is out of compliance with the check set**, and the
  substrate's traffic is affected first: it is `Domain`-addressed, unbounded-TTL, and
  unauthenticated. **Rule G5.14** is the implementing obligation; until it is discharged, the
  resolver's remote chain walk does not interoperate with an enforcing node, and Phase 2 must not
  be enabled on a node that receives resolver traffic.
- **Upgrade safety.** The check set is a **behaviour** change on the inbound path of a node, not
  a wire change. During a rollout, an enforcing node and a non-enforcing node disagree: the
  enforcing node refuses what the non-enforcing node accepts. The rollout is therefore staged
  per node role, in the order §Implementation Phases gives. **This document specifies no on/off
  switch** — there is no configuration flag, no `DispatcherConfig` field, and no constructor
  argument that enables or disables the check set, and the recipient rule deliberately leaves
  "nothing to configure" (§Data Structures) — so a stage is reversed by a **code rollback of that
  node**, not by a configuration change.
  **Mixed-version operation is unsafe in one direction and safe in the other**: a non-enforcing
  node still accepts everything, so it cannot be broken by an enforcing peer; an enforcing node
  refuses an envelope a lax peer produced, and the lax peer's request fails with a refusal rather
  than with silence. A **rollback** of an enforcing node to non-enforcing code weakens that node
  only, and does not corrupt any shared state — the replay cache is process-local and holds no
  information another node needs. The **fork** case is the same as the mixed-version case: the
  two sides disagree about admissibility, and the disagreement surfaces as refusals, not as
  divergent state.
- **The response rule.** Unchanged (RFC-0872 Rule G5.1): a response is `Direct`-addressed.
- **The substrate's own test suite changes.** `crates/octo-protocol/tests/tv7_cross_domain.rs`
  asserts that a `Domain`-addressed envelope dispatches **successfully**; that is exactly what
  this document forbids, and the test is migrated in Phase 2 (§Implementation Phases, Phase 2;
  §Key Files to Modify).
- **Cross-RFC.** RFC-0872's dispatcher description is superseded by this document's §Algorithms;
  RFC-0872's error table's "the implementing mission must add it" notes are discharged by this
  document's §Implementation Phases. Every other section of RFC-0872 stands. RFC-0876's
  **Rule G5.20** amends this document's **Rule G5.11** once both documents reach Accepted in the
  same Cycle (§Promotion Path).
- **Layer.** Layer B (identity substrate and transport). The **API** is additive: one new method
  on `ReferenceDispatcher`, no change to any existing public signature, no new crate
  dependency. The **protocol** is not additive: this document makes ten checks mandatory on every
  node's inbound path, and that changes what a well-formed peer observes. It is stated here as
  what it is — a behaviour-breaking change to a Layer-B protocol, whose wire form is untouched.

## Test Vectors

```text
TV-0875-1 — admit() refuses an expired envelope.
  now = T; envelope.expires_at_unix_ms = T - 1
  -> admit() == Err(ProtocolError::Expired { .. })

TV-0875-2 — admit() refuses an envelope above the TTL ceiling.
  now = T; envelope.expires_at_unix_ms = T + (max_ttl_secs + 1) * 1000
  -> admit() == Err(ProtocolError::TtlCeilingExceeded { .. })

TV-0875-3 — admit() refuses an envelope addressed to another node.
  envelope.to_node_id = Direct(other_node_id)
  -> admit() == Err(ProtocolError::InvalidRecipient(..))

TV-0875-4 — admit() refuses a broadcast envelope, and a domain envelope.
  envelope.to_node_id = Broadcast
  -> admit() == Err(ProtocolError::InvalidRecipient(..))
  envelope.to_node_id = Domain(any_did)
  -> admit() == Err(ProtocolError::InvalidRecipient(..))

TV-0875-4a — admit() refuses an envelope when the receiver has no node id.
  config.node_id = None
  -> admit() == Err(ProtocolError::InvalidRecipient(..))

TV-0875-5 — admit() refuses a payload kind the node does not serve.
  config.served_kinds = [A]; envelope.payload_kind = B
  -> admit() == Err(ProtocolError::UnknownPayloadKind(..))

TV-0875-6 — admit() refuses a replayed envelope id.
  admit(env) == Ok(()); admit(env) == Err(ProtocolError::ReplayDetected(..))

TV-0875-7 — admit() refuses a reused (from_did, nonce) pair under a fresh envelope id.
  admit(env1) == Ok(()); env2 = env1 with a new envelope_id and the same nonce
  -> admit(env2) == Err(ProtocolError::NonceReuse { .. })

TV-0875-8 — admit() refuses a forged signature and does not consume the envelope id.
  admit(env with a bad signature) == Err(ProtocolError::AuthorizationFailed(..))
  admit(the same env with a good signature) == Ok(())

TV-0875-9 — admit() accepts a well-formed, live, correctly-addressed envelope.
  -> admit() == Ok(())

TV-0875-10 — the replay reservation is atomic: concurrent duplicates admit exactly one.
  two threads call admit(the same envelope) concurrently
  -> exactly one Ok(()); the other is Err(ProtocolError::ReplayDetected(..))

TV-0875-11 — admit() refuses a pre-cutover wire version.
  envelope.version_tag = VERSION_TAG_V1
  -> admit() == Err(ProtocolError::UnsupportedVersion(..))

TV-0875-12 — a capability-only envelope is admitted (and is NOT authenticated).
  envelope.authorization = vec![Authorization::Capability(..)]
  -> admit() == Ok(())   // and the handler must verify the capability itself

TV-0875-13 — admit() refuses an envelope with an empty authorization vector.
  envelope.authorization = vec![]
  -> admit() == Err(ProtocolError::AuthorizationFailed(..))

TV-0875-14 — an authorization-stripped copy of a captured envelope is refused, and the
             envelope id it reserved is released.
  env = a captured, validly signed request; stripped = env with authorization = vec![]
  note: the stripped copy carries the ORIGINAL's envelope_id and nonce, because
        compute_envelope_id clears the authorization before hashing
  admit(stripped) == Err(ProtocolError::AuthorizationFailed(..))   // check 10
  admit(env)     == Ok(())                                          // the rollback freed the id
```

## Alternatives Considered

| Alternative                                                                                         | Why not                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Have each node re-implement the checks itself                                                       | Rejected: four copies of ten checks is four places to forget one, and the substrate already has the implementation — it simply is not called. The point of this document is that the check set is _named_, not that it is _copied_.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Make `dispatch()` the only path, and give every node a handler registry so the dispatcher can route | Rejected **for this document**: it is the right end state — the dispatcher's step 7 is explicitly a stub to be replaced by real handlers — but it is a large change to four nodes' handler plumbing, and it mixes the check set with the routing change. `admit()` is the small change that closes the gap now; the registry is future work (FW-0875-4).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Enforce the check set in the transport adapter (Layer D)                                            | Rejected: the transport knows the peer set and the wire format; it does not know the receiver's identity, its served kinds, or its TTL ceiling. Putting the check set there inverts the dependency direction (Layer D would depend on Layer B's identity) and would give one transport all the nodes' configurations.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Enforce the check set in `octo-transport`'s `NetworkReceiver`                                       | Rejected for the same reason as above, and it has the same inversion: the transport is a Layer D adapter.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Drop the recipient check rather than give it a policy                                               | Rejected: an unenforced recipient check is how the gap arose. A node that does not know its own identity cannot check who addressed it, and that is exactly the case the check exists for. **Revision 1.1 keeps the check and makes it fail closed** (Rule G5.12), rather than adding a policy that could switch it off.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| **Keep the `Relay` policy (revision 1.0's choice)**                                                 | **Rejected, on the evidence.** No live inbound path needs a broadcast admitted at a node's envelope path: (i) the identity resolver's chain response is correlated by the **transport's** pending map, keyed by the request's envelope id, in the `request_response` path (`octo-transport/src/node_transport.rs:110-176`, `octo-transport/src/request_response.rs:10-14`) — and it is delivered to the awaiting caller there. The transport's **other** inbound entry point, `NodeTransport::dispatch` (`octo-transport/src/node_transport.rs:85`), hands a payload to **every** registered receiver, so a reply that arrives over the wire does reach `handle_envelope`; there it would be refused at check 5, because `IDENTITY_RESOLVE_CHAIN_RESPONSE` is not among the resolver's routed kinds, and at check 6 as well; (ii) the chain-response fixtures carry `vec![]` authorizations and would be refused by check 7 as well; (iii) the only Broadcast-addressed envelopes the tree **produces in production** are the announce envelopes (`crates/octo-protocol/src/node.rs:399-408`, `crates/quota-router-core/src/node/envelope_v2.rs`) — the Broadcast envelopes in `crates/octo-identity-resolver-node/tests/cross_node_chain.rs` and in the quota router's own tests are **test-only** fixtures — and no node serves an announce kind in its served-kind set (`crates/octo-wallet-node/src/lib.rs:87-93` and the equivalent in the other three nodes), so an announce is refused by check 5 regardless of the recipient rule. A policy that admits a broadcast buys nothing and opens the handler to mesh-wide traffic. |
| Reject every broadcast, and fix the resolver's chain protocol in the same change                    | **Accepted, in part.** Rejecting every broadcast is this document's rule. The resolver's outbound envelope is fixed by Rule G5.14 and Phase 2, which is a change to the resolver's wire behaviour — but a **required** one, because the check set breaks that traffic otherwise, and RFC-0876 is what makes the addressable form possible.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Leave the status quo and document the gap                                                           | Rejected: the gap is a real hole in the substrate's own protocol surface, and RFC-0872 already recorded the two receiver obligations that were not performed. Documenting a promise the code does not keep is what produced the situation.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Bound the envelope-id set now (a hard cap, or an LRU)                                               | Deferred to FW-0875-1: the growth is a pre-existing property that this document makes load-bearing, but the right bound is a policy question (what does a node do with an envelope it has seen before the horizon?). Naming a bound in this document would fix an answer without the review that answer deserves.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Make check 10 fail closed on capability and proof authorizations                                    | Deferred to FW-0875-6, and named in §Algorithms: the verifications belong to RFC-0957 and RFC-0958, and this document states plainly what is **not** verified rather than implying that it is.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Leave an envelope with an **empty** authorization vector admissible (revision 1.1's behaviour)      | **Rejected in revision 1.2.** An empty vector has nothing to verify, so check 10 passed it vacuously, and the envelope id is computed **with the authorization cleared** (`crates/octo-protocol/src/signing.rs:43-50`) — so an attacker who strips a captured envelope's authorization produces a copy with the original's id and nonce, which is then **admitted** and consumes the id, and the legitimate signed copy is refused with `ReplayDetected`. Rule G5.10 refuses the empty vector, and Rule G5.15's rollback releases the id the stripped copy reserved. The cost of the rule is one refusal of an envelope that had nothing to say for itself.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

## Implementation Phases

### Phase 1 — the check set, exposed

- `crates/octo-protocol/src/dispatch.rs`: extract steps 1–6 of `dispatch` into a public `admit`
  method; `dispatch` becomes `admit` followed by the existing echo handler; prepend the
  wire-version gate (check 1) to the sequence; make the replay check and the recording one
  atomic operation under one lock, with the rollback on an authorization failure (Rule G5.15).
- The recipient check loses its `if let Some(local_node_id)` escape: an unset node id refuses the
  envelope (Rule G5.12).
- Check 10 refuses an envelope whose authorization vector is empty (Rule G5.10), before the
  signature loop runs, so that the empty case is not decided by vacuity.
- `DispatcherConfig::permissive()` and `test_dispatcher()` become **test-only** helpers and are
  marked as such (deprecation), with the tree's own call sites migrated in the same change. Their
  _names_ describe the configuration they carry, not the verdicts they produce after Rule
  G5.12 (§Data Structures).
- Unit tests TV-0875-1 … TV-0875-14, including the concurrent reservation test (TV-0875-10),
  the empty-authorization refusal (TV-0875-13), and the authorization-stripped copy (TV-0875-14).

### Phase 2 — the nodes

- **Landed.** The four specialized nodes call `admit` before their handler dispatch. Their
  `handle_envelope` used to call `verify_all` and route by kind; it now calls `admit` and routes
  by kind.
- The nodes' constructors require an identity for the receiver role, and report the
  misconfiguration at construction when one is absent (Rule G5.12).
- **The receiver path installs the node's own dispatcher** (Rule G5.12, second paragraph). Each
  node's `self_clone_to_receiver` (`crates/octo-wallet-node/src/node.rs:547-566`,
  `crates/octo-capability-issuer-node/src/node.rs:497`,
  `crates/octo-reputation-anchor-node/src/node.rs:480`,
  `crates/octo-identity-resolver-node/src/node.rs:742`) built a **fresh** node whose dispatcher
  was `default_dispatcher()` — a `DispatcherConfig::permissive()` one, with **no node id** and an
  **empty** served-kind list. It now installs the node's own `dispatcher_for(node_id)`
  (`crates/octo-wallet-node/src/node.rs:193`,
  `crates/octo-capability-issuer-node/src/node.rs:178`,
  `crates/octo-reputation-anchor-node/src/node.rs:165`,
  `crates/octo-identity-resolver-node/src/node.rs:252`), so the dispatcher on the live inbound
  path carries the node's **node id**, the node's **own served kinds** (a non-empty list), and
  the node's **TTL ceiling**. Without this, Rule G5.12 refuses every inbound envelope at every
  node and check 5 stays vacuous.
- **The resolver's outbound envelope is brought into compliance** (Rule G5.14): a finite expiry
  within the receiving node's ceiling, a `Authorization::Signature` under the resolver's own key,
  and a recipient the receiver admits — `Direct(hop node id)` when the hop's node id is known,
  and RFC-0876's `Named(hop_did)` when only the canonical DID is known, which is the form
  RFC-0876's Rule G5.20 admits. **This phase is blocked on RFC-0876 for the resolver**
  (§Dependencies, §Promotion Path).
- **The nodes' existing unit tests are migrated.** The check set breaks them, and the migration
  is part of the phase, not a follow-up. The fixture contract is:

  > A node-level envelope fixture MUST be addressed `RecipientRef::Direct(the node's own node
id)` and MUST carry a live expiry (`now + 60 s` or similar). The node under test MUST be
  > configured with an identity, so that the node id exists. A fixture MUST carry **at least one**
  > authorization, and it MUST carry an `Authorization::Signature` that verifies under the
  > fixture's key: an envelope with an **empty** authorization vector is refused by check 10
  > (Rule G5.10), and a capability-only fixture is admitted without being authenticated, so
  > neither proves anything about the check set.

  The affected tests, by crate and by name:

  | Crate                                            | Test                                                                      |
  | ------------------------------------------------ | ------------------------------------------------------------------------- |
  | `crates/octo-wallet-node/src/node.rs`            | `handle_envelope_rejects_unsupported_payload_kind`                        |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_mint_registers_a_holder_record`                                 |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_resolve_did_refuses_a_did_this_node_cannot_resolve`             |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_resolve_did_answers_for_the_nodes_own_did`                      |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_sign_reaches_the_sign_handler`                                  |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_attenuate_reaches_the_attenuate_handler`                        |
  | `crates/octo-wallet-node/src/node.rs`            | `envelope_paid_query_verify_is_refused_because_the_payload_has_no_holder` |
  | `crates/octo-capability-issuer-node/src/node.rs` | `handle_envelope_rejects_unsupported_payload_kind`                        |
  | `crates/octo-capability-issuer-node/src/node.rs` | `handle_envelope_routes_capability_issue`                                 |
  | `crates/octo-capability-issuer-node/src/node.rs` | `handle_envelope_refuses_capability_issue_without_an_identity`            |
  | `crates/octo-capability-issuer-node/src/node.rs` | `handle_envelope_routes_capability_revoke`                                |
  | `crates/octo-capability-issuer-node/src/node.rs` | `handle_envelope_routes_capability_lookup`                                |
  | `crates/octo-reputation-anchor-node/src/node.rs` | `envelope_anchor_query_is_refused_rather_than_scored_zero`                |
  | `crates/octo-reputation-anchor-node/src/node.rs` | `handle_envelope_rejects_unsupported_payload_kind`                        |
  | `crates/octo-identity-resolver-node/src/node.rs` | `handle_envelope_rejects_unsupported_payload_kind`                        |
  | `crates/octo-identity-resolver-node/src/node.rs` | `handle_envelope_uses_injected_registry_when_provided`                    |
  | `crates/octo-identity-resolver-node/src/node.rs` | `handle_envelope_defaults_to_in_memory_registry_when_omitted`             |
  | `crates/octo-identity-resolver-node/src/node.rs` | `envelope_register_refuses_without_a_coordinator`                         |
  | `crates/octo-identity-resolver-node/src/node.rs` | `envelope_revoke_refuses_without_a_coordinator`                           |
  | `crates/octo-identity-resolver-node/src/node.rs` | `envelope_resolve_chain_reaches_the_chain_handler`                        |
  | `crates/octo-identity-resolver-node/src/node.rs` | `envelope_resolve_with_chain_reaches_its_handler`                         |

  **The substrate's own dispatcher tests.** These build a dispatcher directly
  (`DispatcherConfig::permissive()` or a literal `DispatcherConfig`), so Rule G5.12's fail-closed
  rule, Rule G5.11's single recipient rule, and Rule G5.10's empty-authorization refusal change
  their verdicts:

  | Crate                                               | Test                                       | Why it breaks                                                                                                                                                                                                                 |
  | --------------------------------------------------- | ------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `crates/octo-protocol/tests/tv2_expired.rs`         | `tv2_rejects_expired_envelope`             | the dispatcher is built with `DispatcherConfig::permissive()` — **no node id** — so Rule G5.12 refuses the envelope with `InvalidRecipient` before the expiry check                                                           |
  | `crates/octo-protocol/tests/tv3_replay.rs`          | `tv3_rejects_replayed_envelope`            | `test_dispatcher()` is permissive — the same fail-closed refusal comes first                                                                                                                                                  |
  | `crates/octo-protocol/tests/tv4_mixed_auth.rs`      | `tv4_accepts_capability_plus_signature`    | `test_dispatcher()` — the same refusal comes first                                                                                                                                                                            |
  | `crates/octo-protocol/tests/tv4_mixed_auth.rs`      | `tv4_rejects_when_signature_fails`         | `test_dispatcher()` — the refusal is now `InvalidRecipient`, not `AuthorizationFailed`                                                                                                                                        |
  | `crates/octo-protocol/tests/tv5_router_announce.rs` | `tv5_wallet_node_advertises_served_kinds`  | the dispatcher's `node_id` is `None` — the served-kind refusal is now preceded by the fail-closed recipient refusal                                                                                                           |
  | `crates/octo-protocol/tests/tv7_cross_domain.rs`    | `tv7_cross_domain_envelope_echoes_payload` | the envelope is `RecipientRef::Domain`-addressed **and** carries `vec![]` authorizations; Rule G5.11 refuses the `Domain` recipient and Rule G5.10 refuses the empty authorization vector, so the dispatch no longer succeeds |

  `crates/octo-protocol/tests/tv_0870_version_tag.rs` was re-checked and is **not** broken: it
  calls `verify_version` and the build-time path directly and asserts no dispatch verdict. It
  stays in the file list because check 1 is where the version gate moves to.

  **The resolver's chain-protocol test.** `crates/octo-identity-resolver-node/tests/cross_node_chain.rs`
  asserts that the resolver's outbound hop request is `RecipientRef::Domain`-addressed
  (`remote_backend_asserts_domain_recipient_in_outbound_envelope`). Rule G5.11 refuses a
  `Domain` recipient, and RFC-0876's Rule G5.20 is what admits the `Named(hop_did)` form in its
  place; the test is migrated in the same phase as the resolver's outbound envelope (Rule G5.14).

  Three semantic shifts travel with the migration, and the migrated tests must assert the new
  outcomes: a fixture with `expires_at_unix_ms = 0` is now refused with `Expired` (check 4) and
  a `Broadcast` recipient with `Expired` (check 6); the four
  `handle_envelope_rejects_unsupported_payload_kind` tests, which today assert
  `ProtocolError::AuthorizationFailed`, must now assert `ProtocolError::UnknownPayloadKind`
  (check 5 precedes check 10); and a fixture with **no** authorization is now refused with
  `ProtocolError::AuthorizationFailed` by check 10 (Rule G5.10).

### Phase 3 — the documents

- RFC-0872's dispatcher description and error table, on acceptance of this document.

## Key Files to Modify

| File                                                                               | Change                                                                                                                                                           |
| ---------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-protocol/src/dispatch.rs`                                             | the `admit` method; `dispatch` refactored onto `admit`; the version gate; the atomic replay reservation and its rollback; the recipient check made unconditional |
| `crates/octo-protocol/src/dispatch.rs` (tests)                                     | TV-0875-1 … TV-0875-14                                                                                                                                           |
| `crates/octo-protocol/tests/tv2_expired.rs`                                        | `tv2_rejects_expired_envelope` — the dispatcher is given a node id, or the expected refusal changes                                                              |
| `crates/octo-protocol/tests/tv3_replay.rs`                                         | `tv3_rejects_replayed_envelope` — the same                                                                                                                       |
| `crates/octo-protocol/tests/tv4_mixed_auth.rs`                                     | `tv4_accepts_capability_plus_signature`, `tv4_rejects_when_signature_fails` — the same                                                                           |
| `crates/octo-protocol/tests/tv5_router_announce.rs`                                | `tv5_wallet_node_advertises_served_kinds` — the same                                                                                                             |
| `crates/octo-protocol/tests/tv7_cross_domain.rs`                                   | `tv7_cross_domain_envelope_echoes_payload` — the `Domain` recipient and the empty authorization vector are both refused now                                      |
| `crates/octo-wallet-node/src/node.rs`                                              | `handle_envelope` admits before dispatching; the constructor requires an identity; `self_clone_to_receiver` installs `dispatcher_for(&config)` (Rule G5.12)      |
| `crates/octo-wallet-node/src/node.rs` (tests)                                      | the seven wallet fixtures, migrated to the conforming-fixture contract                                                                                           |
| `crates/octo-capability-issuer-node/src/node.rs`                                   | `handle_envelope` admits before dispatching; the constructor requires an identity; `self_clone_to_receiver` installs `dispatcher_for(&config)` (Rule G5.12)      |
| `crates/octo-capability-issuer-node/src/node.rs` (tests)                           | the five issuer fixtures, migrated                                                                                                                               |
| `crates/octo-reputation-anchor-node/src/node.rs`                                   | `handle_envelope` admits before dispatching; the constructor requires an identity; `self_clone_to_receiver` installs `dispatcher_for(&config)` (Rule G5.12)      |
| `crates/octo-reputation-anchor-node/src/node.rs` (tests)                           | the two anchor fixtures, migrated                                                                                                                                |
| `crates/octo-identity-resolver-node/src/node.rs`                                   | `handle_envelope` admits before dispatching; the constructor requires an identity; `self_clone_to_receiver` installs `dispatcher_for(&config)` (Rule G5.12)      |
| `crates/octo-identity-resolver-node/src/node.rs` (tests)                           | the seven resolver fixtures, migrated                                                                                                                            |
| `crates/octo-identity-resolver-node/src/backend.rs`                                | the resolver's outbound request: finite expiry, a real signature, and an admissible recipient (Rule G5.14)                                                       |
| `crates/octo-identity-resolver-node/tests/cross_node_chain.rs`                     | `remote_backend_asserts_domain_recipient_in_outbound_envelope` — the hop request becomes `RecipientRef::Named(hop_did)` under RFC-0876's Rule G5.20              |
| `rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md` | the dispatcher description and the error table, on acceptance of this document                                                                                   |

## Future Work

- **FW-0875-1.** The replay set's **bound** and its **durability**. The envelope-id set grows
  without bound, and this document makes the growth load-bearing; and the set is in-memory, so
  at-most-once dies at a restart. Both need an answer: a horizon or a sweep for the growth, and
  a persistence or re-derivation mechanism for the durability.
- **FW-0875-2.** _(reserved — see FW-0875-1, which supersedes revision 1.0's FW-0875-2.)_ The
  revision 1.0 item was the bound alone; revision 1.1 widens it to the bound **and** the
  durability, because both are the same failure mode — replay state that is neither bounded nor
  durable.
- **FW-0875-3.** The **quota router** runs a fifth inbound regime with its own partial checks
  (its own envelope handling, TTL and HMAC checks, and a legacy dual-form classifier) over
  envelopes of the RFC-0871 type. Reconciling that regime with this check set — or declaring the
  two protocols separate — is this item.
- **FW-0875-4.** The dispatcher's step 7 is an echo stub. Replacing it with a real handler
  registry would let `dispatch` be the node's whole path, and would retire the two-call shape
  (`admit` then the node's dispatch) that this document introduces.
- **FW-0875-5.** The **role check** — an envelope of a response kind arriving at a node that
  serves that kind only as a request — is not part of the check set. RFC-0872's error table
  records that the substrate does not detect it. It is out of scope here because it needs the
  served-kind registry to distinguish a kind's request role from its response role.
- **FW-0875-6.** The **authorization kinds this check set does not verify**: `Capability`
  (RFC-0957's verification, in the macaroon crate), `Proof` (RFC-0958's verification, in the
  zk crate), and `ThresholdSignature` (BLS verification, which is a structural check only today).
  Until they land, a handler MUST verify a capability or a proof itself before applying the
  envelope's effect, and a threshold-signature envelope is not cryptographically verified by this
  layer.
- **FW-0875-7.** _(closed by revision 1.1 — the wire-version gate is now check 1.)_
- **FW-0875-8.** The **requester-side ambiguity**: a requester cannot distinguish "the node
  refused the envelope" from "the node admitted it and the handler failed". A response that
  reports the handler's outcome, or a distinct error for the two cases, would close it.
- **FW-0875-9.** The **envelope id does not commit to the authorization**: `compute_envelope_id`
  hashes the envelope with the authorization cleared
  (`crates/octo-protocol/src/signing.rs:43-50`), so a corrected, re-signed, or stripped copy keeps
  the original's id and nonce. Rule G5.10 refuses the stripped copy (empty authorization) and
  Rule G5.15 releases the id it reserved, so the path is closed — but the replay window defends
  against the byte-identical copy, not against every modified copy. Making the id commit to the
  authorization is a **wire-form** change owned by RFC-0871, and it is not taken here.

## Rationale

A protocol that specifies checks and does not run them is worse than one that specifies none,
because it tells the reader — and the implementer — that the danger has been handled. The
substrate has a complete, careful, adversarial-reviewed check set in `dispatch()`, and four
production nodes that call a different, weaker method. The gap was found downstream, by a
wallet that had to write its own addressing rule because the substrate's was not running.

The fix is not to write more checks. It is to name the ones that exist, make running them
mandatory at the one place an envelope enters a node, and — where the substrate's own behaviour
falls short of what it appears to promise — say so plainly: that the check set does not verify a
capability or a proof, that at-most-once is a per-process property, and that the resolver's own
outbound envelope is the first thing the check set refuses.

Revision 1.1 removed the one part of the specification that was not earned. A permissive
admission of a mesh broadcast was introduced to admit a broadcast that no live path delivers to
a node's envelope path, and it would have opened a node's handler to mesh-wide traffic in
exchange for nothing. The smaller rule — one recipient, this node's own id, fail closed — is both
safer and easier to reason about, and it is the rule the substrate's own RFC-0872 promised.

Revision 1.2 removed the two remaining places where the specification was either wrong about the
code or silent about the pair. The receiver path's dispatcher configuration is now a rule
(Rule G5.12) instead of an assumption, because the path that actually receives traffic installs a
permissive dispatcher with no node id; and the authorization-stripped copy of a captured envelope
is now refused (Rule G5.10) instead of admitted, because the envelope id does not commit to the
authorization. Both are the same lesson as revision 1.1's: a check set is only as good as the
configuration it runs under, and only as good as the facts it states about the code beneath it.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1.0     | 2026-11-19 | Initial draft.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| 1.1     | 2026-11-19 | **Round-1 adversarial review applied (21 findings: 3 CRITICAL, 6 HIGH, 8 MEDIUM, 4 LOW; all closed).** The `Relay` recipient policy is **removed** and the recipient rule made single and fail-closed (Rules G5.11, G5.12); the resolver's outbound envelope is corrected in the text and carries the explicit implementing obligation **Rule G5.14**, with RFC-0876 promoted to a required dependency and the ordering constraint stated; the replay check and its recording are specified as one atomic reservation with a rollback, and the concurrency and restart limits of the at-most-once property are stated exactly (Rules G5.15–G5.17); check 10 is restated to cover `Authorization::Signature` only, with the capability, proof, threshold and empty-authorization gaps recorded as FW-0875-6; the wire-version gate is added as check 1; the RFC-0872 quotation is corrected to the full sentence and the claim narrowed to the two obligations it actually promised; the recipient comparison is specified against RFC-0873's identity forms, and the `from_did` obligation is stated; the 21 affected node unit tests are enumerated with a fixture contract and the resulting error-variant change is recorded; the replay state's process-locality and unbounded growth are stated as limits; upgrade safety is added to the audit and to §Compatibility; the audit table is re-shaped to BLUEPRINT's four columns with the missing categories added; the roles table gains assume/revoke paths and transitions; and the performance, dependency, and citation defects are corrected.                                                                                                                                                                                                                                                                                                                                                                   |
| 1.2     | 2026-11-19 | **Round-2 adversarial review applied (15 new findings: 1 CRITICAL, 3 HIGH, 9 MEDIUM, 2 LOW; all closed; the five partially-closed round-1 findings R1-6, R1-7, R1-13, R1-20, R1-21 completed).** The coupled pair is re-baselined: the rule map is stated (RFC-0872 G5.1–G5.7, this document G5.9–G5.17, RFC-0876 G5.18–G5.20), **RFC-0876's Rule G5.20** is named as the amendment to this document's **Rule G5.11**, the dependency is declared a **required 2-cycle** under BLUEPRINT rule 5, and the new **§Promotion Path** (Conditions 1–3) and **§2-Cycle Atomic Promotion Tag** sections replace revision 1.1's one-sided ordering. **Rule G5.10** now refuses an envelope whose authorization vector is **empty**, closing the authorization-stripped copy of a captured envelope, and **Rule G5.17**'s justification is corrected to the code (the envelope id is computed with the authorization cleared). **Rule G5.12** gains the receiver path's dispatcher configuration as a normative obligation, with the four `self_clone_to_receiver` call sites, the four `dispatcher_for` builders, and the test-only status of `DispatcherConfig::permissive()` and `test_dispatcher()` named. The `Domain` bullet is corrected to a refusal, the affected-test enumeration is completed with the substrate's dispatcher tests and the resolver's chain test, the mutation count is corrected, the FW-0875-1/2 mis-pointers are fixed, the unsupported rollback claim is dropped, Design Goal G1 is scoped to the specialized nodes, a Role/Authority Coverage Table is added, §Status states both amendment directions, the `Relay` evidence is restated at its true strength, the determinism paragraph is corrected, and FW-0875-9 records that the envelope id does not commit to the authorization.                                                                                                                                                           |
| 1.3     | 2026-11-19 | **Pair alignment for the 2-Cycle Atomic Promotion gate.** No design change. The Status header's version is restated in the `v1.3` form so that the pair's pre-commit cite validation compares the same pin on both sides: RFC-0875 and RFC-0876 now both carry `v1.3`, and RFC-0876 gained the `## 2-Cycle Atomic Promotion Tag` section this document already had. The gate's mission-side conditions are discharged by `missions/claimed/0875a-the-node-envelope-path-runs-the-dispatcher-check-set.md`, which is the single mission YAML owning both promotions (its `depends_on` lists both RFC numbers and it carries the `pair: 2-Cycle Atomic Promotion` metadata block); the sibling mission `missions/claimed/0876a-a-request-names-its-recipient-by-its-canonical-did.md` names it as the pair owner.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.4     | 2026-11-29 | **The pinned borsh moves from 1.5.0 to 1.6.0, with byte-exact evidence.** This document moves with its sibling because the pair's shared version pin has to stay in agreement: RFC-0876 names the pinned `borsh` version and the resolved `borsh-derive` version, so both move. The `borsh` runtime is pinned exactly because its encoding is wire format — the envelope's payload bytes sit inside the signature preimage, and the enum discriminants are load-bearing. The evidence is the phase-1 byte-exact fixture: it was written under 1.5.0 and is unchanged, the suite recomputes the bytes under 1.6.0, and they match byte for byte. The derive's encoding did not move, so this document's envelope rules and their byte-level guarantees are unchanged. No design change, and the pair's 2-cycle condition is unaffected.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.5     | 2026-12-07 | **Check 1b is added: the receiver recomputes `envelope_id`.** `envelope_id` is `BLAKE3-256(canonical_ser(envelope_without_id))`, so it is a commitment to `nonce`, `expires_at_unix_ms`, `to_node_id`, `payload_kind`, `version_tag` and the payload — and no receive path recomputed it. `admit` used the id as an opaque seen-set key and as the signature preimage input, so check 10 verified a signature over a **claimed** digest and every one of those fields was unauthenticated: a captured signed envelope could be re-addressed or re-kinded and still verify, and an authorization vector containing no `Authorization::Signature` replayed without limit behind a fresh id and a fresh nonce, because checks 8 and 9 key on the id and on `(from_did, nonce)` and nothing binds either to the sender. The check runs immediately after the version gate, before the replay reservation and before the authorization vector is trusted, so a forged id never occupies a seen-set slot. It fails with the new `ProtocolError::EnvelopeIdMismatch { claimed, computed }`. `DeterministicEnvelope`, the DOT transport envelope, has always recomputed `derive_envelope_id` before verifying; this is the `NodeEnvelope` path's equivalent. **This is what makes RFC-0872's transitive-coverage claim true**: RFC-0872 states the expiry "is covered by the response's signature, transitively", which held only if a receiver recomputed the id, and none did. It now holds on every path that runs this check set, and explicitly does **not** hold on a receive path that never calls `admit`. **The seen-id set is bounded at 65536 with oldest-first eviction** — it was unbounded, because `evict_expired` called `retain` with a no-op predicate — and the residual is stated rather than hidden: an evicted id is no longer refused, so an envelope whose id was evicted can be replayed, which is the same shape as RFC-0858's item 13. No wire change. |
| 1.6     | 2026-12-15 | **Pair alignment with RFC-0876's v1.6.** No design change. RFC-0876 carries RFC-0137's in-place amendment, and the 2-cycle's shared version pin has to stay in agreement, so this document moves with its sibling to `v1.6`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.7     | 2026-12-18 | **Post-implementation state applied.** The four specialized node crates now call `admit` at the head of `handle_envelope` and their `self_clone_to_receiver` installs `dispatcher_for(node_id)`; the quota router's `New` branch calls `admit_with_signer` under RFC-0981 D11. The Summary, Motivation (state table), Rule G5.12 paragraphs, Phase 2, §Implicit Assumptions Audit and §Security Considerations restate pre-implementation claims in the past tense; the envelope-id set's bound at 65 536 with oldest-first eviction is stated in place of the unbounded-growth claim; and the stale line anchors are re-pointed to the current tree.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |

## Related RFCs

- RFC-0010 (Process): Canonical OctoID Identifier Codec
- RFC-0870 (Networking): Distributed Quota Router Network — the wire-version gate's contract
- RFC-0871 (Networking): Specialized Node Protocol Envelope
- RFC-0872 (Networking): Specialized Node Identity and Response Envelope — amended
- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration
- RFC-0874 (Networking): DID Forms Are Told Apart by Shape
- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — required, in both
  directions; its Rule G5.20 amends this document's Rule G5.11 (the recipient rule) and discharges
  Rule G5.14's addressing clause; the pair's promotion is atomic (§Promotion Path)
- RFC-0957 (Economics): Capability Token Format (Macaroon v1) — the verification FW-0875-6 defers
- RFC-0958 (Proof Systems): ZK Capability Subclass — the verification FW-0875-6 defers
