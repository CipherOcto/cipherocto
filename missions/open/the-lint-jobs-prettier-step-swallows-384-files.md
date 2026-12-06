---
name: the-lint-jobs-prettier-step-swallows-384-files
description: "The Lint job's prettier step runs `prettier --check .` and swallows the result, and the result is that 384 files are not prettier-clean. The list includes RFCs, workflow files, JSON test fixtures and checked-in skill files. It is the same defect as the clippy step in the same job — a check that cannot fail — but unlike clippy the backlog here is measured, so the question is not what it hides but how a backlog of that size should be cleared."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0853
---

# Mission `the-lint-jobs-prettier-step-swallows-384-files` v1.0

## Status

Open. Measured on the Lint run for `0ff241e6` (run `47590682585`).

## The finding

`lint.yml`'s "Run Prettier" step is:

```yaml
- name: Run Prettier
  run: prettier --check . || true
```

On the run above it reported:

```
Code style issues found in 384 files. Run Prettier with --write to fix.
```

So the step is a check that cannot fail, with a backlog that is now **measured**
rather than unknown. It sits in the same job as the clippy step, whose own
defect is recorded in mission
`the-lint-jobs-clippy-step-has-never-run-clippy`; the difference is that this
one runs and reports, and its result is simply discarded.

## Why it was not cleared in the same commit

`prettier --write .` would fix all 384 in one command, and that is exactly why
it is not the right move here. The list spans:

- accepted and planned **RFCs**, whose formatting is part of what reviewers read;
- **workflow files** under `.github/workflows/`, where a reformat is a change to
  CI itself;
- **JSON and YAML test fixtures**, where a reformat can change a byte-level
  fixture and, in the worst case, a preimage;
- checked-in **skill and agent files** that belong to other tooling.

A 384-file reformat is a reviewable change with its own risk, not a lint fix, and
it would land on top of unrelated work in flight. The tree's standing pattern for
a backlog is to **baseline** it — the two RFC lints in this same file are
baselined, so an existing backlog does not block the gate and anything new does.

## What was changed

The step still does not fail the job, and it now writes `prettier: clean` or
`prettier: FAILED (see the step log)` into the job summary, so the state is
visible to a reader instead of being discarded.

The `black` and `flake8` steps in the same job were **left alone**. Their
backlogs are unmeasured, and giving them the same summary-reporting shape would
report an outcome neither has produced — the defect in a new costume.

## Scope

1. Decide how the 384 files are cleared: a baseline file listing them, or a
   deliberate reformat reviewed on its own. A baseline is the smaller change and
   matches the RFC lints.
2. Once the backlog is baselined or cleared, drop the swallow so a **new**
   unformatted file fails CI.
3. Measure `black --check .` and `flake8 .` the same way, and decide their
   shape from the numbers.

## Acceptance criteria

- A newly added file that is not prettier-clean fails CI.
- The 384 existing files do not fail CI, by baseline or by having been
  reformatted deliberately.
- `black` and `flake8` have measured backlogs written down, and their steps are
  decided from those numbers rather than from symmetry.
