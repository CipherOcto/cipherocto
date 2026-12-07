---
name: two-adapters-canonicalize-without-verifying-and-the-guard-cannot-see-them
description: "octo-adapter-whatsapp and octo-adapter-telegram-mtproto canonicalize an inbound frame by decoding it and verifying nothing, while every other adapter calls DeterministicEnvelope::verify against the envelope's own source_peer. The m15 guard that asserts every adapter verifies cannot see either one, because its discovery walks crates/ and keeps only octo-adapter-* files named lib.rs, and both adapters' canonicalize lives in src/adapter.rs. PlatformAdapterPoller::dispatch_one then sets sender_id from the unverified envelope.source_peer and hands the payload to every receiver, including QuotaRouterHandler."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0850
    - RFC-0009
---

# Mission `two-adapters-canonicalize-without-verifying-and-the-guard-cannot-see-them` v1.0

## Status

Open. Found by the round-3 independent closure lens, recorded as R-1 in
`docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

## The finding

Two defects, and the second is why the first survived.

**1. Two adapters verify nothing.** `octo-adapter-whatsapp::canonicalize` calls
`DeterministicEnvelope::from_wire_bytes` and returns; it never calls `verify`.
`octo-adapter-telegram-mtproto::canonicalize` calls `envelope::wire_decode` and
returns. Every other adapter in the tree calls
`env.verify(&ed25519_algorithm_id(), &env.source_peer)`, which recomputes the
envelope id and then verifies the signature — so a structurally valid frame with
a forged signature or a mismatched id is refused everywhere except these two.

**2. The guard that would catch it cannot see it.**
`m15_every_adapter_canonicalize_verifies_the_envelope` in
`crates/octo-cli/tests/security_regressions.rs` discovers its files with
`adapter_canonicalize_files()`, which walks `crates/` and keeps only
`octo-adapter-*` files **named `lib.rs`**. Both adapters' `canonicalize` lives in
`src/adapter.rs`. The guard's own comment records that it was once edited to
accommodate a half-finished migration and went green over fourteen crates that
did not compile — "a guard edited to accommodate a half-finished migration is no
longer a guard". This is the same failure mode: a discovery rule that silently
under-matches, asserted against a count that hides it.

The consequence is live. `PlatformAdapterPoller::dispatch_one` sets
`sender_id: Some(envelope.source_peer)` from the **unverified** envelope and
hands the payload to every registered receiver, including `QuotaRouterHandler`.
So a frame arriving over WhatsApp or Telegram MTProto reaches the router's
handlers with no authentication of any kind, and `sender_id` is attacker-chosen.

This also falsifies a claim the node-path plan makes: that with
`signature: [0u8; 64]` "every adapter refuses every bridge frame today". Two do
not, so there is a live unauthenticated inbound path now.

## What must be true when this closes

- Both adapters verify the envelope against its own `source_peer` before
  returning it, exactly as the other adapters do.
- The m15 guard's discovery matches **every** file under
  `crates/octo-adapter-*/src` that defines `fn canonicalize`, regardless of the
  file's name.
- The guard asserts a floor that would fail if the discovery rule started
  under-matching again, and that floor is mutation-checked.
- `dispatch_one` does not derive `sender_id` from an unverified field.

## Acceptance criteria

- [ ] AC1 — `octo-adapter-whatsapp::canonicalize` verifies, and a test proves a
      forged signature is refused.
- [ ] AC2 — `octo-adapter-telegram-mtproto::canonicalize` verifies, with the
      same test.
- [ ] AC3 — `adapter_canonicalize_files()` matches every `crates/octo-adapter-*/src`
      file defining `fn canonicalize`, whatever its name, and a test proves the
      two adapters are in the discovered set.
- [ ] AC4 — the guard's file-count floor is mutation-checked: deleting a
      `canonicalize` from the discovery rule makes the guard fail.
- [ ] AC5 — `dispatch_one` does not set `sender_id` from an unverified
      `source_peer`.
- [ ] AC6 — a full sweep records the measured number of adapters that canonicalize
      and the number that verify, so the two can never silently diverge again.

## Out of scope

The bridge's own signing, which is the node-path plan's A1a, and the m15 guard's
requirement that verification use the envelope's own key — that requirement is
correct and this mission must not relax it.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R-1
- `crates/octo-cli/tests/security_regressions.rs` — the m15 guard
