---
name: the-lint-jobs-clippy-step-has-never-run-clippy
description: "The Lint job's workspace-wide all-features clippy step has never linted anything. It dies in libdbus-sys' build script because the job does not install libdbus-1-dev, so the build fails before any crate compiles, and the step's `|| true` swallows it. Five other workflows install those packages through the same shared script; this job was the only one that did not. The step is therefore not a gate that swallows failures — it is a step that has never reached the linter."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0853
---

# Mission `the-lint-jobs-clippy-step-has-never-run-clippy` v1.0

## Status

Open. Measured on the Lint run for `7039e7f3` (run `47569309106`), whose clippy
step is the subject of this finding.

## The finding

`lint.yml`'s "Rust clippy" step was:

```yaml
- name: Rust clippy
  run: |
    if [ -f Cargo.toml ]; then cargo clippy --all-targets --all-features -- -D warnings || true; fi
```

Two things are wrong with it, and the second is worse than the first.

**1. It swallows its exit code.** That was already known, and the file's own
comment says a check that cannot fail is not a check.

**2. It has never reached clippy at all.** The Lint job installs Node, Python
and `cargo-audit`, and then runs clippy. It does **not** install the system
packages the Rust build needs. The build therefore dies here, on every run:

```
The system library `dbus-1` required by crate `libdbus-sys` was not found.
thread 'main' panicked at libdbus-sys-0.2.7/build.rs:25:9:
explicit panic
warning: build failed, waiting for other jobs to finish...
```

The dependency chain is `octo-cable` → `bluer` → `dbus` → `libdbus-sys`, and
`bluer` is a plain dependency of `octo-cable`, not a feature-gated one.

**So the step is not a gate that hides failures. It is a step that has never
produced a single lint finding**, and the `|| true` is what made that invisible
rather than what caused it.

**Every other workflow that builds the workspace already knows this.**
`ci.yml`, `coverage.yml`, `exercise-path.yml`, `quota-router.yml` and
`zk-capability-circuit.yml` each call `bash scripts/ci/install-system-deps.sh`,
whose own header comment names this exact failure and this exact dependency
chain. The Lint job was the one that did not.

## What was changed

`lint.yml` now runs `bash scripts/ci/install-system-deps.sh` before clippy, so
the step can compile the workspace and reach the linter.

The step **still does not fail the job**, and that is now written in the step
rather than left as a bare `|| true`: it writes `clippy: clean` or
`clippy: FAILED (see the step log)` into the job summary, so a reader sees the
outcome instead of a green step.

## The measurement (2026-12-05, run 47590682585)

The first run in which the step reached clippy reported **one thing, and it was
not a lint finding**:

```
error: Cannot enable both 'litellm-mode' and 'any-llm-mode' — use 'full' for both
  --> crates/quota-router-core/src/router.rs:23:1
error: could not compile `quota-router-core` (lib) due to 1 previous error
```

`--all-features` enables both features by definition, and `quota-router-core`
refuses that pair with a deliberate `compile_error!` — RFC-0917's
provider-strategy exclusivity, which is a correct guard and not a defect.

**So `--all-features` can never compile this workspace**, and the step as
written had **two** independent reasons to be red on every run, neither of them
a lint finding. Removing the swallow-on-failure alone would therefore have made
Lint permanently red for a reason no amount of fixing clippy findings could
clear.

The step now lints **default features and every target**, which is the form that
can compile and therefore the form that can be measured. The backlog in that
form is still unmeasured — that is the next thing this mission owes.

## Why the swallow-on-failure was not removed in the same change

Removing it would turn the Lint job red on a backlog **nobody has measured**.
That would block every pull request in the tree on findings that have never been
seen, and the honest state is that the size of that backlog is unknown — not
zero.

The tree's own pattern for this is the two RFC lints in the same file: baselined,
so an existing backlog does not block the gate, and non-zero on anything new.

## Scope

1. Read the clippy step's output on the first run after the system-deps fix, and
   **measure** the backlog: how many findings, in which crates, and how many are
   real against how many are the `--all-features` combinations that the tree
   excludes on purpose.
2. Decide the gate's shape from that measurement. Either the backlog is small
   enough to fix outright, or it is baselined the way the RFC lints are.
3. Drop the swallow-on-failure, so a **new** finding fails CI.

**Item 1 is partly done, and what it found changed the step.** The
`--all-features` form cannot compile the workspace at all, so there is no
backlog to measure in it — see the measurement above. The step now lints default
features and every target, and the backlog in **that** form is what item 1 still
owes.

**A separate question this raises, and does not answer.** `--all-features` is
the only form that would compile the feature-gated code — the
`live-whatsapp` tests, for one — and it is unavailable for the whole workspace
because one crate's feature union is deliberately unbuildable. Whether the tree
wants a per-crate all-features lint for the crates whose unions do compile is a
gate-design decision, and it is not made here.

## Acceptance criteria

- The clippy step reaches the linter and its result is visible in the job
  summary.
- The backlog is measured and written down, with the number of findings.
- A new clippy finding fails CI, and the existing backlog does not.

## Why this matters beyond the one step

This is the mechanism behind an earlier finding. Mission
`the-live-whatsapp-tests-do-not-compile-and-no-gate-would-notice` recorded that
`live_daemon_test.rs` has 22 compile errors under the `live-whatsapp` feature
and that the workspace-wide all-features clippy step would be the thing that
catches them. **It would not have**, even with the swallow-on-failure removed:
the step cannot compile the workspace on this runner, so it would have stayed
red for a missing system library and the 22 errors would have stayed invisible
behind it. That mission's reasoning about its own safety net is corrected here.
