---
name: the-mark-bound-is-specified-but-not-implemented-and-does-not-cover-a-routes-first-envelope
description: "RFC-0858 v1.95.0 added a normative mark bound to section 10.2 — a relay MUST refuse to advance a mark to a witness greater than mark plus ORR_REPLAY_WINDOW — and the version-history row states it lands on 0x0105 with no wire change. It is not implemented. RelayReplayState::record still advances marks to max(mark, witness) with no ceiling, so the mark-poisoning CRITICAL is live in code today. Worse, the bound as literally written does not cover a route's first envelope: is_freshness_replay returns false when no mark exists, so mark plus ORR_REPLAY_WINDOW has no defined value on the first envelope, and an outsider who poisons a route before its first legitimate message sets the mark to u64::MAX and kills it permanently. The spec also asserts that no error variant changes, while implementing the refusal needs either a semantically wrong reuse of ReplayDetected or a new variant."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0858
---

# Mission `the-mark-bound-is-specified-but-not-implemented-and-does-not-cover-a-routes-first-envelope` v1.0

## Status

**Superseded — closed 2026-12-06 by RFC-0858 v1.98.0.** This mission asked for the
v1.95.0 mark bound to be implemented. **v1.98.0 removed the high-water mark
entirely**, so there is no mark to bound and no bound to implement. The
mark-poisoning CRITICAL is closed, and this mission's ACs are moot.

The reasoning that led here is preserved because it is the record of why the
bound was not enough: AC2's first-envelope gap (a fresh route's mark could
still be set to `u64::MAX`, because `is_freshness_replay` returns `false` when
no mark exists and `mark + ORR_REPLAY_WINDOW` has no defined value there) is
exactly what made a bound on poisonable state insufficient. v1.98.0 removes the
state instead. See §Mark Poisoning Closed by Removing the High-Water Mark.

The original Status follows, as the record of the mission as opened.

---

Open. RFC-0858 v1.95.0 specifies a normative mark bound in §10.2. **It is
not implemented.** The defect this mission closes is the gap between an
Accepted RFC's normative rule and the code that is supposed to carry it.

This mission does **not** claim to close the mark-poisoning CRITICAL. It
cannot, and §Mark Poisoning Survives the Keyed Message Id says so. See
§Why the CRITICAL cannot be closed in code.

## What the code does today

`RelayReplayState::record` advances the mark with no ceiling:

```rust
let mark = self.marks.entry(entry).or_insert(0);
if witness > *mark {
    *mark = witness;
}
```

`is_freshness_replay` treats a witness at or below the mark as a replay,
and returns **`false` when no mark exists** — the documented invariant is
that an absent mark is **not** zero. `high_water_mark` returns `Option<u64>`
for that reason.

`ORR_REPLAY_WINDOW` exists and is configurable, clamped to
`MIN_ORR_REPLAY_WINDOW = 1` and `MAX_ORR_REPLAY_WINDOW = 1_000_000`, default
`DEFAULT_ORR_REPLAY_WINDOW = 1000`. Today it is used **only for cache
eviction** — `evict_by_age` drops an entry once its route's mark has passed
`entry.witness.saturating_add(window)`. It is not a bound on the mark.

So one forged envelope with `freshness_witness = u64::MAX` makes
`is_freshness_replay` true for every legitimate witness, and the route is
dead at that relay for its epoch. The RFC records this as open; the code
still does it.

## Why the CRITICAL cannot be closed in code

The hop MAC does not authenticate the sender, and cannot be made to without
destroying the property the protocol exists to provide.

`peel` computes:

```rust
let shared_secret = x25519_agree(relay_static_private, &record.ephemeral_public_key);
```

`record.ephemeral_public_key` is **cleartext and attacker-supplied** — the
`HopRecord` is parsed from the envelope before any decryption. An outsider
holding the relay's published static X25519 public key computes the same
shared secret as `x25519(their_ephemeral_private, relay_static_public)`,
derives `hop_session_key`, `mac_key` and both nonces, and produces a
**valid** `hop_mac` over an arbitrary `route_id`, `message_id` and
`freshness_witness`.

The ordering is already correct and is not the hole: `peel`'s doc comment
states the replay state is recorded only after the hop MAC verifies and the
layer opens, and `state.record` is called after the MAC check. That does not
help, because a **minted** envelope verifies and opens.

Closing this by authenticating the source at the relay would mean the relay
learns who sent — which is the onion's core privacy property. The remedies
are therefore the RFC's own F16 (mark attribution), F17 (per-hop blinding)
and F19 (per-hop outer headers), and all three are wire amendments.

## The gap the bound does not cover

The bound is written as "refuse a witness greater than `mark +
ORR_REPLAY_WINDOW`". On a route's **first** envelope at a relay there is no
mark, so the ceiling has no defined value. `is_freshness_replay` returns
`false` in exactly that case, so the first envelope is admitted whatever its
witness, and `record` sets the mark to it.

An outsider who poisons a route **before** its first legitimate message
therefore still sets the mark to `u64::MAX` and kills the route permanently.
The bound as literally specified does not touch the worst case.

The obvious repair — treat an absent mark as zero, giving a ceiling of
`ORR_REPLAY_WINDOW` on the first envelope — contradicts the documented
invariant that an absent mark is **not** zero, which exists because a
genuine witness of zero and "no mark yet" are different states. This
mission must record which reading the RFC intends rather than choosing
silently.

## The spec conflict on the error variant

The v1.95.0 Version History row states that under `0x0105` **no error
variant changes**. The bound requires a refusal, and `OrrError` has no
variant for it. An implementer must therefore either:

- reuse `ReplayDetected { route_id, sequence }`, which is **semantically
  wrong** — an out-of-window witness is not a replay, and collapsing the
  two is the same flattening defect RFC-0975 §Error Handling refuses
  elsewhere in the tree; or
- add a variant, which contradicts the row's claim.

This must be resolved in the RFC before the code lands, not after.

## Acceptance criteria

- [ ] AC1 — `RelayReplayState::record` refuses to advance a mark to a
      witness greater than `mark + ORR_REPLAY_WINDOW`, and the refusal
      leaves the mark unchanged.
- [ ] AC2 — the RFC states the ceiling for a route's **first** envelope at
      a relay, and whether an absent mark is treated as zero for the bound
      only. The invariant that an absent mark is not zero must be
      reconciled, not silently broken.
- [ ] AC3 — the RFC resolves the error-variant conflict: either a new
      variant is named and the "no error variant changes" claim is amended,
      or a reuse is justified explicitly.
- [ ] AC4 — the spec states whether a refused envelope still records a
      replay key, and whether it still touches the route's eviction
      bookkeeping (`touch_route`, `evict_marks`). A refusal that still
      consumes a cache slot is a different design from one that does not.
- [ ] AC5 — the interaction with `evict_by_age` is stated, since the window
      currently means one thing for eviction and would mean another for the
      bound.
- [ ] AC6 — tests cover: a witness at exactly `mark + window` (admitted),
      one above it (refused), a first-envelope witness of `u64::MAX`, and
      a refused envelope followed by a legitimate one.
- [ ] AC7 — the RFC's Status and §Mark Poisoning Survives the Keyed Message
      Id still state the CRITICAL as **open**. Landing this bound must not
      be recorded as closing it.

## Out of scope

Closing mark poisoning. F16, F17 and F19 are wire amendments and carry their
own missions. This mission lands the bound that the RFC already specifies
and that the code does not yet enforce.

## Related

- `rfcs/accepted/networking/0858-onion-relay-routing.md` — §10.2's bound,
  §Mark Poisoning Survives the Keyed Message Id, and F16 to F20
- `missions/open/the-node-envelope-id-is-never-recomputed-on-receive.md` —
  the same class of defect: a normative rule with no enforcing path
