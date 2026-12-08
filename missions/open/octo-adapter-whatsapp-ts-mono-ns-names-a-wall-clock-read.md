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

Open, low priority. Deliberately not fixed alongside the wall-clock helper
folding.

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

- [ ] The chosen option is recorded with the reason.
- [ ] No name in either crate claims monotonicity for a wall-clock read.
- [ ] The tree builds, tests and lints clean after the rename.
- [ ] Any consumer that genuinely needs monotonicity gets a real source, not
      a renamed wall clock.

## Notes

This is the second half of a single defect. The first half — the helper
reading the operating system itself — was fixed by folding it onto
`octo_time::wall`. The second half, the name, was left alone on purpose.
Fixing the read without the name would have made the code read as though a
monotonic clock existed, which is worse than the original.
