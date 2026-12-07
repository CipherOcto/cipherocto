---
name: the-trust-default-means-no-sender-is-ever-authenticated
description: "handle_forward_request resolves a sender's trust with unwrap_or(PeerTrust::Trusted) and verifies the forward-request HMAC only when the trust is PeerTrust::Verified, so a sender absent from the peer table — a complete stranger — is Trusted and its HMAC is treated as opaque bytes. The naming is inverted: Trusted means unchecked and Verified means checked. When ctx.sender_id is None the HMAC is never checked at all, and sender_id is the self-asserted envelope.source_peer. Seed-list and gossip-derived peers are also configured Trusted, and the rate limit falls back to an attacker-chosen consumer_id."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0870
    - RFC-0876
---

# Mission `the-trust-default-means-no-sender-is-ever-authenticated` v1.0

## Status

Open. Found by the round-3 self-pass and confirmed by the independent round-3
closure lens, both recorded in
`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

## The finding

In `crates/quota-router-core/src/node/handler.rs`, `handle_forward_request`
resolves the sender's trust like this:

- the sender is looked up in `node.config.peers` only — never in `PeerCache`,
  whose `PeerInfo.trust_level` is `Verified` or `Untrusted`;
- a miss yields `.unwrap_or(PeerTrust::Trusted)`;
- `req.verify_hmac(&self.network_key)` runs **only** when the resolved trust is
  `PeerTrust::Verified`.

So a sender that is not in the peer table at all — a complete stranger — is
treated as `Trusted`, and its `ForwardRequestPayload.hmac` is treated as opaque
bytes and never verified. `ForwardRequestPayload`'s own doc says the hmac is
"verified only when the sending peer is `PeerTrust::Verified`; otherwise treated
as opaque bytes", so the code matches the doc and the doc is the defect.

**The naming is inverted.** `Trusted` means _unchecked_; `Verified` means
_checked_. Any reader of `PeerTrust::Trusted` will reasonably conclude the
opposite, which is why this survived.

Three further facts make it worse:

1. When `ctx.sender_id` is `None` the HMAC is never checked at all, and
   `sender_id` is `envelope.source_peer` as set by
   `PlatformAdapterPoller::dispatch_one` — a **self-asserted** field.
2. Seed-list and gossip-derived peers are both configured
   `PeerTrust::Trusted`, so the default is the common case, not the edge case.
3. With `sender_id` absent, the rate limit falls back to
   `check_consumer(&req.context.consumer_id)`, which is attacker-chosen, so
   rotating it bypasses the limit. The relay branch (`DropAction::Forward`) has
   no concurrency cap at all, while `route()` enforces
   `forwarding.max_concurrent_forwards`.

**A forward interaction with the addressed-send work.** The node-path plan's A1a
has the carrier bridge override `ctx.source_peer` with a **transport** key id.
`config.peers` is keyed by **node ids**. So after A1a lands, every sender misses
the table, `.unwrap_or(PeerTrust::Trusted)` fires for all of them, and the HMAC
is never verified for anyone. A1a converts this from an edge case into the
default.

## What must be true when this closes

- An unresolved sender is **not** trusted. The default must be the failing
  direction, and the failure must be a refusal rather than a silent acceptance.
- The trust level's name states what it does. A level that does not verify must
  not be named `Trusted`.
- The HMAC is verified against a key bound to an authenticated identity, not
  against a self-asserted `source_peer`.
- The rate limit is keyed by an authenticated identity.
- The relay branch has a concurrency cap.

## Acceptance criteria

- [ ] AC1 — an unknown sender is refused rather than treated as trusted, with a
      test.
- [ ] AC2 — the trust enum's names state what each level does; a level that
      performs no verification is not named `Trusted`.
- [ ] AC3 — `ctx.sender_id` being `None` does not skip the HMAC check; the
      absence is a refusal or a verified path, not a bypass.
- [ ] AC4 — the rate limit is keyed by an authenticated identity, and a test
      proves rotating `consumer_id` does not bypass it.
- [ ] AC5 — the relay forward branch enforces a concurrency cap.
- [ ] AC6 — a gate exists that fails if a new `unwrap_or(PeerTrust::…)` default
      is introduced on an authentication decision, mutation-checked.

## Out of scope

The `QuotaRouterHandler` receive path's missing `admit`, which is the sibling
mission `the-quota-router-receive-path-authenticates-nothing`.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R3-2,
  R-9, R-13
- `docs/plans/2026-12-06-the-node-path-the-spend-ledger-and-the-onion-route-v3.md`
  — §12 R3-2, §13 R3-H
