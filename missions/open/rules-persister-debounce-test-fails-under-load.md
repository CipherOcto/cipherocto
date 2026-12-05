---
name: rules-persister-debounce-test-fails-under-load
description: "The rules persister's debounce test waits 2 seconds for a 50 millisecond debounce window to write to disk, and fails when the crate's 912 lib tests run together on a loaded machine. It passes in isolation. The wait is a real deadline, so this is not the hand-rolled fixed-budget bug that the daemon socket tests had; it is a budget that is merely too small for a saturated runner."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
---

# Mission `rules-persister-debounce-test-fails-under-load` v1.0

## Status

Open. Observed while validating the daemon socket-readiness fix: a full
`cargo test -p octo-whatsapp` run failed this one lib test, and a rerun of
the same test alone passed.

## The finding

`rules::persister::tests::debounce_idle_writes_after_window` spawns a
persister with a 50 ms debounce window, enqueues one upsert, and waits for
the rule to reach disk:

```text
let (p, h) = spawn_for(&dir, 50);
p.enqueue_op(PersistOp::Upsert(dummy_rule("r1", 1))).await.unwrap();
let ok = wait_until(
    || p.storage_path().exists() & p.snapshot().contains_key("r1"),
    std::time::Duration::from_secs(2),
);
assert!(ok.await, "debounce should write the rule to disk");
```

`wait_until` is a proper deadline loop, so the shape is right. The budget is
not: a 50 ms window has to lose 2 seconds of scheduling to fail, which is
what a saturated runner produces when 912 lib tests and roughly forty
integration binaries compete for the same cores.

## Why it matters

The failure is indistinguishable from a real persister regression — the
assert message is `debounce should write the rule to disk`, which reads as
"the persister is broken". A flake that impersonates a correctness bug
costs a rerun and a false lead every time it fires, and CI has already
burned reruns on flakes in this crate.

## Suggested fix

Raise the wait to a budget that survives a saturated runner while still
bounding a genuinely stuck persister, and make the failure message say how
long it waited. The daemon socket tests moved to a shared deadline helper
with a 15 second bound in `crates/octo-whatsapp/tests/common/mod.rs`; this
test lives in `src/`, so it cannot use that helper and needs its own
constant.
