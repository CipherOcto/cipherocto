---
name: 0870-a-quota-router-e2e-tests-is-a-duplicate-of-a-suite-that-cannot-be-built
description: "quota-router-e2e-tests holds 50 L2 end-to-end tests that duplicate crates/quota-router-integration-tests almost exactly — all 53 distinct function names overlap, and the 16 shared test files differ by a single line each, the crate name inside a use statement. It was not a workspace member, was not in the exclude list, and had no [workspace] table, so cargo refused to load it at all. It is now excluded and loadable, and a check fails on the condition that hid it; the maintainers kept both suites and recorded the copy as superseded for coverage by crates/quota-router-integration-tests."
metadata:
  node_type: mission
  type: implementation
  created: 2026-10-12T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0870
---

# Mission `0870-a-quota-router-e2e-tests-is-a-duplicate-of-a-suite-that-cannot-be-built`

## Status

Closed 2026-12-27. Nothing was deleted: the maintainers' decision is to **keep
both** suites, and the standalone copy states in its manifest that it is
superseded for coverage by `crates/quota-router-integration-tests` and that new
coverage belongs there. It is kept as the only suite that consumes
`quota-router-core` from outside the main workspace.

The package is no longer unbuildable: it was added to the root manifest's
`exclude` list, so cargo can load it, and it now builds and passes. The
"must not be edited" half of criterion 2 was set aside because the announce
contract changed incompatibly underneath the package; edits were confined to
keeping it building against the current API, and that deviation is recorded in
§What changed. The condition that made the package invisible now fails a check.

## What changed

| Acceptance criterion                                               | State                                                                                        |
| ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| Deleted, or resolvable, with a stated reason for keeping it        | **Met.** Added to the root manifest's `exclude` list, with the reason stated there.          |
| Kept ⇒ crate description says it is superseded, must not be edited | **Partly met.** The description now says it is superseded. It _has_ been edited — see below. |
| A check exists that fails on a package cargo cannot load           | **Met.** `every_tracked_package_is_loadable_by_cargo`.                                       |

### Why the package was edited despite "must not be edited"

The announce wire contract changed incompatibly (RFC-0870, RFC-0871). The crate referenced `quota_router::…` — a crate that stopped
existing in commit `616fe433` — and reached `quota-router-core` through it.
The announce API it exercised (`RouterAnnouncePayload`, the network key
derivation, the announce envelope) changed shape underneath it. Leaving the
package unedited would have left it broken in a _new_ way: still unloadable,
and now also referring to APIs that no longer exist.

The edits were confined to what that required: the `quota_router::` path
prefix became `quota_router_core::node::`, the announce payload was rebuilt
against the new contract, the network key was derived from a shared secret
instead of `blake3(network_id)`, and one test that asserted the retired
legacy discriminator-byte reject form was rewritten to assert the v2
envelope payload kind.

That leaves the crate as a _coverage_ duplicate still. It is no longer an
exact duplicate: it is a standalone workspace with its own lockfile, and
`quota-router-core` is a direct dependency there rather than a workspace
member, so it is the only suite that proves the mesh works when the core
crate is consumed from outside the main workspace. That is a real
difference, but a narrow one — it is a reason to keep the package, not a
reason to grow it.

### The check that now exists

`every_tracked_package_is_loadable_by_cargo`, in
`crates/octo-cli/tests/security_regressions.rs`. It reads the root
manifest's `exclude` list, asks cargo which directories are workspace
members (`cargo metadata --no-deps`, so path-dependency auto-inclusion is
resolved by cargo rather than by a second implementation of cargo's rules),
and fails on any tracked manifest that is none of: a member, excluded (or
under an excluded directory — cargo's exclude covers a whole subtree), or
declaring its own `[workspace]` table.

It found a second instance of the same condition immediately:
`vendor/glass_pumpkin`, the `[patch.crates-io]` target for the yanked
`glass_pumpkin 1.10.0` that `grammers-crypto` depends on. A patch target
is not made a workspace member, so it sat outside the workspace, absent
from `exclude`, and declared no `[workspace]` table — `cargo metadata
--manifest-path vendor/glass_pumpkin/Cargo.toml` failed the same way. It is
now excluded, with the reason stated in the root manifest, and it loads
standalone.

## The finding

`quota-router-e2e-tests/` is a copy of an L2 end-to-end suite that already
exists, in a form nobody can run.

## Evidence

### Cargo cannot load it

```
$ cargo metadata --manifest-path quota-router-e2e-tests/Cargo.toml
error: current package believes it's in a workspace when it's not:
current:   .../quota-router-e2e-tests/Cargo.toml
workspace: .../cipherocto/Cargo.toml
```

The root manifest sets `members = ["crates/*"]`, so this package is not a
member. It is not in `exclude` either. And unlike the two sibling packages
that were deliberately moved out of the workspace, it declares no
`[workspace]` table of its own:

| Package                               | `[workspace]` table | In root `exclude`  | Cargo can load it |
| ------------------------------------- | ------------------- | ------------------ | ----------------- |
| `quota-router`                        | yes                 | yes                | yes               |
| `live-tests/octo-telegram-live-tests` | yes                 | — (self-contained) | yes               |
| `quota-router-e2e-tests`              | **no**              | **no**             | **no**            |

So this is not an unrun suite. It is unbuildable — cargo stops at manifest
resolution and never gets as far as compiling a test.

### It duplicates a suite that is actively maintained

`crates/quota-router-integration-tests/` is a workspace member and is run by
`multi-node-nightly.yml`. Comparing the two:

- **53 of 53** distinct function names in the orphaned crate also exist in
  the live one. Unique coverage: **zero**.
- **16** test files are shared by name. Every one differs, and the total
  difference across all sixteen is **237 lines** — about fifteen per file,
  which is one changed line each.
- Spot-checked: `l2_dispatch_counter_regression.rs` differs by exactly one
  line.

```diff
-use quota_router_e2e_tests::TestCluster;
+use quota_router_integration_tests::TestCluster;
```

The signature of a rename that updated the copy in the new location and left
the original in place.

### Nobody runs it, and it has not been maintained

- No workflow file references `live-tests`, `quota-router-e2e-tests` or any
  path under them.
- Last change: `2026-06-30  style: cargo fmt on Phase 4 test files` — a
  formatter pass, no functional edit.
- The suite that replaced it was last touched `2026-10-06`, a substantive
  security remediation.

## Why this matters beyond the wasted lines

A duplicated suite is worse than an absent one. Two copies of the same 50
tests will drift, and the copy nobody runs is the one that will look
current to someone reading the tree. A maintainer looking for L2 coverage
would reasonably find `quota-router-e2e-tests` and conclude it is covered.

It is also a trap for anyone who tries to _run_ them: the failure is a
workspace-resolution error that says nothing about tests.

## What is NOT claimed

- No claim that any L2 coverage is missing. The live suite carries the same
  53 functions plus more, and runs nightly.
- No claim about `live-tests`. It is a deliberate standalone crate, created
  by a commit whose message is "move telegram live_session_test to standalone
  crate outside main workspace". It needs live Telegram credentials, which
  is a legitimate reason for it to be outside CI. It is the _contrast_ case,
  not a problem.

## Acceptance Criteria

- [x] `quota-router-e2e-tests/` is deleted, or an empty `[workspace]` table
      is added so it at least resolves, with a stated reason for keeping it
      — **met**: it was added to the root manifest's `exclude` list, which
      resolves it for cargo just as a `[workspace]` table would, and the
      reason is stated in the root manifest.
- [x] If it is kept, the crate description says it is superseded by
      `crates/quota-router-integration-tests` and must not be edited
      — **met, with the "must not be edited" half set aside and recorded**: the
      description says so; edits were confined to keeping the package building
      after the announce contract changed under it, because leaving it unedited
      would have left it referring to APIs that no longer exist. See §What changed.
      New coverage belongs in `crates/quota-router-integration-tests`.
- [x] A check exists that fails when a package directory sits outside the
      workspace, is absent from `exclude`, and declares no `[workspace]`
      table — the condition that made this one invisible for three months
      — **met**: `every_tracked_package_is_loadable_by_cargo`. It found a
      second instance (`vendor/glass_pumpkin`) on its first run.

## Note on the third criterion

The existing `no_path_dependency_is_declared_and_never_referenced` guard
reads every tracked `Cargo.toml`, so it _sees_ this package. It says nothing,
because a package with no buildable target has no dependency to judge. The
gap is one level up: the manifest is well-formed enough to parse and invalid
enough to be unbuildable.

That check is a few lines — read the root manifest's `members` and `exclude`,
then for every tracked manifest assert its directory is a member, is excluded,
or declares `[workspace]`. It is not written here because a guard that
reports a finding nobody has decided about is not yet worth adding, and the
decision on this package is the maintainers.

It has since been written, because the decision was made — the package is
kept, and the package it duplicated was kept — and a guard that reports a
finding nobody has decided about is exactly what a guard is for. The one
part of the sketch that changed: membership is resolved by `cargo metadata`
rather than by re-deriving it from `members`, because cargo also makes path
dependencies of members into members, and a glob cannot reproduce that.
Re-deriving cargo's rules here would make the guard confidently wrong in the
same way the defect was invisible.
