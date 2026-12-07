---
name: the-router-peer-cache-and-pending-registry-are-driven-by-attacker-data
description: "Four HIGH defects in quota-router-core, all the same shape: state is bounded or expired by a value the sender supplies. PeerCache::expire_stale_announcements is driven by the inbound announce's own timestamp, so one announce with timestamp_ms at the maximum evicts every announce-derived peer and both route() and the relay forward branch then refuse. forward::PendingRequests leaks on every timeout because route() cancels only on the send-failure path and PendingEntry has no timestamp, so no sweep can exist. request_id is blake3 over a caller-supplied consumer_id and seconds since process start, so it is guessable. GossipCache grows without bound because snapshot only filters by staleness and nothing removes."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0870
    - RFC-0876
---

# Mission `the-router-peer-cache-and-pending-registry-are-driven-by-attacker-data` v1.0

## Status

Open. Found by the round-3 independent closure lens as R-6, R-7, R-8 and R-14 in
`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

## The finding

Four defects, one shape: a bound, an expiry or an identifier is taken from a
value the sender supplies, so the sender controls the router's state.

**1. An announce's own timestamp expires the peer cache (R-6, HIGH).**
`PeerCache::add_announced` stores `announce_expires_at_ms = timestamp_ms +
ANNOUNCE_CACHE_TTL_MS` and `expire_stale_announcements` retains only entries whose
expiry is zero or in the future. One announce with `timestamp_ms` at the maximum
therefore evicts **every** announce-derived direct peer. After that
`resolve_named_recipient` fails and both `route()` and the relay forward branch
refuse. There is no freshness window and no sequence check on `timestamp_ms`, so
a captured announce re-inserts a withdrawn peer indefinitely.

**2. The pending registry leaks on every timeout (R-7, HIGH).** `route()` calls
`pending.cancel` only on the send-failure path. The `tokio::time::timeout` branch
and the `Ok(Err(_))` branch leave the entry — and its oneshot `Sender` — in the
map forever. `forward::PendingEntry` has no timestamp, so **no sweep API can
exist for it at all**. The substrate's other registry,
`octo_transport::request_response::PendingRequests`, does carry `registered_at`
and an `evict_expired`; the router's does not, which is why the node-path plan's
instruction to "wire the sweep" names the wrong type.

**3. The completion id is guessable, not merely public (R-8, HIGH).**
`request_id = blake3(consumer_id ‖ monotonic_now())`, where `gossip::monotonic_now()`
returns **seconds since process start** and `consumer_id` is caller-supplied. An
off-path attacker enumerates a few thousand candidates against the
unauthenticated `handle_forward_response`. `ForwardRequestPayload.created_at`
carries the same process-uptime seconds, which is a stable fingerprint on the
wire.

**4. The gossip cache grows without bound (R-14, MEDIUM).** `GossipCache::merge`
inserts into `entries` and `last_updated` keyed by an attacker-chosen
`sender_id`; `snapshot` only **filters** by staleness and nothing ever removes an
entry. This is the same class as `ValidationCache::seen_envelope_ids`, in a crate
the node-path plan does not name.

## What must be true when this closes

- A peer's expiry is measured against the **local** clock, never against a
  timestamp the announce carries, and an announce is subject to a freshness
  window and a sequence check.
- The pending registry has a timestamp and a sweep, and every timeout path
  removes its entry.
- `request_id` is drawn from a CSPRNG, or completion is bound to an authenticated
  peer, so an off-path attacker cannot enumerate it.
- The gossip cache prunes on staleness and caps its entry count.

## Acceptance criteria

- [ ] AC1 — an announce with a maximal `timestamp_ms` does not evict any peer,
      with a test.
- [ ] AC2 — an announce outside the freshness window is refused, and a replayed
      announce with a stale sequence is refused.
- [ ] AC3 — `forward::PendingEntry` carries a registration timestamp and an
      `evict_expired` exists, with a test that a timed-out route leaves no entry.
- [ ] AC4 — every `route()` exit path removes its pending entry, asserted for the
      timeout branch and the `Ok(Err(_))` branch.
- [ ] AC5 — `request_id` is unpredictable; a test proves an off-path attacker
      cannot enumerate a live id.
- [ ] AC6 — `ForwardRequestPayload.created_at` does not carry process-uptime
      seconds.
- [ ] AC7 — `GossipCache` prunes stale entries and caps its size, with a test that
      proves the bound holds under attacker-chosen sender ids.
- [ ] AC8 — a gate exists that fails if a new cache or registry is added without
      a bound, mutation-checked.

## Out of scope

The receive path's missing `admit` and the trust default, which are the sibling
missions `the-quota-router-receive-path-authenticates-nothing` and
`the-trust-default-means-no-sender-is-ever-authenticated`.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R-6,
  R-7, R-8, R-14
