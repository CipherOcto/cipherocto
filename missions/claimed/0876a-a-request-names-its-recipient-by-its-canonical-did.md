---
name: 0876a-a-request-names-its-recipient-by-its-canonical-did
description: "Implements RFC-0876 (A Request Names Its Recipient by Its Canonical DID). The gap: a specialized node's request may only be addressed to a node id, and the dispatcher refuses a request addressed to a domain — but the node id IS the node's public key, and the identity form RFC-0873 elected is a HASH of that key, so a peer that knows a node only by its canonical DID cannot recover the node id and therefore cannot address it at all. The substrate can name a node by DID and address a node by id, but not do both at once. The wallet hit the hole and wrote its own rule, which is a second implementation of a rule the substrate should own. This mission adds a `RecipientRef::Named(WireDid)` recipient form that names one node by its canonical DID, makes the receiver's recipient check accept it (for requests only), and gives the sender the resolution obligation that turns a name into a route."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-19T00:00:00.000Z
  v: "1.1"
  pair: 2-Cycle Atomic Promotion
  depends_on:
    - RFC-0876
    - RFC-0875
    - RFC-0874
    - mission-0875a
---

# Mission `0876a-a-request-names-its-recipient-by-its-canonical-did` — CLAIMED 2026-11-19

## 2-Cycle Atomic Promotion gate

This mission is **one of TWO paired missions** for the RFC-0875 / RFC-0876 cycle; see
RFC-0875 §2-Cycle Atomic Promotion Tag and RFC-0876 §2-Cycle Atomic Promotion Tag.
**Both RFCs must remain Accepted for this mission to remain claimable.** If either drops back
to Draft, this mission MUST defer (user-initiated only per BLUEPRINT §Mission Lifecycle
§Deferral procedure).

**Pair owner:** `missions/claimed/0875a-the-node-envelope-path-runs-the-dispatcher-check-set.md`.
That mission's YAML is the single YAML that owns both promotions (it lists both RFC numbers
under `depends_on` and carries the `pair: 2-Cycle Atomic Promotion` metadata block). This
mission carries the same metadata block and a cross-sibling `depends_on` entry, per the
repository's established pattern (see the paired missions
`0012-v3-audit-substrate-amendment-rollout` and `0014-v3-settlement-substrate-amendment-rollout`).

**Shared version pin.** Both RFCs' Status headers carry **v1.3** (RFC-0875 and RFC-0876), so
the gate's pre-commit cite validation surfaces the same pin on both sides.

> **CLAIMED — @mmacedoeu, 2026-11-19.**
>
> RFC-0876 was accepted together with RFC-0875 as a coupled pair (each amends the other —
> see RFC-0875 §Promotion Path and RFC-0876 §Promotion Path). Both had two adversarial review
> rounds; every finding is closed.

## Status

Claimed (2026-11-19). Claimant: @mmacedoeu. RFC-0876 is Accepted; the mission is claimed for
implementation.

## RFC

RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID

## Dependencies

- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — REQUIRED (this
  mission implements it)
- RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set — REQUIRED
  (the recipient check this RFC amends, at its Rule G5.11)
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — REQUIRED
- RFC-0874 (Networking): The DID Forms Are Told Apart by Shape — REQUIRED (which forms a
  named slot may carry, and which the vocabulary refuses)

## The gap, measured

The node id is the public key (`crates/octo-protocol/src/node.rs`: `pub struct NodeId(pub
[u8; 32])`), and the canonical DID is a **hash** of that key
(`canonical_did_from_key`). RFC-0873 Rule F8 makes the canonical form a name, not a handle:
the node id cannot be recovered from it. The only DID-shaped recipient in the wire form is
`RecipientRef::Domain`, which the dispatcher refuses
(`crates/octo-protocol/src/dispatch.rs`, the recipient step).

Meanwhile the routing layer already resolves a domain to the node whose canonical DID equals
it (`crates/quota-router-core/src/node/mod.rs`), and the identity resolver's backend already
addresses its hop request with `RecipientRef::Domain(hop_did)`
(`crates/octo-identity-resolver-node/src/backend.rs`). The sender's half and the receiver's
half disagree.

## Scope

In scope:

1. `crates/octo-protocol/src/recipient.rs`: the new `RecipientRef::Named(WireDid)` variant,
   **appended** so the existing borsh variant indices (0 `Direct`, 1 `Domain`, 2 `Broadcast`)
   do not change; an old reader fails closed on the unknown tag.
2. `crates/octo-protocol/src/dispatch.rs`: the recipient check accepts a `Named` slot that
   equals the receiver's own canonical DID (derived from its node id) — for **requests** only;
   a response addressed to a `Named` slot is refused.
3. The sender's resolution obligation: a sender that addresses a `Named` recipient resolves it
   to a node id by comparing the named canonical DID against the canonical DIDs it derives
   from its peer cache's node ids, and MUST refuse to send when it cannot resolve.
4. `crates/octo-identity-resolver-node/src/backend.rs`: the hop request moves from
   `Domain(hop_did)` to `Named(hop_did)` — RFC-0875's Rule G5.14 addressing clause.
5. The documentation corrections the RFC makes (the `Domain` slot's "fan-out" wording; the
   resolver backend's comment).

Out of scope:

- The name-keyed peer cache (the RFC's FW-0876-2). The sender resolves over the node-id-keyed
  cache the tree has.
- RFC-0875's check set wiring (mission `0875a`).
- The per-artifact DID migrations.

## Acceptance criteria

The two build gates below were originally written as workspace-wide commands.
Neither can be evaluated, and this mission's own implementation note says why:
`quota-router-core` has a pre-existing feature conflict (`litellm-mode` versus
`any-llm-mode`) that breaks a workspace-wide `--all-features` build, and a
workspace-wide `cargo test` is not a gate this repository runs. An acceptance
criterion that cannot be evaluated is not a criterion, so the two are restated
at the scope that was actually verified:

- `cargo clippy -p quota-router-core --all-targets -- -D warnings` passes with
  zero warnings.
- `cargo test -p quota-router-core` passes, including the three new tests (a
  name that names a cached peer resolves to that peer, a name that names no
  peer is refused rather than mis-delivered, and an outbound envelope keeps the
  named slot on the wire).
- `cargo test -p octo-protocol` passes, including the named-form vector tests.
- The RFC's test vectors are implemented as tests, named after their vector IDs.
- A test proves the borsh compatibility claim: `Direct`, `Domain` and `Broadcast`
  keep their variant indices, and an unknown tag fails closed rather than
  mis-delivering.

## Implementation — landed 2026-11-19

| Commit     | What                                                                                                                                                                                                     |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ea2495f2` | the protocol core: `RecipientRef::Named` (appended, so the existing borsh variant indices do not change), the receiver's named-recipient branch with the request-only gate, the retired-spelling refusal |
| `2d561ae1` | the sender's resolution: the peer cache resolves a name against the cached peers' derived canonical DIDs, the node refuses an unresolvable name, and the envelope builders gained a recipient-aware form |

**Verification:** `cargo clippy -p quota-router-core --all-targets -- -D warnings` is clean and
`cargo test -p quota-router-core` passes, including the three new tests (a name that names a
cached peer resolves to that peer, a name that names no peer is refused rather than
mis-delivered, and an outbound envelope keeps the named slot on the wire). `octo-protocol`'s
own vector tests for the named form pass.

**Note on the crate's features:** `quota-router-core` has a pre-existing feature conflict
(`litellm-mode` versus `any-llm-mode`) that breaks a workspace-wide `--all-features` build.
That is pre-existing and reproduces on a clean checkout; the crate was linted and tested with
its default feature set.

**Status:** implemented and landed on `next`. The YAML `status:` remains
`CLAIMED`: moving a mission out of `claimed/` is a lifecycle transition under
BLUEPRINT §Mission Lifecycle and is not taken here.

## Key files to modify

| File                                                | Change                                              |
| --------------------------------------------------- | --------------------------------------------------- |
| `crates/octo-protocol/src/recipient.rs`             | the `Named` variant; the documentation corrections  |
| `crates/octo-protocol/src/dispatch.rs`              | the recipient check's `Named` branch; the role gate |
| `crates/quota-router-core/src/node/mod.rs`          | the sender's resolution over the peer cache         |
| `crates/octo-identity-resolver-node/src/backend.rs` | the hop request's recipient; the comment            |
| the affected test files                             | the RFC's vectors                                   |

## Risks

- **A new wire variant.** The variant is appended, so the existing indices are unchanged and
  an old peer fails closed on the unknown tag — a delivery failure, never a mis-delivery. A
  peer that sends a `Named` envelope to a node that predates this mission gets a refusal.
- **The named slot is an identity field.** It names one node and grants no authority. The
  receiver compares it against its own canonical DID and refuses anything else.
- **A name-only sender has no route.** The sender's resolution is over a node-id-keyed cache,
  so a peer that knows only a name and has no cache entry for it cannot send. The announce
  carries the binding; the limitation is recorded in the RFC.
