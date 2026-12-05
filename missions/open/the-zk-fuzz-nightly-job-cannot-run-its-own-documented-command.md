---
name: the-zk-fuzz-nightly-job-cannot-run-its-own-documented-command
description: "The scheduled cargo-fuzz job in zk-capability-circuit.yml invokes cargo fuzz run capability_zk_verify -p octo-wallet-fuzz, and cargo-fuzz rejects -p as an unexpected argument, so the job fails at step one and the fuzzer has never run in CI. The same invocation is documented as the run command inside the fuzz target's own module doc, so the error is written down in three places: the workflow, the target doc, and the nightly job's log. The corpus-upload and crash-report steps that follow are unreachable, and mission 0958-a AC-13 asks for 24h of fuzz coverage that has never been produced. The correct package-selection form is not verified locally because cargo-fuzz is not installed in this tree."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957
---

# Mission `the-zk-fuzz-nightly-job-cannot-run-its-own-documented-command` v1.0

## Status

Open. Found while checking why the `ZK Capability Circuit CI` workflow has a
failed run: the failure is not in the circuit, it is in the fuzz job's command
line.

## The finding

`.github/workflows/zk-capability-circuit.yml` runs, on schedule:

```bash
cargo fuzz run capability_zk_verify -p octo-wallet-fuzz \
    -- -max_total_time=5400 -max_len=4096
```

cargo-fuzz rejects it:

```text
error: unexpected argument '-p' found
##[error]Process completed with exit code 2.
```

The job therefore fails at its first step. The corpus-upload step and the
crash-report step that follow never execute, so no corpus is accumulated
across runs — which is the mechanism the job's own comment relies on ("Real
24h coverage is achieved via CORPUS accumulation across runs").

The same command is the documented run instruction inside the fuzz target:

````rust
//! **Run:**
//! ```bash
//! cargo fuzz run capability_zk_verify -p octo-wallet-fuzz
//! # 24h nightly:
//! cargo fuzz run capability_zk_verify -p octo-wallet-fuzz -- -max_total_time=86400
//! ```
````

So the invocation that cargo-fuzz refuses is written down in the workflow, in
the target's module doc, and in the nightly job's own log.

## Why it matters

Mission 0958-a AC-13 asks for `capability_zk_verify` to be fuzzed for at least
24 hours on a nightly schedule with no panic. That gate has never produced a
single fuzzed input. The workflow's presence reads as coverage; the log says
the command never started.

This is the same shape as the other defects this tree has been closing: a gate
that is green-shaped rather than green. Here it is not even green — it fails —
but the failure is an argument error, so it is easy to read as a CI
infrastructure problem rather than as "the fuzz gate does not exist".

## Measured since filing

### 1. The target and package are real

`crates/octo-wallet/fuzz/Cargo.toml` declares `name = "octo-wallet-fuzz"` with
a `[[bin]]` target `capability_zk_verify` at
`fuzz_targets/capability_zk_verify.rs`. The target's doc records a prior
correction (Round 5 F-31) from `-p octo-wallet` to `-p octo-wallet-fuzz` — the
package name was fixed, the flag form was not checked against cargo-fuzz.

### 2. The correct form is not verified here

`cargo fuzz` is not installed in this tree (`cargo` reports "no such command:
`fuzz`"), so the replacement invocation has not been executed. The likely
forms are running from `crates/octo-wallet/fuzz` directly, or a cargo-fuzz
option that selects the fuzz directory. Whichever is chosen must be run once
before the workflow is changed, because the current failure is exactly the
consequence of writing an invocation nobody executed.

### 3. The failure is visible in the run list, not hidden

The failing run is `ZK Capability Circuit CI` on a commit from before this
session's work. It is the only failed run in the tree that is not explained by
a code defect or by the socket-readiness flake.

## Scope

1. Determine the invocation cargo-fuzz accepts for this target and verify it
   runs.
2. Correct the workflow, the fuzz target's module doc, and any other copy of
   the command.
3. Confirm the corpus-upload and crash-report steps actually execute, and that
   the corpus accumulates across runs.

## Acceptance criteria

- The nightly job runs the fuzzer rather than exiting on an argument error.
- The documented run command in the fuzz target is the command that works.
- A corpus artifact is produced by at least one scheduled run.

## Why this is filed rather than attempted

Item 1 needs cargo-fuzz installed and a real invocation run, which is a
network install plus a multi-minute fuzz run. Item 2 is mechanical once item 1
is known. The risk of changing the command without running it is precisely the
defect being fixed.
