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

### What has landed (2026-12-09)

The wait is now a named constant at 15 seconds, matching the bound the
daemon socket tests already use, and the failure message states how long it
waited. This test lives in `src/`, so it carries its own constant rather
than using `crates/octo-whatsapp/tests/common/mod.rs`.

This raises a wait rather than adding a gate, so there is no gate here to
mutation-check. A genuinely stuck persister still fails, later, and now says
what it waited for. The mission's status is unchanged.

### A sibling flake in the same crate, still open

The socket-readiness bound this mission was observed against did not hold on
every runner. On `f07d6cb1c` the `CI` job failed
`it_health_phase5::health_get_uptime_is_a_finite_number` with `timed out
dialing`, and the job passed on re-run of the identical commit with no code
change. `dial` already retries to the 15 second `SOCKET_READY_TIMEOUT`, and
the test ran 15.14 seconds, so the daemon was not listening within the bound
under a runner booting roughly fifty daemon-booting test binaries at once.

That is a different defect from this one and is not covered by this mission.
It is recorded here because both are load flakes in the same crate and the
next reader will otherwise assume the 15 second bound settled the class.
