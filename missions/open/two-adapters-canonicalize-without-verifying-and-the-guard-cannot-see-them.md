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

Closed in implementation. Found by the round-3 independent closure lens, recorded
as R-1 in `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md`.

The mission stays in `missions/open/` rather than moving to `missions/archived/`
because that move is a human's per `docs/BLUEPRINT.md`; the acceptance criteria
below are all met and mutation-checked.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading both adapters' `canonicalize` and the m15 discovery rule at
`8bd26ef43`. Both defects are fixed; the file's own reason for staying in
`missions/open/` (archiving is human-initiated) still applies.

**Claims that no longer hold.**

- "`octo-adapter-whatsapp::canonicalize` calls `from_wire_bytes` and returns; it
  never calls `verify`." It now decodes at
  `crates/octo-adapter-whatsapp/src/adapter.rs:3152` and verifies at `:3170`:
  `env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)`.
- "`octo-adapter-telegram-mtproto::canonicalize` calls `envelope::wire_decode`
  and returns." It verifies at
  `crates/octo-adapter-telegram-mtproto/src/adapter.rs:967`, with
  `canonicalize_refuses_a_forged_signature` at `:1441`.
- "The guard that would catch it cannot see it."
  `adapter_canonicalize_files` (`crates/octo-cli/tests/security_regressions.rs:1266`)
  no longer filters on `lib.rs`: it keeps any `/octo-adapter-*/src/*.rs` whose
  text contains `fn canonicalize(`. `adapter_canonicalize_files_reaches_beyond_lib_rs`
  (`:1292`) asserts the rule reaches the three `adapter.rs` files **and** still
  reaches `octo-adapter-p2p/src/lib.rs`, so broadening did not replace the rule.
- "a frame arriving over WhatsApp or Telegram MTProto reaches the router's
  handlers with no authentication of any kind" — the frame is now verified
  before `canonicalize` returns.

**What remains open.** Nothing in "What must be true when this closes".

**Verified by observation (2026-12-09).** The "not verified" note this
section previously carried is discharged. The m15 gate and the whole
`security_regressions` suite were run: 74 of 74 pass unmutated, including
`m15_every_adapter_canonicalize_verifies_the_envelope` and
`adapter_canonicalize_files_reaches_beyond_lib_rs`. AC4's mutation was then
re-run rather than read from the file — see AC4 below, whose count this run
corrected.

**AC6's counts re-measured independently of the guards that assert them:** 25
files under `crates/octo-adapter-*/src` define `fn canonicalize(`, and all 25
contain a `verify(` call. None is missing one.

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

## A third defect the broadened guard found

Widening the discovery rule was not only a fix for the two adapters named above.
It made a third adapter visible for the first time, and that one had a defect of
its own: `octo-adapter-telegram` verified **only** when an operator had
configured `verifying_key`, so a default deployment authenticated nothing — and
when it did verify, it verified against the _operator's_ key rather than the
envelope's own `source_peer`. Any chat participant could therefore forge a frame
by signing with a key they control and naming someone else's peer.

Both halves are closed. Verification is now unconditional and against
`env.source_peer`; the configured key survives as a **pin** that narrows which
peers the adapter accepts, not as the verification key. The adapter's own guard
(`m15_the_telegram_adapter_is_a_documented_opt_out`, now
`m15_the_telegram_adapter_verifies_unconditionally`) previously asserted the
opt-in shape as recorded state, with a message instructing that it be dropped
once verification became unconditional; it now pins the closed shape instead, so
re-introducing either half fails it.

## Acceptance criteria

- [x] AC1 — `octo-adapter-whatsapp::canonicalize` verifies, and a test proves a
      forged signature is refused. (`canonicalize_refuses_a_forged_signature`,
      mutation-checked: disabling the `verify` call fails it.)
- [x] AC2 — `octo-adapter-telegram-mtproto::canonicalize` verifies, with the
      same test (`canonicalize_refuses_a_forged_signature`, plus the
      `canonicalize_accepts_a_self_signed_envelope` negative control).
- [x] AC3 — `adapter_canonicalize_files()` matches every `crates/octo-adapter-*/src`
      file defining `fn canonicalize`, whatever its name, and
      `adapter_canonicalize_files_reaches_beyond_lib_rs` proves the three
      `src/adapter.rs` adapters are in the discovered set and that broadening did
      not drop the `lib.rs` ones.
- [x] AC4 — the guard's floor is mutation-checked: restoring the `lib.rs`-only
      discovery rule fails **three** guards
      (`adapter_canonicalize_files_reaches_beyond_lib_rs`,
      `m15_every_adapter_canonicalize_verifies_the_envelope`,
      `every_adapter_naming_a_concrete_algorithm_declares_the_assumption`).
      **Met, and the count was wrong — observed to be five, not three.** The
      mutation was re-run on 2026-12-09 by adding
      `p.file_name().is_some_and(|n| n == "lib.rs")` back into
      `adapter_canonicalize_files`; the suite went to 69 passed, 5 failed, and
      the two this AC did not name are
      `every_adapter_declares_the_ceiling_unit_explicitly` and
      `every_adapter_declares_native_fragmentation_and_earns_a_true`. Both also
      discover their files through `adapter_canonicalize_files`, so the rule has
      five dependents rather than three. The under-count did not weaken the
      guard — the mutation fails either way — but a record that names three
      dependents when there are five invites a future edit to believe the other
      two are independent of this rule.
- [x] AC5 — `dispatch_one` no longer derives `sender_id` from an unverified
      field: every `canonicalize` in the tree verifies, and `dispatch_one` now
      names the guard that holds that rather than asserting the property. A
      local re-verification was rejected as a duplicate gate over the same bytes.
- [x] AC6 — the sweep is recorded in the guards themselves rather than in prose
      that can drift: **25** adapter files canonicalize, **25** verify, and
      **27** call sites name a concrete algorithm. Both counts are asserted
      floors, so the two cannot silently diverge again.

## Out of scope

The bridge's own signing, which is the node-path plan's A1a, and the m15 guard's
requirement that verification use the envelope's own key — that requirement is
correct and this mission must not relax it.

## Related

- `docs/reviews/2026-12-06-adversarial-review-of-the-node-path-plan.md` — R-1
- `crates/octo-cli/tests/security_regressions.rs` — the m15 guard
