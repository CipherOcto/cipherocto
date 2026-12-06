---
name: three-crates-declare-tracing-and-use-it-nowhere
description: "Three workspace crates declare the tracing dependency and reference it nowhere in the crate. octo-ident-storage declares tracing.workspace = true, octo-adapter-wechat and octo-core declare tracing = 0.1, and each has zero references in any .rs file including tests, with no feature gate that could use one. Cargo does not warn about an unused dependency, so no gate in this tree can see it. A declared dependency is a statement about what a crate needs, and an unused one makes that statement false. Found 2026-12-06 while scoping RFC-0957-A2's AC11 report sink, whose mission asserted the opposite — that octo-ident-storage has no dependency that could carry an operator channel."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0206
---

# Mission `three-crates-declare-tracing-and-use-it-nowhere` v1.0

## Status

Open. Found 2026-12-06 while scoping RFC-0957-A2's AC11's report sink. The
sibling mission `an-unattributed-revocation-has-no-report-sink` asserted that
`octo-ident-storage` "has no dependency that could carry one", and the manifest
says otherwise — which is how this surfaced.

## The finding

Three crates declare `tracing` and reference it nowhere:

| Crate                 | Declaration                | References in the crate |
| --------------------- | -------------------------- | ----------------------- |
| `octo-ident-storage`  | `tracing.workspace = true` | 0                       |
| `octo-adapter-wechat` | `tracing = "0.1"`          | 0                       |
| `octo-core`           | `tracing = "0.1"`          | 0                       |

Each count is over the **whole crate**, tests and benches included, and none of
the three has a `[features]` section that could gate a use.

## Why no gate reports it

**Cargo does not warn about an unused dependency.** There is no compiler
diagnostic, no clippy lint in the tree's `-D warnings` run, and no script among
the ten doc lints that reads a manifest's dependency list against its source. So
this is invisible to every gate this repository runs — which is a different kind
of finding from a failing gate: it is a class of defect **no gate looks for**.

## Why it matters

**A declared dependency is a statement about what a crate needs, and an unused
one makes that statement false.** Three consequences follow, and the third is
the one that bit this session:

1. **The dependency surface is larger than the crate's real needs.** A Layer C
   crate that declares a diagnostics framework it never calls is carrying an
   edge its code does not justify, and CLAUDE.md's rule is that a non-trivial
   dependency entry carries a comment saying why it is there — `octo-ident-storage`'s
   entry sits under `# Standard workspace deps.` with no rationale, which is
   exactly the shape that rule exists to prevent.
2. **It is a false signal to a reader.** A maintainer reading the manifest
   concludes the crate emits diagnostics, and a reviewer looking for an operator
   channel finds none — the manifest and the source disagree, and the manifest is
   the document a reader trusts first.
3. **It misled a mission into a false claim.** The report-sink mission concluded
   that no dependency could carry an operator channel, and therefore that the
   destination was "an architecture decision among options that do not exist".
   The dependency was already declared. The decision is real — what the channel
   carries and how it is bounded — but it is not a new dependency edge.

## What this mission must do

1. **Decide, per crate, whether the dependency is intended or vestigial.** An
   unused dependency that was never used is a manifest defect; one that was
   removed from the source while the manifest kept it is a different record.
2. **Do not delete on inference.** Whether an unused dependency should be
   removed is a maintainer's decision, not a side effect of finding it — the
   same rule this tree applies to unused helpers, which are retained rather than
   deleted. This mission records; it does not remove.
3. **Decide whether a gate should exist.** A check that reads each manifest's
   dependencies against its source is cheap to write and would catch this class.
   Whether it should be blocking depends on the answer to 1: a tree with a
   handful of intentional declarations cannot adopt a gate that reports them.

## Acceptance

- Each of the three declarations is classified as intended or vestigial, with
  the reason recorded in the manifest's own comment.
- A decision is recorded on whether a manifest-versus-source check is worth
  having, and if it is, whether it is blocking.
- No dependency is removed without the maintainer's approval.

## References

- `crates/octo-ident-storage/Cargo.toml` — `tracing.workspace = true`
- `crates/octo-adapter-wechat/Cargo.toml` — `tracing = "0.1"`
- `crates/octo-core/Cargo.toml` — `tracing = "0.1"`
- The sibling mission `an-unattributed-revocation-has-no-report-sink`, whose
  item 3 this finding corrected
