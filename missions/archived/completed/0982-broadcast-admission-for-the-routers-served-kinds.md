---
name: 0982-broadcast-admission-for-the-routers-served-kinds
description: "CLOSED — RFC-0982 v0.9 implements the broadcast half of the quota router admission work. The addressed-send carrier (FW-0981-4) landed as PlatformAdapter::send_message_to_peer, implemented by TcpAdapter with a deployment-configured node-id-to-endpoint binding and surfaced as NetworkSender::send_to_peer by PlatformAdapterBridge; the router's eleven served kinds are admitted under RecipientRef::Broadcast behind the D1c flag, the outcome token is a CSPRNG request_id, capacity replies are capped and budget-charged, D8a bounds the local-dispatch outcome, and D9b fences the seven discovery kinds into a second bounded reservation set. TV-0982-1 through -16 are covered by tests and FW-0981-7's two bounds are closed."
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

**Closed 2026-12-18.** RFC-0982 v0.9's rules are implemented in the tree and
TV-0982-1 through TV-0982-16 are exercised by tests. The addressed-send carrier
that RFC-0982 §Implementation named as its hard external prerequisite (FW-0981-4)
has landed, and the two bounds D1c's gate names (FW-0981-7) are closed.

> **History — the blocker when this mission was filed.**
>
> Created 2026-12-17 from Accepted RFC-0982 v0.7 and placed in
> `missions/deferred/` on its hard external prerequisite: FW-0981-4's addressed
> send that confines delivery to one peer. RFC-0982 §Implementation stated D1
> could not be enabled and D7 could not be enabled before that carrier existed,
> and D1c gates D1 on D7. RFC-0982 v0.9 records the carrier's landing and the
> addressing decision: the peer's node id is bound to its endpoint by deployment
> configuration at the transport adapter; no address is published on the wire
> and no directory is consulted.

## RFC

RFC-0982 (Networking): The quota router's served kinds are admissible under a
broadcast recipient, with bound outcomes

## Precedence and dependencies

- **Requires RFC-0982** (v0.9) and **RFC-0981** (v0.18).
- Depends on `missions/archived/completed/0981-quota-router-sender-binding-and-inbound-work-bounds.md`
  for the rules RFC-0982's D1c gates on.
- RFC-0982 amends RFC-0876 G5.20, RFC-0875 G5.11, G5.15 and G5.16, RFC-0872
  G5.1 and G5.7, and RFC-0871 §Node Role; those amendments are declared in
  RFC-0982 §Dependencies.

## What was implemented

- **The addressed-send carrier (FW-0981-4, RFC-0982 D7c).**
  `PlatformAdapter::send_message_to_peer` addresses one named peer;
  `TcpAdapter` binds a node id to one endpoint via `connect_peer` and writes the
  frame to that endpoint only; `PlatformAdapterBridge::send_to_peer` maps an
  adapter that cannot address one peer to `TransportError::Unsupported`, so
  `NodeTransport::send_to_peer` fails closed with `PeerUnbound` rather than
  falling back to the fan-out. The CLI binds each configured peer's node id to
  its endpoint. Tests: `crates/octo-adapter-tcp/tests/addressed_send.rs`.
- **D1, D1a, D1b, D1c, D2, D3 read of the broadcast set.**
  `DispatcherConfig` carries `broadcast_admitted_kinds` and
  `broadcast_admission_enabled` (default unset); `check_recipient`'s Broadcast
  arm admits only a non-empty `served_kinds`, an enabled flag and a kind in the
  broadcast set, and requires the kind to be served; the authorization arm reads
  `broadcast_admitted_kinds` for a Broadcast-addressed envelope. The router
  derives both sets from `ROUTER_DISPATCHED_PAYLOAD_KINDS` and enables the flag.
  Tests: TV-0982-1 through -7.
- **D7, D7a, D7b.** `route()` draws a 32-byte CSPRNG `request_id`; outcome
  handlers complete, reject or release a relay slot only when the id names a
  live pending or relay entry, refusing an unknown id; requests are emitted
  under `RecipientRef::Named` by both `route()` and `relay_forward`, and a
  relayed request preserves the origin's `request_id`. Tests: TV-0982-8 through
  -11.
- **D8 and D8a.** `handle_capacity_request` charges a receiver-owned global
  reply budget and caps the reply's `known_peers` at `MAX_CAPACITY_REPLY_PEERS`
  (32), refusing the request when the budget is exhausted. D8a gates the
  local-dispatch branch by the same `max_concurrent_forwards` slot admission as
  the relay branch and refuses a completion over `MAX_FORWARD_RESPONSE_BYTES`
  (1 MiB) with `PayloadTooLarge`. Tests: TV-0982-12 and TV-0982-16.
- **D9b and FW-0981-7.** `ValidationCache` gains a fenced discovery reservation
  set, bounded at `MAX_SEEN_DISCOVERY_ENVELOPE_IDS` (4 096), injected through
  `with_discovery_kinds`; `has_envelope_id` consults both sets,
  `record_envelope_id` writes to the kind's set, and `release_envelope_id`
  removes from both. `seen_nonces` is bounded oldest-first at `MAX_SEEN_NONCES`
  (65 536). Tests: TV-0982-13 through -15 and the nonce-bound test.
- **RFC-0982's Future Work was resolved in v0.9.** FW-0982-1's G5.15/G5.16
  displacement is declared in §Dependencies; Promotion Path condition 9 carries it;
  FW-0981-4 and FW-0981-7 are closed and removed from §Future Work; the
  forward-outcome amplification gap is closed by Rule D8a.

## Acceptance Criteria

- [x] D1 conditions: empty `served_kinds`, unset `node_id`, and unset
      `broadcast_admission_enabled` each refuse the D1 envelope (TV-0982-1,
      -2, -3).
- [x] D1 admission: a served kind in the D2 set is admitted under `Broadcast`;
      a served kind outside it is refused `UnknownPayloadKind` at check 5; the
      wallet node refuses a D2 kind it does not serve (TV-0982-4, -5, -6).
- [x] D2: the const-driven probe catches a kind in the set that the `New`-branch
      match does not dispatch (TV-0982-7).
- [x] D7: an unknown `request_id` completes or rejects nothing; two forwards in
      the same second carry distinct CSPRNG `request_id`s; a relayed forward
      preserving the origin's `request_id` is admitted (TV-0982-8, -9, -10).
- [x] D7a: the router does not emit `QUOTA_FORWARD_REQUEST` under `Broadcast`
      (TV-0982-11).
- [x] D8: a capacity-request reply is capped, charged to the global reply
      budget and refused when exhausted (TV-0982-12).
- [x] D8a: the local-dispatch branch is slot-gated and an over-ceiling
      completion is answered `PayloadTooLarge` (TV-0982-16).
- [x] D9b: a discovery flood does not evict a general reservation while a
      forward-request flood does; the id lookup consults both sets and release
      removes from both; the reservation triple takes a kind
      (TV-0982-13, -14, -15).
- [x] The external `DispatcherConfig` struct-literal sites compile against the
      two added fields.
- [x] The RFC-0982 §Test Vectors entries are exercised by tests, and the
      workspace lints clean.

## Notes

- The addressing decision is recorded in RFC-0982 D7c and §Status: a
  peer's node id is bound to its endpoint by deployment configuration at the
  transport adapter; no address is published on the wire and no directory is
  consulted.
