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

## Resolution record — what landed, and what is gated

Recorded 2026-12-14. The mission stays open: its lifecycle is human-initiated.

### The criteria applied

1. **Authority** — a change that alters a normative construction an Accepted RFC
   states is outside agent authority; it is recorded as gated, not made.
2. **Evidence** — every claim names a symbol or a section; an uncheckable claim
   is recorded as unverified.
3. **No invented gates** — a gate that cannot fail is not a gate, so every fix
   carries a test that a mutation breaks.
4. **Blast radius** — `cargo test -p quota-router-core --lib` only.

### What landed (AC1, AC2 first half, AC3, AC4, AC7, and a fifth defect)

| AC  | Fix                                                                                                | Where                                                     |
| --- | -------------------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| AC1 | The purge runs against **this node's** clock, not the announce's `timestamp_ms`                    | `PeerCache::add_announced`                                |
| AC2 | The freshness window refuses an announce older than the TTL or further ahead than 5 minutes        | `announce_is_fresh`, called from `handle_router_announce` |
| AC3 | `PendingEntry` carries `registered_at`; `evict_expired` exists and wakes the waiter with `Timeout` | `forward::PendingRequests`                                |
| AC4 | `route()` cancels its entry on **every** exit path, and sweeps on entry                            | `QuotaRouterNode::route`                                  |
| AC7 | `GossipCache::merge` prunes stale entries and caps the map at 128, oldest-first                    | `node::gossip`                                            |

**AC1's mechanism, stated exactly.** The old code passed the announce's own
`timestamp_ms` as the purge's `now`, so one announce stamped at the maximum
purged every announce-derived peer this node held. RFC-0871 TV5's rule — drop
an announce whose `timestamp_ms` is more than 24 hours old — is unchanged; what
changed is the clock the comparison runs against.

**AC2's second half is gated.** `RouterAnnouncePayload` carries no sequence
field, so "a replayed announce with a stale sequence is refused" is a wire
change and an RFC-0871 amendment. The freshness window bounds how long a
captured announce stays usable; it does not make a replay detectable inside the
window.

**A fifth defect this mission does not name.** `add_announced` and `add_direct`
inserted into `PeerCache::direct` with no cap at all, while `try_add` enforced
`max_peers` — so the announce path grew the cache past its own bound under
attacker-chosen node ids. Both now call `make_room_for_announce`, which
displaces the oldest announce-derived entry and **never** a configured peer.

### What is gated, and why

**AC5 — an unpredictable `request_id`.** RFC-0870's reference implementation
states the construction this mission calls guessable:
`request_id = blake3(consumer_id ‖ monotonic_now())`, with `monotonic_now()`
returning seconds since process start. Changing it alters a construction an
Accepted RFC states, so it is an RFC-0870 amendment. AC5's own alternative —
"completion is bound to an authenticated peer" — is closed by the proof already
recorded in `the-quota-router-receive-path-authenticates-nothing`: no
authenticated sender identity exists at the receive site, so a binding over it
cannot fail.

**AC6 — `ForwardRequestPayload.created_at`.** The same RFC block sets
`created_at: self.monotonic_now()`, so the process-uptime seconds are the RFC's
own construction, not an implementation slip. Gated with AC5.

**AC8 — a gate that fails when a new cache is added without a bound.** Not
built. The tree has no existing convention for enumerating "caches", and a
discovery rule that under-matches is the exact failure mode the m15 guard's
history records; a gate whose subject cannot be enumerated is a gate that
cannot fail.

### Evidence

`cargo test -p quota-router-core --lib`: **1777 passed, 0 failed**. `cargo fmt
--check` and `cargo clippy -p quota-router-core --all-targets -- -D warnings`
are clean.

Each fix was mutation-checked, and every mutation fails the test written for it:

| Mutation                                 | Test that fails                                                                                            |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| purge driven by the announce's timestamp | `an_announce_with_a_maximal_timestamp_evicts_no_peer`                                                      |
| no cancel after the forward timeout      | `a_timed_out_route_leaves_no_pending_entry`                                                                |
| no sweep at the top of `route()`         | `route_sweeps_a_pending_entry_no_exit_path_removed`                                                        |
| announce path ignores the cache bound    | `the_announce_path_honours_the_cache_bound`, `a_configured_peer_survives_an_announce_flood`                |
| gossip cap removed                       | `merge_caps_the_entry_count_under_attacker_chosen_sender_ids`, `merge_evicts_the_oldest_sender_at_the_cap` |
| gossip prune removed                     | `merge_prunes_entries_past_the_staleness_threshold`                                                        |
| freshness window removed                 | `handle_router_announce_outside_the_freshness_window_rejects`                                              |

**Two existing tests changed, and why.** `peer_cache_resolves_a_domain_to_a_cached_node_id`
used a fixed 2023 stamp and passed only because the purge ran against the
announce's own timestamp; it now stamps the current clock.
`handle_router_announce_caches_served_kinds_without_model_overlap` used
`timestamp_ms(100)` and now stamps the current clock — the freshness window
rejected it, which is the window working.

**One placement error the tests caught.** The sweep was first written inside
the remote branch of `route()`, so a local route never swept. The test
`route_sweeps_a_pending_entry_no_exit_path_removed` failed, and the sweep moved
to the top of `route()`.

### What this does not do

Nothing here authenticates an announce: the HMAC is network-wide and `node_id`
is self-asserted, so a mission member can still name a peer it does not own.
This bounds and expires state the sender influences; the authentication
question belongs to the sibling missions.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R-6,
  R-7, R-8, R-14
