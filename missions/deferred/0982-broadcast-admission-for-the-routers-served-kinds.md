---
name: 0982-broadcast-admission-for-the-routers-served-kinds
description: "Implements RFC-0982, the broadcast half of the quota router admission work. The router's announce is its discovery bootstrap, but RFC-0875's recipient check refuses RecipientRef::Broadcast outright, so once the router runs behind the check set its Broadcast frames are refused. RFC-0982 admits the router's served kinds under Broadcast and binds the forward outcome and capacity reply amplification with receiver-owned state. D1 and D7 cannot be enabled until FW-0981-4's addressed-send carrier exists, so this mission is deferred on that external prerequisite."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0982
    - RFC-0981
    - mission:0981-quota-router-sender-binding-and-inbound-work-bounds
---

# Mission `0982-broadcast-admission-for-the-routers-served-kinds` v1.0

## Status

Deferred. Created 2026-12-17 from Accepted RFC-0982 v0.7 and placed in
`missions/deferred/` on its hard external prerequisite: FW-0981-4's addressed
send that confines delivery to one peer. RFC-0982 §Implementation states D1
cannot be enabled and D7 cannot be enabled before that carrier exists, and D1c
gates D1 on D7.

Blocker, recorded in RFC-0982 §Future Work:

- **FW-0981-4** — the addressed send and its carrier, owned by the node-path
  plan as F29, B1b and B2, gated on an addressing decision that has not been
  made.
- **RFC-0981** implementation — D1c also waits on RFC-0981's D3, D4, D4a, D5,
  D6, D9, D9a, D10 and D11.
- **FW-0981-7** — bounding `ValidationCache`'s uncapped `seen_nonces` map and
  stating the fenced reservation set's bound, both preconditions of D1.

## RFC

RFC-0982 (Networking): The quota router's served kinds are admissible under a broadcast recipient, with bound outcomes

## Precedence and dependencies

- **Requires RFC-0982** (Accepted 2026-12-17, v0.7) and **RFC-0981** (D9b
  depends on D9's budget; D1c gates D1 on RFC-0981's rules).
- **Blocked by mission `0981-quota-router-sender-binding-and-inbound-work-bounds`**
  and by FW-0981-4's carrier, which is not a mission in this tree.
- RFC-0982 amends RFC-0876 G5.20, RFC-0872 G5.1 and G5.7, and RFC-0871
  §Node Role; those amendments are declared in RFC-0982 §Dependencies.

## What exists, measured

| Fact                                                                                         | Where                                          | State                                                                                                 |
| -------------------------------------------------------------------------------------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `check_recipient` refuses `RecipientRef::Broadcast`                                          | `crates/octo-protocol/src/dispatch.rs`         | present; D1's Broadcast arm is absent                                                                 |
| `DispatcherConfig` has no `broadcast_admitted_kinds` or `broadcast_admission_enabled` fields | `crates/octo-protocol/src/dispatch.rs`         | absent (D1c, D2)                                                                                      |
| `has_envelope_id`, `record_envelope_id` and `release_envelope_id` take no kind               | `crates/octo-protocol/src/dispatch.rs`         | present; D9b's kind-aware fence is absent                                                             |
| Router outcome handlers complete pending requests by `request_id`                            | `crates/quota-router-core/src/node/handler.rs` | present; D7's CSPRNG token, D7a's emit constraint, D7b's relay preserve and D8's reply cap are absent |
| Relay admission and origin tracking exist on `QuotaRouterNode`                               | `crates/quota-router-core/src/node/mod.rs`     | present; `try_admit_relay_forward`, `release_relay_forward`, `pending_origin`                         |

## Target

Bring the code to RFC-0982's rules as stated in its §Specification:

- **D1, D1a, D1b, D1c, D2** — the router's `Broadcast` frames are admitted only
  for kinds in its construction-supplied `broadcast_admitted_kinds` set derived
  from the `New`-branch dispatch table, with `node_id` set and
  `broadcast_admission_enabled` set; the authorization arm reads that broadcast
  set, not `served_kinds`.
- **D3** — the `Broadcast` admission authorizes only via the broadcast set.
- **D7, D7a, D7b, D7c** — an outcome completes only on an unguessable
  CSPRNG-derived `request_id`; the origin's `request_id` is preserved across
  relay; the router does not emit `QUOTA_FORWARD_REQUEST` under `Broadcast`.
- **D8** — capacity-request replies are capped and charged to a global reply
  budget; refusal when exhausted.
- **D9b** — the discovery-kind reservation fence is a second bounded set; the
  reservation triple takes a kind; the fence covers the seven discovery kinds
  only.

## Acceptance Criteria

- [ ] D1 conditions: empty `served_kinds`, unset `node_id`, and unset
      `broadcast_admission_enabled` each refuse the D1 envelope (TV-0982-1,
      -2, -3).
- [ ] D1 admission: a served kind in the D2 set is admitted under `Broadcast`;
      a served kind outside it is refused `UnknownPayloadKind` at check 5; the
      wallet node refuses a D2 kind it does not serve (TV-0982-4, -5, -6).
- [ ] D2: the const-driven probe catches a kind in the set that the `New`-branch
      match does not dispatch (TV-0982-7).
- [ ] D7: an unknown `request_id` completes or rejects nothing; two forwards in
      the same second carry distinct CSPRNG `request_id`s; a relayed forward
      preserving the origin's `request_id` is admitted (TV-0982-8, -9, -10).
- [ ] D7a: the router does not emit `QUOTA_FORWARD_REQUEST` under `Broadcast`
      (TV-0982-11).
- [ ] D8: a capacity-request reply is capped, charged to the global reply
      budget and refused when exhausted (TV-0982-12).
- [ ] D9b: a discovery flood does not evict a general reservation while a
      forward-request flood does; the id lookup consults both sets and release
      removes from both; the reservation triple takes a kind
      (TV-0982-13, -14, -15).
- [ ] The external `DispatcherConfig` struct-literal sites compile against the
      two added fields.
- [ ] The RFC-0982 §Test Vectors entries are exercised by tests, and the
      workspace lints clean.

## Key Files to Modify

- `crates/octo-protocol/src/dispatch.rs` — D1's `Broadcast` arm in
  `check_recipient`, D3's authorization arm, D2's and D1c's two fields on
  `DispatcherConfig`, D9b's second bounded reservation set and the kind-aware
  reservation triple.
- `crates/quota-router-core/src/node/handler.rs` — D7's `request_id` comparison
  at the outcome handlers and D8's reply cap and refusal.
- `crates/quota-router-core/src/node/mod.rs` — the router's `DispatcherConfig`
  construction with `served_kinds` derived from the dispatch table, and D7's
  CSPRNG `request_id` at `route()`.
- `crates/octo-identity-resolver-node/src/node.rs`,
  `crates/octo-reputation-anchor-node/src/node.rs`,
  `crates/octo-capability-issuer-node/src/node.rs`,
  `crates/octo-wallet-node/src/node.rs`,
  `crates/octo-protocol/tests/tv5_router_announce.rs`,
  `crates/octo-protocol/tests/tv_0875_admission_check_set.rs` — the external
  `DispatcherConfig` struct-literal sites.

## Notes

- RFC-0982's own §Implementation decomposes the work into four internal slices
  (broadcast recipient form, outcome token, reply bound, discovery fence); this
  mission owns all four so the RFC target is reached in one scope.
- This mission stays deferred until the FW-0981-4 carrier lands. Do not enable
  D1 or D7 without it; the RFC forbids it in §Implementation and §Security
  Considerations.
