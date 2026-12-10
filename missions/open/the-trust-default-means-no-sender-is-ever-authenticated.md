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

> **Reconciled against the tree at `5c513b94a`, and re-measured 2026-12-09.**
> The plan's "four unmet R3-2 conditions" counts a different list from this
> mission's six ACs: the plan's list matches this mission's **"What must be true
> when this closes"** bullets, not its `## Acceptance criteria`. Measured state of
> each acceptance criterion:
>
> - **AC1 — met.** An unknown sender is refused, with
>   `handle_forward_request_without_a_valid_hmac_is_refused`.
> - **AC2 — deliberately not met, and the reason is recorded in code.**
>   `PeerTrust` is parsed from operator configuration and the CLI, so renaming a
>   variant changes that surface; the inversion is documented in
>   `handle_forward_request` instead. This is a decision already taken, and it
>   belongs here rather than only in a code comment. **It is a decision not to
>   meet AC2, not a decision that AC2 is met** — `PeerTrust::Trusted` still names
>   a level that performs no verification.
> - **AC3 — met.** The `sender_id: None` branch requires a valid HMAC, and the
>   test above exercises exactly that path: `make_ctx` sets `sender_id: None`.
> - **AC4 — proven unsatisfiable at this site, not merely open.** See
>   §AC4 is proven unsatisfiable at this site. Both keys the limiter could use
>   are sender-chosen, so keying on either would move the bypass rather than
>   remove it.
> - **AC5 — landed.** The relay forward branch enforces the same
>   `forwarding.max_concurrent_forwards` cap `route()` enforces. See
>   §AC5 has landed.
> - **AC6 — landed.** `no_defaulted_peer_trust_on_an_authentication_decision`
>   fails if `unwrap_or`, `unwrap_or_else` or `or_insert_with` is given a
>   `PeerTrust` anywhere under `quota-router-core/src`. See §AC6 has landed.
>
> **The citations above are symbols, not line numbers, and that is a
> correction.** This banner used to cite `handler.rs:655-673` for the AC1 test
> and `handler.rs:587-593` for `make_ctx`; by 2026-12-09 those ranges held
> `make_node` and outbound envelope wrapping, because the file had moved under
> them. A line citation in a document that outlives the file it cites is a
> citation that will be wrong again, so the fix is the symbol rather than a
> refreshed number.
>
> This mission's `## Status` line reads "Open" without recording that its
> headline defect is gone, while the plan records it as fixed. The two documents
> were stale in opposite directions.

## Status

Open, and **its headline defect is gone** — the `unwrap_or(PeerTrust::Trusted)`
default no longer exists, and an unknown sender must now present a valid HMAC.
The mission stays open because AC2 is a decision not to meet it and AC4 is
proven unsatisfiable at this site, neither of which is closed work. Found by the
round-3 self-pass and confirmed by the independent round-3 closure lens, both
recorded in
`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

## The finding

> **This section describes the tree as it was.** The default it names has been
> removed; read the reconciliation banner at the top of this document for the
> measured state of each criterion, and `handle_forward_request` for the
> current resolution. The finding is kept because it is why the criteria are
> what they are.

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

### AC6 has landed (2026-12-09)

`no_defaulted_peer_trust_on_an_authentication_decision` now fails if
`unwrap_or`, `unwrap_or_else` or `or_insert_with` is given a `PeerTrust`
anywhere in `quota-router-core`. It scans every `.rs` file under `src/`
rather than the handler alone, because the original defect would have been
just as reachable from `mod.rs` or a future module.

The gate forbids the **default** rather than pinning the current lookup, since
a default is what made the defect possible. Comments are stripped before
matching, because this file's prose and the handler's own history comment both
name the removed expression literally, and the needles are assembled at
runtime so the test cannot match itself. It also pins that it swept the crate,
so a moved source root cannot make it pass vacuously.

Checked in the failing direction against all three forms, each introduced
separately: each is caught and reported with its file and line.

### What remains open on this mission

**Nothing is left that this mission can land.** Every acceptance criterion is
accounted for, and the two that are not implemented are not open work:

**AC4 — proven unsatisfiable at this site.** The rate limit is still keyed by
the attacker-chosen `req.context.consumer_id`, but keying it by an
authenticated identity cannot land, because no authenticated identity exists on
the forward path. See §AC4 is proven unsatisfiable at this site below.

**AC2 — a decision not to meet it.** `PeerTrust::Trusted` still names a level
that performs no verification. The decision taken is to document the inversion
rather than rename the variant, because `PeerTrust` is parsed from operator
configuration and the CLI. A claimant must not read "a decision already taken"
as AC2 being met: the criterion's text asks for the name to change, and the
name did not change.

**AC1 and AC3** are met, as the reconciliation banner records. **AC5** and
**AC6** have landed; this section used to list both as open, which the sections
below contradict. The mission's status is unchanged: it stays in
`missions/open/` because archiving is human-initiated.

### AC5 has landed (2026-12-09)

The relay forward branch now enforces the same
`forwarding.max_concurrent_forwards` cap that `route()` enforces. The
reconciliation banner above predates this and still lists AC5 as open.

**Why it needed a definition first.** `route()` bounds its own forwards with
`active_forwards` because it holds a oneshot and learns when the forward
resolves. The relay branch of `handle_forward_request` sends and returns: it
registers nothing, and the outcome arrives later over the mesh. "In-flight" had
no referent there, and a cap with no referent is a gate that cannot fail.

**The definition taken.** A relayed request holds a slot until its outcome
arrives — a `ForwardResponse` or a `ForwardReject` carrying its request id,
which is how outcomes reach this node — or until `forward_timeout` elapses,
whichever comes first. That is the same bound `route()` gives its own forwards.
The set is `QuotaRouterNode::relay_forwards`, keyed by request id and valued by
the monotonic second the slot expires; expired slots are purged before the cap
is read, so the map stays bounded by the cap and a request whose outcome never
arrives cannot hold a slot for ever.

**The refusal.** A hop beyond the cap is refused with
`ForwardRejectReason::RateLimited` — the reason the per-peer rate limit already
uses — so the origin's `route()` resolves through its oneshot instead of timing
out, and the refusal is counted as `rate_limited` when metrics are installed.

**Release paths.** The slot is freed when an outcome arrives, in both the
response and the reject handler, which is safe because outcomes are broadcast
and a node sees outcomes for requests it never relayed. It is also freed when
the send itself fails: `relay_forward` was split out of the handler so that
every failure path returns to the caller that admitted the slot.

**Checked in the failing direction, each mutation introduced separately:**

- the cap check disabled — `a_relay_forward_beyond_the_cap_is_refused` fails,
  two hops delivered where one is allowed;
- the release on outcome removed —
  `a_relayed_forward_frees_its_slot_when_its_outcome_arrives` fails, one hop
  where two are expected;
- the expiry purge disabled — `a_relay_slot_expires_when_no_outcome_arrives`
  fails.

`now_secs` is injected into `try_admit_relay_forward`, so the expiry is
measured rather than slept through.

**What this does not do.** It does not make a relay act on the outcome it
receives — a relay still forwards nothing back. It bounds how many relayed
requests a node has outstanding, which is what the criterion asks.

**AC4 is not merely open — it is proven unsatisfiable at this site, in the
section below.** This note used to read "AC4 remains open", which invited a
claimant to attempt it. The proof names why the attempt cannot succeed.

### AC4 is proven unsatisfiable at this site, not merely open (2026-12-09)

AC4 asks that the rate limit be keyed by **an authenticated identity**. No such
identity exists on the forward path, and the two candidates are both chosen by
the sender. The criteria applied are the ones this mission's AC5 note was
decided against: a gate that binds to nothing is a gate that cannot fail, and a
refusal may land only when the identity it binds to exists at the site.

**The sender identity is self-asserted.** `ReceiveContext.sender_id` is filled
from `envelope.source_peer` in `PlatformAdapterPoller::dispatch_one` — a field
the sender writes. The poller checks the frame's `payload_hash`, which proves
the bytes survived transport, not who wrote them.

**The envelope's signature is never verified on the receive path.**
`QuotaRouterHandler::on_receive` borsh-decodes the RFC-0871 `NodeEnvelope` and
dispatches on `payload_kind`; nothing reads its `Authorization::Signature`. The
legacy discriminator form carries no signature at all, so even a receive path
that verified the new form would have no identity to key on for the legacy one.

**The inner HMAC proves membership, not identity.** It is computed under
`derive_network_key(network_secret, network_id)` — one key for every node in
the network — so any member can produce a valid HMAC for any claimed sender.

**Therefore both keys the limiter could use are attacker-chosen**: `sender_id`
is written by the sender, and `consumer_id` is written by the sender. Keying on
`sender_id` instead of `consumer_id` would move the bypass, not remove it, and
would produce a test that cannot fail.

**What would have to change.** An authenticated identity on the receive path
means verifying a signature and refusing what does not verify — which is the
receive path's `admit`, the sibling mission
`the-quota-router-receive-path-authenticates-nothing`. That mission carries a
proof that its criteria cannot land: the discovery bootstrap has no admissible
recipient form under RFC-0875, so an envelope that a node must admit cannot be
addressed to it. AC4 inherits that proof, because it needs the same gate.

The mission's status is unchanged. Nothing was implemented for AC4.
