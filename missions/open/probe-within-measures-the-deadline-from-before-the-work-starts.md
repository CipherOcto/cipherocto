---
name: probe-within-measures-the-deadline-from-before-the-work-starts
description: "probe_within documents a contract it does not implement. Its doc comment says the budget is about the work and not the queue it waited in, and that the work records when it started so a deadline passed while queued is waited out. The implementation starts the budget before the blocking closure has run, and the started flag only distinguishes never-started from started — never started-late. A probe that starts at 199ms of a 200ms budget and takes 1ms is therefore reported as a dependency timeout. The inner five-second queue wait emits the same message with the same 200ms figure, so a queue wait and a slow dependency are indistinguishable to a caller. The test that asserts the property fails on a loaded runner, and its comment claims it holds on every runner in every load."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0905
---

# Mission `probe-within-measures-the-deadline-from-before-the-work-starts` v1.0

## Status

Open. Found because it turned a docs-only commit's Coverage workflow red:
`stoolap_check_fails_on_the_open_and_not_on_the_timeout` failed on
`31a164e3` with `stoolap probe timeout (200ms)`. The commit changed two
markdown files.

## The finding

`probe_within` in `crates/quota-router-core/src/health.rs` states its contract
in its own doc comment:

> The budget is the time the dependency may take to answer. The blocking pool's
> queue is not the dependency, and a probe that reports a timeout for work it
> never started is reporting the queue — which is what a loaded runner produces,
> and a timeout message there says nothing about the dependency.
>
> So the work records when it started. A deadline that passed while the work was
> still queued is waited out, and the work's own answer is reported; a deadline
> that passed while the work was **running** is the dependency being slow, which
> is what the budget is for.

The implementation does half of this. It records a start flag and it waits out
work that never started:

```rust
let started = Arc::new(Mutex::new(None::<Instant>));
let slot = started.clone();
let mut probe = tokio::task::spawn_blocking(move || {
    *slot.lock().unwrap() = Some(Instant::now());
    work()
});
match tokio::time::timeout(budget, &mut probe).await {
```

The budget begins at the `timeout` call, before the closure has been scheduled,
let alone run. The flag then distinguishes exactly two cases — the closure had
started by the time the budget expired, or it had not — and the first branch
reports a dependency timeout:

```rust
Err(_) => {
    let had_started = started.lock().unwrap().is_some();
    if had_started {
        // The work was running and did not answer in time.
        return CheckResult { status: Unhealthy,
            message: Some(format!("{label} probe timeout ({}ms)", budget.as_millis())) };
    }
```

So a probe that starts at 199ms of a 200ms budget and finishes 1ms later is
reported as a dependency that failed to answer in 200ms. The documented
distinction — "passed while queued" versus "passed while running" — is not
implemented; only "never started at all" is handled. The `Instant` is recorded
and then never read, which is the tell: the code has the datum the contract
needs and does not use it.

### The two timeout messages are the same string

The inner wait that covers the never-started case is bounded at five seconds and
reports:

```rust
Err(_) => CheckResult { status: Unhealthy,
    message: Some(format!("{label} probe timeout ({}ms)", budget.as_millis())) },
```

`budget` is the outer 200ms budget, so a five-second wait in the blocking pool's
queue produces `stoolap probe timeout (200ms)` — the same string as a dependency
that genuinely took too long. A caller, a dashboard, or a test cannot tell a
saturated pool from a slow dependency, which is the confusion the doc comment
sets out to eliminate.

### The test asserts a property the implementation cannot hold

`stoolap_check_fails_on_the_open_and_not_on_the_timeout` asserts that the
message does not contain `timeout`, and its comment says why it believes this is
load-independent:

> The property is asserted by the probe's own message rather than by the wall
> clock: the timeout case carries its own message, and a clock bound fails on a
> loaded runner ... The message says exactly which of the two happened, on every
> runner, in every load.

That last claim is false, and the mechanism is the one above: the message says
which of the two happened only if the work's start time is compared against the
budget, and it is not. On a loaded runner the budget expires after the closure
has started but before it has finished, and the test fails.

This is not hypothetical — it is what happened. The sibling test
`stoolap_check_success_on_real_file` is already `#[ignore]`d with the reason
"CI-only environmental flake: fork DB open + 200ms probe timeout is
timing-sensitive on slow CI runners ... pre-existing fork behavior change, not a
regression." The class was known; this instance was missed, and the comment on
the missed one asserts the opposite of the truth.

## Why it matters

The failure mode is a false diagnosis, which is worse than a slow probe. A
saturated blocking pool is an operational condition an operator can act on; a
dependency that will not answer in 200ms is a different one. The probe currently
reports the first as the second, and does so precisely when the system is under
load — that is, exactly when the distinction matters most.

It also costs the tree a red workflow on commits that cannot have caused it. A
docs-only commit that turns CI red trains everyone to ignore red, and the flake
is not rare: it is a function of runner load.

## Scope

1. Start the budget when the work starts, not when the task is spawned. The
   `Instant` already recorded is the datum; the budget should be measured from
   it, so "queued past the deadline" and "running past the deadline" become
   distinguishable as the doc comment promises.
2. Give the two timeout paths different messages, and make each state its own
   figure. A queue wait must not be labelled with the dependency's budget.
3. Correct the comment on
   `stoolap_check_fails_on_the_open_and_not_on_the_timeout` so it stops claiming
   load-independence it does not have, or make the claim true by fixing item 1 —
   which is the better outcome, since the test is asserting a real property.
4. Decide whether the sibling `#[ignore]` is still needed once the deadline is
   measured from the work's start. If it is, the reason should change from
   "environmental flake" to whatever still makes it environment-dependent.
5. Check the other two probes for the same shape. `ProvidersDependencyChecker`
   uses a bare `tokio::time::timeout` over `spawn_blocking` with no start
   recording at all, so it has the queue-counted-as-dependency problem in full.

## Acceptance criteria

- A probe that is queued past its budget and then answers quickly reports the
  work's answer, not a timeout.
- A probe that runs past its budget reports a timeout, and the message
  distinguishes it from a queue wait.
- No timeout message reports a budget figure that is not the budget that was
  exceeded.
- `stoolap_check_fails_on_the_open_and_not_on_the_timeout` passes under load
  without `#[ignore]`, or its comment states accurately why it cannot.
- Every comment in `probe_within` that describes what the code does, is true.

## Why this is filed rather than attempted

Item 1 changes the timing contract of a production health probe on the
readiness path, and item 5 widens it to two more probes. The fix is small, but it
is a behaviour change to a live endpoint rather than to the RFC-0977/0978
programme this was found under, and it deserves its own change with its own
tests rather than being folded into an unrelated commit. It is filed now so the
next red Coverage run is understood rather than rerun.

### What has landed (2026-12-09)

Scope items 1 through 5 are implemented. The budget is measured from the
work's own start rather than from the spawn, so a probe that sat in the
blocking pool's queue past its budget is waited out and reports the work's
answer, and a probe that ran past its budget reports a dependency timeout.
The wait for a thread is bounded separately and its expiry reports the queue
bound that expired, so a saturated pool and a slow dependency no longer share
a message. `ProvidersDependencyChecker`, which had the same shape with no
start recording at all, now shares the contract.

The load-independence claim on
`stoolap_check_fails_on_the_open_and_not_on_the_timeout` is now true rather
than false, and the sibling `#[ignore]` reason changes from environmental
flake to the real remaining dependency, the cost of a fork `Database::open`.

The gate was checked in the failing direction by measuring the budget from
the spawn again, which reproduces this mission's defect exactly: a probe
queued past its budget reports `queued probe timeout (50ms)` instead of the
work's answer.

§Why this is filed rather than attempted asked for its own change with its own
tests rather than being folded into an unrelated commit, which a dedicated
commit satisfies. The mission's status is unchanged; this records the work.
