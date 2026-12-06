---
name: the-live-whatsapp-tests-do-not-compile-and-no-gate-would-notice
description: "Two octo-whatsapp integration test files are gated behind the live-whatsapp feature, and one of them does not compile: live_daemon_test.rs has 22 errors against InboundEvent variants that no longer exist (GroupChange, Connection, Call) and fields that were renamed. Nothing in CI compiles them. No workflow enables live-whatsapp, octo-whatsapp is in no coverage shard, and the only workspace-wide all-features clippy step ends in `|| true` in lint.yml, so it cannot fail. The same file's own comment block says a check that cannot fail is not a check. The tree therefore carries a test suite that has silently drifted from the adapter it exercises."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-14T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0850
---

# Mission `the-live-whatsapp-tests-do-not-compile-and-no-gate-would-notice` v1.0

## Status

Open. Found while compiling `octo-whatsapp` with `--all-features` after
repairing `it_daemon_chain.rs`, which had the same class of drift.

## The finding

`crates/octo-whatsapp/tests/` holds two integration test files gated by
`#![cfg(feature = "live-whatsapp")]`:

| File                  | Lines  | Compiles under `live-whatsapp` |
| --------------------- | ------ | ------------------------------ |
| `it_daemon_chain.rs`  | ~2,800 | yes, after the repair below    |
| `live_daemon_test.rs` | ~5,500 | **no — 22 errors**             |

`live_daemon_test.rs` fails against `InboundEvent` as it exists today:

- 7 × `E0026` — `Unknown` has no field named `raw`; the variant carries
  `wacore_event` and `variant_label`.
- 6 × `E0599` — no variant named `GroupChange`.
- 4 × `E0599` — no variant named `Connection`.
- 2 × `E0599` — no variant named `Call`.
- 2 × `E0433` — `events::ConnectionKind` does not exist.
- 1 × `E0433` — `events::GroupChangeKind` does not exist.

These are not typos. The adapter's typed-variant surface moved on, and a
live test suite that exercises exactly that surface was left behind.

## Why nothing caught it

Three independent gaps, any one of which would have hidden it:

1. **No workflow enables `live-whatsapp`.** A grep of `.github/workflows/`
   for the feature returns nothing, so the gated files compile to empty
   test binaries on every run.
2. **`octo-whatsapp` is in no coverage shard.** `coverage.yml` shards
   `octo-network`, `octo-cli`, the matrix and telegram onboard crates,
   and three core groups — none of which contains `octo-whatsapp`. The
   `--all-features` coverage runs therefore never compile it either.
3. **The only workspace-wide `--all-features` clippy cannot fail.**
   `lint.yml`'s "Rust clippy" step is
   `cargo clippy --all-targets --all-features -- -D warnings || true`.
   The `|| true` swallows every failure, compile errors included.

   **Corrected 2026-12-05: this understates it, twice.** The step does not
   merely swallow failures — it **has never reached clippy**. The Lint job does
   not install `libdbus-1-dev`, so the build dies in `libdbus-sys`'s build
   script before any crate compiles, on every run. And even with that fixed,
   `--all-features` **cannot compile this workspace**: it enables both
   `litellm-mode` and `any-llm-mode` on `quota-router-core`, which
   `crates/quota-router-core/src/router.rs` refuses with a deliberate
   `compile_error!`. So removing the `|| true` would not have caught these 22
   errors either — the step would have gone red for a missing system library,
   and then permanently red for a feature pair no fix could clear, with the
   compile errors invisible behind both. The Lint job now installs the system
   deps and lints default features and every target; see mission
   `the-lint-jobs-clippy-step-has-never-run-clippy`.

   **What that means for this mission's item 3.** A workspace-wide
   `--all-features` gate is not available, so the `live-whatsapp` feature has no
   safety net of that shape and will not get one. The feature-gated code is
   linted by nothing.

The third is the sharpest. The same workflow file, four steps later,
carries a comment explaining that its other steps swallow their exit
codes, that "a failure in any of them is invisible", and that "a check
that cannot fail is not a check" — and then adds two lints that are
gating precisely because of that. The clippy step was left behind.

## What was repaired

`it_daemon_chain.rs` compiled with two errors of the same class and is
fixed:

- The cold-boot pre-seed constructed `InboundEvent::Unknown { raw, ..,
untrusted }`. It now builds the current shape, with the marker carried
  in `wacore_event`.
- `wait_for_marker_in_events` looked for a `raw` field on the serialized
  event, which no longer exists, so the assertion could never have
  passed even once the file compiled. It now reads `wacore_event`
  alongside `text` and `sender`.

That second one matters for the mission: repairing only the compile
error would have produced a test that compiles and then fails for the
wrong reason, and the failure would have been read as a restart bug
rather than a stale assertion.

## Scope

1. Decide what `live_daemon_test.rs` is for. Either it is repaired
   against the current adapter surface, or it is deleted. It cannot stay
   as a file that does not compile.
2. If it is repaired, the work is a port of a live-session suite to a
   changed typed-variant surface — `GroupChange`, `Connection` and `Call`
   need to be mapped onto whatever replaced them, and `ConnectionKind` /
   `GroupChangeKind` onto their successors.
3. Remove the `|| true` from the workspace clippy step in `lint.yml`, or
   replace it with a baselined gate that fails on new findings. The
   tree's own pattern for this is the two RFC lints in the same file:
   baselined, so an existing backlog does not block the gate, and
   non-zero on anything new.
4. Add `octo-whatsapp` to a coverage shard, or record why it is excluded.

## Acceptance criteria

- Every test file in the tree compiles under the features that include
  it.
- A workspace-wide `cargo clippy --all-targets --all-features` failure
  fails CI.
- No test asserts on a field or variant that no longer exists.

## Why this is filed rather than attempted

Repairing `live_daemon_test.rs` means porting a live WhatsApp session
suite onto a changed event surface, and it cannot be run here: it needs a
paired device. Porting it blind would produce tests that compile and
assert nothing true. The gate question is the more valuable half and is
also the one with a decision in it: removing `|| true` turns the Lint
job red on whatever backlog exists, so it needs the baselining treatment
the RFC lints already have rather than a one-line edit.
