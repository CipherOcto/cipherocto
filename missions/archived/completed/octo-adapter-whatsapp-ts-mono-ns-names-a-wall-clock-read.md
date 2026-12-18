---
name: octo-adapter-whatsapp-ts-mono-ns-names-a-wall-clock-read
description: "octo-adapter-whatsapp exposes now_mono_ns() and a ts_mono_ns field whose names claim a monotonic clock sample, while the implementation reads the wall clock. A name that states a false model is itself the defect. The rename is wide and wire-visible, so it is recorded here rather than bundled into the helper-folding change."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-08T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0980
---

# Mission `octo-adapter-whatsapp-ts-mono-ns-names-a-wall-clock-read`

## Status

**Closed 2026-12-18 — option 1 applied: the wall-clock read is renamed
`now_wall_ns` / `ts_wall_ns`.**

Consumers were read to choose between the options: the persisted events table
is sorted by `ts_unix_ms`, and none of the consumers needs monotonicity, so the
value is an epoch timestamp and option 1 is the truthful fix. The helper
`now_mono_ns` and the `EventEnvelope` / `InboundEvent` field `ts_mono_ns` are
now `now_wall_ns` and `ts_wall_ns` across `octo-adapter-whatsapp` and
`octo-whatsapp`, including the serialized NDJSON field name and the SQL columns.
The persister's `monotonic_ns` and the query subsystem's `next_mono_ns` fed a
wall-clock-named column with a monotonic or counter value; both now call
`octo_time::wall::SystemClock.unix_nanos()` so the value matches the name.

## The finding

`crates/octo-adapter-whatsapp/src/events.rs` declares:

```rust
/// Build a fresh monotonic-clock sample in nanoseconds.
pub fn now_mono_ns() -> u64 {
    // Wall-clock read delegated to the canonical clock.
    octo_time::wall::SystemClock.unix_nanos()
}
```

The doc comment and the function name both claim a **monotonic** sample. The
body reads the **wall** clock. A monotonic clock cannot go backwards when
the host clock is stepped; a wall clock can, and a caller who believes the
name will draw a conclusion the value cannot support.

The name is the defect. An inline read has no name to answer to, but a
helper does, and this one answers to the wrong contract.

## Why it was not fixed with the folding

The helper's clock read was folded onto the canonical clock, which is
correct and in scope. Renaming was not, for one measured reason: `ts_mono_ns`
is a field on roughly sixty `InboundEvent` variants and on `EventEnvelope`,
and `InboundEvent` is serde-serialized for the NDJSON round-trip. So the
rename is not a local tidy — it is a wide, wire-visible change across two
crates, and it deserves its own change and its own verification cycle.

Call sites found:

- `crates/octo-adapter-whatsapp/src/adapter.rs` — one site.
- `crates/octo-whatsapp/src/ipc/handlers/` — five sites, each binding
  `ts_mono_ns`.

## The decision to make

Two options, and they are not equivalent:

1. **Rename to `now_wall_ns` / `ts_wall_ns`.** Truthful, and a clean break
   is permitted — the tree is pre-production, so no compatibility window is
   owed. This is the smaller change and it removes the lie.
2. **Supply a real monotonic source.** Different concept, different
   guarantees, and it needs its own home under the placement criteria in
   RFC-0980. Only correct if a consumer actually needs monotonicity rather
   than an epoch timestamp.

The choice depends on what the consumers need, which is why this is a
mission rather than a drive-by fix.

## Scope

- Decide between option 1 and option 2 by reading what the consumers do
  with the value.
- Apply the rename across both crates, including the serialized field name.
- Keep the canonical clock as the single wall-clock read.

## Acceptance criteria

- [x] Option 1 (rename to `now_wall_ns` / `ts_wall_ns`) is recorded with the reason: consumers sort by `ts_unix_ms` and need an epoch timestamp, not monotonicity.
- [x] No name in either crate claims monotonicity for a wall-clock read: `now_mono_ns`, `ts_mono_ns` and `mono`-named locals are renamed and the doc comments say wall clock.
- [x] The tree builds, tests and lints clean after the rename (`cargo clippy` with `-D warnings`, per-crate tests).
- [x] No consumer needs monotonicity; the two monotonic producers that wrote
      `ts_wall_ns` were replaced with the canonical wall clock rather than
      renamed.

## Notes

This is the second half of a single defect. The first half — the helper
reading the operating system itself — was fixed by folding it onto
`octo_time::wall`. The second half, the name, was left alone on purpose.
Fixing the read without the name would have made the code read as though a
monotonic clock existed, which is worse than the original.
