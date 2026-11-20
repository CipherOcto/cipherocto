---
name: 0875a-the-node-envelope-path-runs-the-dispatcher-check-set
description: "Implements RFC-0875 (The Node's Envelope Path Runs the Dispatcher's Check Set). The gap: the substrate's `ReferenceDispatcher::dispatch()` runs the full acceptance check set — canonical-DID well-formedness, TTL ceiling, expiry, served-kind, recipient, response-authorization presence, envelope-id replay, nonce reuse, authorization verification — and NO production node calls it. The four specialized nodes (`crates/octo-wallet-node`, `crates/octo-capability-issuer-node`, `crates/octo-identity-resolver-node`, `crates/octo-reputation-anchor-node`) call only `verify_all()`, which checks authorization and nothing else. In production, therefore, no node enforces the TTL ceiling, the expiry, the recipient, the replay window, the nonce window, or the served-kind set: an expired envelope, an envelope addressed to another node, and the same envelope twice are all accepted and handed to a handler. This mission exposes the check set as an additive `admit` step and requires every node's envelope path to run it before any handler sees a payload."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-19T00:00:00.000Z
  v: "1.1"
  pair: 2-Cycle Atomic Promotion
  depends_on:
    - RFC-0875
    - RFC-0876
    - RFC-0872
    - RFC-0871
---

# Mission `0875a-the-node-envelope-path-runs-the-dispatcher-check-set` — CLAIMED 2026-11-19

## 2-Cycle Atomic Promotion gate

This mission is **one of TWO paired missions** for the RFC-0875 / RFC-0876 cycle; see
RFC-0875 §2-Cycle Atomic Promotion Tag and RFC-0876 §2-Cycle Atomic Promotion Tag.
**Both RFCs must remain Accepted for this mission to remain claimable.** If either drops back
to Draft, this mission MUST defer (user-initiated only per BLUEPRINT §Mission Lifecycle
§Deferral procedure).

**This mission is the pair owner.** Its YAML lists **both** RFC numbers under `depends_on` and
carries the `pair: 2-Cycle Atomic Promotion` metadata block, so the pair's promotions are owned
by a single mission YAML, as the gate requires. The sister mission
`missions/claimed/0876a-a-request-names-its-recipient-by-its-canonical-did.md` names this
mission as the pair owner and carries the same metadata block plus a cross-sibling
`depends_on` entry, per the repository's established pattern (see the paired missions
`0012-v3-audit-substrate-amendment-rollout` and `0014-v3-settlement-substrate-amendment-rollout`).

**Shared version pin.** Both RFCs' Status headers carry **v1.3** (RFC-0875 and RFC-0876), so
the gate's pre-commit cite validation surfaces the same pin on both sides.

> **CLAIMED — @mmacedoeu, 2026-11-19.**
>
> RFC-0875 was accepted together with RFC-0876 as a coupled pair (they amend each other — see
> RFC-0875 §Promotion Path and RFC-0876 §Promotion Path). Both had two adversarial review
> rounds; every finding is closed.

## Status

Claimed (2026-11-19). Claimant: @mmacedoeu. RFC-0875 is Accepted; the mission is claimed for
implementation.

## RFC

RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set

## Dependencies

- RFC-0875 (Networking): The Node's Envelope Path Runs the Dispatcher's Check Set — REQUIRED
  (this mission implements it)
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — REQUIRED (the
  dispatcher and the rules the check set enforces)
- RFC-0871 (Networking): Specialized Node Protocol Envelope — REQUIRED (the envelope)
- RFC-0876 (Networking): A Request Names Its Recipient by Its Canonical DID — REQUIRED (the
  named recipient form the recipient check admits; the two are a coupled pair)

## The gap, measured

`ReferenceDispatcher::dispatch()` (`crates/octo-protocol/src/dispatch.rs`) runs nine checks. The
nodes call a different method:

| Node                   | Call site                                        | What it runs      |
| ---------------------- | ------------------------------------------------ | ----------------- |
| Wallet node            | `crates/octo-wallet-node/src/node.rs`            | `verify_all` only |
| Capability issuer node | `crates/octo-capability-issuer-node/src/node.rs` | `verify_all` only |
| Identity resolver node | `crates/octo-identity-resolver-node/src/node.rs` | `verify_all` only |
| Reputation anchor node | `crates/octo-reputation-anchor-node/src/node.rs` | `verify_all` only |

`verify_all` verifies authorizations and nothing else. So in production a node accepts an
expired envelope, an envelope above its TTL ceiling, an envelope addressed to another node, an
envelope of a kind it does not serve, and the same envelope twice.

## Scope

In scope:

1. `crates/octo-protocol/src/dispatch.rs`: expose the acceptance check set as an additive
   `ReferenceDispatcher::admit(&self, envelope) -> Result<(), ProtocolError>`; `dispatch`
   becomes `admit` followed by the existing echo handler.
2. The atomic reservation (the replay check and the recording of the envelope id and the nonce
   under ONE lock, with a rollback when the authorization check fails), and the fail-closed
   empty-authorization rule that closes the authorization-stripped-copy path.
3. The four nodes: `handle_envelope` runs the admission step before selecting a handler, and
   each node's receiver path is configured with its node id, its served kinds and its TTL
   ceiling (a permissive dispatcher with no node id fails closed under RFC-0875's Rule G5.12
   and would refuse everything).
4. The affected tests: the envelopes that the check set now refuses (expired envelopes,
   `expires_at_unix_ms = 0`, broadcast recipients, replayed ids) are updated to satisfy the
   fixture contract the RFC states — this includes the substrate's own tests in
   `crates/octo-protocol/tests/` and the identity resolver's chain test.

Out of scope:

- The verification of capability, proof and threshold-signature authorizations (the RFC's
  FW-0875-6; those live in the RFC-0957 / RFC-0958 crates).
- The durability of the replay set across a restart (FW-0875-1 / FW-0875-2).
- The named recipient form (RFC-0876, mission `0876a`).

## Acceptance criteria

- `cargo clippy --all-targets --all-features -- -D warnings` passes with zero warnings.
- `cargo test` passes across the workspace (with the pre-existing `quota-router-core`
  feature conflict noted in the implementation report).
- The RFC's test vectors are implemented as tests, named after their vector IDs.
- A test proves that a node's envelope path refuses an expired envelope, a misaddressed
  envelope, an unserved payload kind, and a replayed envelope id — the four refusals that no
  production node performed before this mission.

## Key files to modify## Implementation — landed 2026-11-19

| Commit     | What                                                                                                                                                                  |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ea2495f2` | the protocol core: `ReferenceDispatcher::admit`, the ten checks, the atomic replay reservation with rollback, the fail-closed empty-authorization refusal             |
| `593dae1d` | the four specialized nodes: the admission step in every envelope path, the configured receiver path, the resolver's compliant outbound hop request, the refusal tests |

**Verification:** `cargo clippy` is clean for `octo-protocol` and the four node crates
(`--all-targets --all-features -- -D warnings`), and `cargo test` passes for
`octo-protocol`, `octo-wallet-node`, `octo-capability-issuer-node`,
`octo-identity-resolver-node` and `octo-reputation-anchor-node`.

**Still open (RFC-deferred, not mission-deferred):** the verification of capability, proof and
threshold-signature authorizations (the check set verifies signatures only — the RFC says so
explicitly), and the durability of the replay set across a restart. Both are the RFC's
future work, not gaps in this mission.

**Status:** implemented, committed on `next`. Awaiting a pull request and a merge review.

| File                                                   | Change                                                                               |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------ |
| `crates/octo-protocol/src/dispatch.rs`                 | the `admit` method; the atomic reservation; the fail-closed empty-authorization rule |
| `crates/octo-wallet-node/src/node.rs`                  | the admission step; the receiver path's configuration                                |
| `crates/octo-capability-issuer-node/src/node.rs`       | the admission step; the receiver path's configuration                                |
| `crates/octo-identity-resolver-node/src/node.rs`       | the admission step; the receiver path's configuration                                |
| `crates/octo-reputation-anchor-node/src/node.rs`       | the admission step; the receiver path's configuration                                |
| the affected test files named by the RFC's enumeration | the fixture contract                                                                 |

## Risks

- **Behaviour change for peers.** A peer that sends expired envelopes, re-sends an envelope,
  misaddresses, or broadcasts to a node will start seeing refusals. This is the point of the
  RFC, and the rollout is stated in the RFC's §Compatibility.
- **Fail-closed by default.** A node whose receiver path is not configured refuses every
  envelope. The mission therefore configures the receiver path in the same change.
- **The check set does not authenticate capabilities or proofs.** Check 10 verifies signatures
  only; the RFC says so, and the mission does not pretend otherwise.
