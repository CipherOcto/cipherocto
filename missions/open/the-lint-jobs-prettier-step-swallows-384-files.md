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

The `black` and `flake8` steps in the same job were **left alone at the time**.
Their backlogs were unmeasured, and giving them the same summary-reporting shape
would have reported an outcome neither had produced — the defect in a new
costume. Both are now measured, and both now report; see the re-measurement
below.

## Scope

1. Decide how the 384 files are cleared: a baseline file listing them, or a
   deliberate reformat reviewed on its own. A baseline is the smaller change and
   matches the RFC lints.
2. Once the backlog is baselined or cleared, drop the swallow so a **new**
   unformatted file fails CI.
3. Measure `black --check .` and `flake8 .` the same way, and decide their
   shape from the numbers.

## The Python steps, measured (2026-12-05, same run)

Item 3 is answered as a measurement, and the numbers are larger than the
prettier one:

| Step     | Result                                              |
| -------- | --------------------------------------------------- |
| `black`  | **52 files would be reformatted**, 8 left unchanged |
| `flake8` | **1577 findings**                                   |

**And `black`'s own result is not trustworthy on this runner.** It printed, before
checking anything:

```
Warning: Python 3.11 cannot parse code formatted for Python 3.15. To fix this:
run Black with Python 3.15, set --target-version to py311, or use --fast to
skip the safety check. Black's safety check verifies equivalence by parsing the
AST, which fails when the running Python is older than the target version.
```

So the step runs a formatter whose equivalence check cannot run, on a Python
older than the version the code is formatted for. The 52 files are what it
reports, and whether they are what a correctly-configured `black` would report
is unknown.

### Resolved: the target is `py312`

The open question above is answered, and the answer is the floor the package
already declares. `pyproject.toml` and `python/pyproject.toml` both say
`requires-python = ">=3.12"`; nothing in the tree's own Python needs anything
newer. Without `target-version`, black infers a **range** from
`requires-python` — every version from 3.12 up to the newest it supports — so
its safety check needs an interpreter that can parse the newest of them, which
is why 3.11 could not run it.

So the root `pyproject.toml` now carries:

```
[tool.black]
target-version = ["py312"]
line-length = 88
```

and the Lint job, `ci.yml` and `rust.yml` run Python 3.12 instead of 3.11.

**This does not make the 52 an authoritative number.** Pinning the target can
change what black would emit, so the count has to be re-measured on a runner
where the safety check actually runs. Until that re-measurement lands, 52 is
what an unverified formatter reported.

### Re-measured under the pin (2026-12-06, run 47595262008)

**52 files would be reformatted, 8 files would be left unchanged** — the same
count, and this time the check ran. The log carries no
`cannot parse code formatted for` warning and no safety-check complaint, on
Python 3.12.16. Both runs used black 26.10.1, so the interpreter and the pin
are the only variables that changed, and neither moved the number.

`flake8` is unchanged at **1577 findings**, with an identical per-code
distribution (E501 887, E231 281, F405 94, E127 94, F541 52, E302 32, F401 27,
E701 27, W292 18, E402 14, E203 10, F841 9) — expected, since no flake8
configuration was touched.

`prettier` is unchanged at **384 files**.

Both Python steps now write their outcome into the job summary, which is the
shape they were earlier denied: a step that reports an outcome it has never
produced is the defect in a new costume, and both have now produced one.

## Acceptance criteria

- A newly added file that is not prettier-clean fails CI.
- The 384 existing files do not fail CI, by baseline or by having been
  reformatted deliberately.
- `black` and `flake8` have measured backlogs written down, and their steps are
  decided from those numbers rather than from symmetry. **Measured: 52 files and
  1577 findings,** re-measured under `target-version = py312` on Python 3.12
  with the safety check running. Both steps now report their outcome into the
  job summary; neither gates.
