# Version-row copy gate — witness fixtures

These are FIXTURES, not RFCs. Nothing in this directory is published and
nothing in it binds an implementer. The tree's RFC lints do not scan a corpus
here — but several lints scan the WHOLE tree for markdown, so these files ARE
read by `scripts/lint-markdown-tables.py`,
`scripts/lint-markdown-links.py` and
`scripts/lint-version-record-consistency.py`. They produce no finding there,
and a fixture added later must not.

They exist because of a claim the fix record
`docs/05-process/fix-records/2026-12-11-0985-identity-wire-form.yaml` makes
about this gate: that its FAILURE was witnessed, and that it PASSES on the
shape the batch corrected its rows to. A witness that lives in a scratch
directory cannot be re-read by the next reader, so it is committed here, and
the Lint workflow runs it on every push.

The two corpora are one file each, and each carries the same table with a
different newest row:

- `shipped/` — the newest row QUOTES the row it corrected ("the v0.1.0 row
  states that the window is thirty days"). This is the shape the DID wire
  form batch shipped, and the gate MUST fail on it.
- `corrected/` — the newest row STATES what changed and quotes no other row.
  This is the shape the batch corrected that row to, and the gate MUST pass
  on it.

Each corpus carries an EMPTY `baseline.txt`, so a finding in it is a NEW
finding and the gate fails on it rather than absorbing it into a baseline.

## Running them

```bash
# MUST exit 1 and name the fixture file.
python3 scripts/lint-version-row-copies.py \
  --root scripts/lint-version-row-copies-fixtures/shipped

# MUST exit 0 and name no file.
python3 scripts/lint-version-row-copies.py \
  --root scripts/lint-version-row-copies-fixtures/corrected
```

The Lint workflow's step "Witness the version-row copy gate on its fixtures"
runs exactly these two commands and fails the build if either exits the other
way. A gate that has never been seen to fail is not known to fail, and a
fixture that is committed but never run is a claim.
