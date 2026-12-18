---
name: 0981-quota-router-sender-binding-and-inbound-work-bounds
description: "Implements RFC-0981, the carrier-independent half of the quota router admission work. The router's receive path still classifies envelopes by a shape heuristic, still dispatch-decodes the removed legacy discriminator form, runs no dispatcher admission check, keys its rate limits on attacker-supplied identities in never-evicted maps, derives envelope nonces from the payload body, and binds no sender-bound node id field to the signing key. This mission closes RFC-0981's rules D3, D4, D4a, D4b, D5, D6, D9, D9a, D10, D11 and D12 across octo-protocol and quota-router-core."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0981
    - RFC-0979
    - RFC-0870
    - RFC-0871
    - RFC-0872
    - RFC-0875
    - RFC-0876
    - mission:0979-operational-key-derivation
---

# Mission `0981-quota-router-sender-binding-and-inbound-work-bounds` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Created 2026-12-17 from Accepted RFC-0981 v0.16. First mission in the
0981 to 0982 precedence order: RFC-0982 requires RFC-0981, and its
`broadcast_admitted_kinds` read has no purpose until this mission's D3, D4, D4a,
D5, D6, D9, D9a, D10 and D11 have landed.

## RFC

RFC-0981 (Networking): The quota router binds sender identity to the signing key, bounds inbound work, and removes the legacy form

## Precedence and dependencies

- **Requires RFC-0981** (Accepted 2026-12-16, v0.16).
- **Requires RFC-0979** and mission `0979-operational-key-derivation`: D4b
  derives the router's persistent node id from its signing key and gates D4.
- **Requires RFC-0870, RFC-0871, RFC-0872, RFC-0875 and RFC-0876** — the
  admission check set and envelope vocabulary this document amends where named in
  RFC-0981 §Dependencies.
- **Blocks RFC-0982** (mission `0982-broadcast-admission-for-the-routers-served-kinds`).
- RFC-0981's own §Implementation decomposes the work into six internal slices
  (signature requirement, signer plumbing, derived node identity, sender binding,
  admission bounds and nonce, receiver wiring); this mission owns all six so the
  RFC target is reached in one scope.

## What exists, measured

| Fact                                                                                    | Where                                              | State                                                                                                                                    |
| --------------------------------------------------------------------------------------- | -------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `ReferenceDispatcher::admit` exists and checks the RFC-0875 check set                   | `crates/octo-protocol/src/dispatch.rs`             | present; no signer-returning variant (D4a absent)                                                                                        |
| `DispatcherConfig` carries `max_ttl_secs`, `served_kinds` and `node_id`                 | `crates/octo-protocol/src/dispatch.rs`             | present; no `authorization_signature_only_kinds` field (D3 absent)                                                                       |
| `QuotaRouterHandler::on_receive` runs the RFC-0875 check set                            | `crates/quota-router-core/src/node/handler.rs`     | absent: it classifies via `classify_envelope`, keeps the legacy discriminator arm, and dispatches with no `admit` call (D10, D11 absent) |
| Router rate limiting is one `rate_limiter` field                                        | `crates/quota-router-core/src/node/mod.rs`         | present; one shared limiter, not D9a's two node-scoped buckets                                                                           |
| `RateLimiter` keeps `consumer_buckets` and `peer_buckets`                               | `crates/quota-router-core/src/node/ratelimit.rs`   | present; both are never-evicted maps keyed on caller-supplied identity (D9a absent)                                                      |
| `build_node_envelope_to` derives the nonce from `blake3(payload_body)`                  | `crates/quota-router-core/src/node/envelope_v2.rs` | present; content-derived nonce (D12 absent)                                                                                              |
| `SenderSignerMismatch` and the RFC-0976 G5/G6 signer comparison exist on the dispatcher | `crates/octo-protocol/src/dispatch.rs`             | present; the per-kind handler checks of D4, D5 and D6 and the D4b derived node id are absent                                             |

## Target

Bring the code to RFC-0981's rules as stated in its §Specification:

- **D3** — a listed kind's authorization vector is exactly one verifying
  `Signature` and nothing else; the listed set is a construction-supplied field
  on `DispatcherConfig`.
- **D4, D4a, D4b** — `admit` has a signer-returning form; the handler binds a
  sender-bound node id field (`announce.node_id`, `gossip.sender_id`,
  `withdraw.node_id`) to the node id derived from the verified signing key; the
  router keeps a persistent identity key and derives its node id from it.
- **D5** — an id learned from a gossip payload's `known_peers` never enters the
  peer cache as `Verified`; an id derived from the signer may.
- **D6** — a withdraw naming another node is refused `SenderSignerMismatch`.
- **D9 and D9a** — inbound work is charged first on `on_receive` before decode,
  against a receiver-owned node-scoped inbound budget; the outbound `route()`
  limiter is a separate node-scoped bucket; both `BTreeMap`s are removed.
- **D10** — the legacy discriminator dispatch branch is deleted.
- **D11** — the `New` form reaches `admit` after decode and before any handler,
  through a `ReferenceDispatcher` field on `QuotaRouterNode` with its
  construction site.
- **D12** — the outbound envelope nonce is CSPRNG- or per-emission-counter
  derived for every kind the `New` branch dispatches, not payload-derived.

## Acceptance Criteria

- [x] D3: an envelope with an empty authorization vector, a `Capability` beside
      a `Signature`, two `Signature` entries, or only a `Proof` is refused
      `AuthorizationFailed`; exactly one verifying `Signature` is admitted
      (TV-0981-3, -4, -5, -6, -21).
- [x] D4: each sender-bound node id field that is not derived from the signing
      key is refused `SenderSignerMismatch` (TV-0981-7, -8, -10).
- [x] D4b: a restarted router presents the same derived node id (TV-0981-13).
- [x] D5: a `known_peers` entry is not admitted as `Verified`; a
      signer-derived announce id may enter as `Verified` (TV-0981-9).
- [x] D9: an empty payload, a failed borsh decode and an unknown kind each
      consume the global budget, because the charge is first (TV-0981-22).
- [x] D9a: an inbound flood does not rate-limit the node's own `route()`;
      `consumer_buckets` and `peer_buckets` are removed (TV-0981-24, -29).
- [x] D10: a legacy-discriminator frame of any kind is refused (TV-0981-17).
- [x] D11: a `New`-form frame whose `admit` fails never reaches a handler
      (TV-0981-30).
- [x] D12: two gossip emissions in one second carry distinct CSPRNG- or
      counter-derived nonces (TV-0981-19).
- [x] The six external `DispatcherConfig` struct-literal sites compile against
      the new field.
- [x] Every RFC-0981 §Test Vectors entry is exercised by a test, and the
      workspace lints clean.

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — D4a's signer-returning `admit`, D3's
  authorization arm, D3's construction-supplied kind set on `DispatcherConfig`.
- `crates/quota-router-core/src/node/handler.rs` — D11's `admit` call and
  dispatcher construction, D4 per-kind binding, D5, D6, D9's budget, D9a's
  inbound re-keying, D10, and passing `&NodeEnvelope` to handlers.
- `crates/quota-router-core/src/node/mod.rs` — the `ReferenceDispatcher` field
  and construction site, D4b's persistent identity key, and D9a's outbound
  `route()` limiter split.
- `crates/quota-router-core/src/node/ratelimit.rs` — the two node-scoped
  buckets replacing both maps.
- `crates/quota-router-core/src/node/envelope_v2.rs` — D12's nonce.
- `crates/octo-capability-issuer-node/src/node.rs`,
  `crates/octo-identity-resolver-node/src/node.rs`,
  `crates/octo-wallet-node/src/node.rs`,
  `crates/octo-reputation-anchor-node/src/node.rs`,
  `crates/octo-protocol/tests/tv5_router_announce.rs`,
  `crates/octo-protocol/tests/tv_0875_admission_check_set.rs` — the external
  `DispatcherConfig` struct-literal sites.

## Notes

- RFC-0981's implementation notes recommend splitting into six missions; this
  mission is filed whole so each approved RFC has one implementation target.
- No part of this mission is blocked on RFC-0982 or on FW-0981-4's addressed
  carrier. That split is the point of RFC-0981.
