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

**Fixed.** The nightly job no longer passes `-p`, and all four copies of the
command now match. The correct form was verified against cargo-fuzz's own
source rather than guessed.

The tree contained two candidate directories and neither had ever run: the
developer guide said `cd crates/octo-wallet`, the root `Cargo.toml` exclude
comment said `cd crates/octo-wallet/fuzz`. cargo-fuzz 0.13.2's `find_package()`
resolves this: it walks up from the current directory and **skips any manifest
marked `package.metadata.cargo-fuzz`**, returning the first real cargo project.
`crates/octo-wallet/fuzz/Cargo.toml` carries that marker, so running from inside
the fuzz directory resolves the wallet crate. The job now uses
`working-directory: crates/octo-wallet/fuzz`.

What remains unverified is that the fuzzer actually runs: cargo-fuzz is not
installed in this tree, and the fuzz crate needs nightly plus a sanitized
build. The next scheduled run is the check. If it fails for a different reason,
that is a new finding, not a return of this one.

The findings below are kept as the record.

## Correction — what has landed since this was filed (2026-12-09)

Verified by reading `.github/workflows/zk-capability-circuit.yml`, the fuzz
target's module doc, and the developer guide at `8bd26ef43`.

**Claims that no longer hold.**

- "The scheduled job invokes `cargo fuzz run capability_zk_verify -p
octo-wallet-fuzz`, and cargo-fuzz rejects `-p`." The job now runs
  `cargo fuzz run capability_zk_verify -- -max_total_time=5400 -max_len=4096`
  from `working-directory: crates/octo-wallet/fuzz`
  (`.github/workflows/zk-capability-circuit.yml:243-246`).
- "The same invocation is documented as the run command inside the fuzz target's
  own module doc." All three copies now agree and none passes `-p`:
  `crates/octo-wallet/fuzz/fuzz_targets/capability_zk_verify.rs:26-31`,
  `docs/07-developers/zk-capability-circuit-guide.md:296-300`, and the root
  `Cargo.toml:66-69` exclude comment. The `package.metadata.cargo-fuzz` marker the
  Status relies on is present at `crates/octo-wallet/fuzz/Cargo.toml:8`.

**A residual the Status's "all four copies of the command now match" misses.**

- `.github/workflows/zk-capability-circuit.yml:257` still runs
  `cargo fuzz list -p octo-wallet`, in the `if: failure()` crash-report step.
  That is a fifth copy, it still passes the flag the rest of the file says is
  rejected, and it only executes after a crash — so it will fail on the one run
  where someone is trying to read a crash.

**What remains open.** Whether the fuzzer actually runs at all: cargo-fuzz is not
installed in this tree and the fuzz crate needs nightly plus a sanitized build.

**Not verified.** That the corrected form is accepted by cargo-fuzz — **not
verified**, since I did not run it.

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

### 2. The correct form is verified from cargo-fuzz's source

`cargo fuzz` is not installed in this tree, so the replacement was not executed
locally. It was checked against cargo-fuzz 0.13.2's `src/project.rs`:
`find_package()` walks up from the current directory and skips any manifest
whose `package.metadata.cargo-fuzz` is `true`, returning the first real cargo
project — so `cd crates/octo-wallet/fuzz` resolves the wallet crate, and the
`fuzz/Cargo.toml` in this tree carries exactly that marker.

The docs also confirm `cargo fuzz run <target>` has no `-p` option at all;
package selection is the directory, not a flag.

### 3. The failure is visible in the run list, not hidden

The failing run is `ZK Capability Circuit CI` on a commit from before this
session's work. It is the only failed run in the tree that is not explained by
a code defect or by the socket-readiness flake.

## What was done

1. `zk-capability-circuit.yml` drops `-p` and runs with
   `working-directory: crates/octo-wallet/fuzz`.
2. The fuzz target's module doc, the root `Cargo.toml` exclude comment (already
   correct) and `docs/07-developers/zk-capability-circuit-guide.md` all state
   the same command. The guide's item 4 claimed `-p octo-wallet-fuzz` was the
   correct invocation and cited a commit as a "workaround fix"; that claim is
   removed.
3. Verification is the next scheduled run — see §Status.

## Acceptance criteria

- The nightly job runs the fuzzer rather than exiting on an argument error.
- The documented run command in the fuzz target is the command that works.
- A corpus artifact is produced by at least one scheduled run.

## Why this is filed rather than attempted

Item 1 needs cargo-fuzz installed and a real invocation run, which is a
network install plus a multi-minute fuzz run. Item 2 is mechanical once item 1
is known. The risk of changing the command without running it is precisely the
defect being fixed.
