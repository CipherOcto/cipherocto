---
name: the-version-order-lint-cannot-see-forty-one-rfcs
description: "scripts/lint-version-history-order.py matches a Version History row with a numeric-only regex, so any RFC whose version cells are letter-prefixed (A2.3, A2.4) parses to zero rows and is skipped in silence by the len(rows) < 2 guard. Forty-one RFCs are in that blind spot, including the one whose table is actually out of order. The script's own comment claims a document it skips is a document it says so about, which is false: the file is counted as carrying a Version History and then never checked. LOW PRIORITY per the user (2026-12-05)."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0853
---

# Mission `the-version-order-lint-cannot-see-forty-one-rfcs` v1.0

## Status

Open. **Low priority — flagged by the user on 2026-12-05**, to be handled after
the RFC-0957-A2 review. Found while verifying whether RFC-0957-A2 had passed its
multi-round review: its Version History is non-monotonic and no gate reported it.

## The finding

`scripts/lint-version-history-order.py:67` recognises a version cell with:

```python
ROW = re.compile(r"^\|\s*v?(\d+(?:\.\d+)*)\s*\|")
```

The cell must be **numeric**, optionally with a leading `v`. An RFC whose
version scheme is letter-prefixed — `| A2.3 |`, `| A2.4 |` — matches nothing,
so `history_rows` returns an empty list and `:157`:

```python
rows = history_rows(text)
if len(rows) < 2 or is_monotonic(rows):
    continue
```

skips the document **in silence**. It is counted in the run's
`204 carry a Version History` figure and never compared.

**The script says the opposite of what it does.** Its comment at `:56` reads
"a document this lint skips is a document it says so about". Nothing is
reported: there is no counter for unparseable tables, and no finding.

## Measured

41 of the 204 RFCs carrying a Version History parse to fewer than two rows:

- 16 parse **zero** rows, including
  `rfcs/accepted/economics/0957-a2-revocation-authority-and-convergence.md`,
  `rfcs/accepted/economics/0955-r1-reputation-anchoring.md`,
  `rfcs/accepted/economics/0912-stoolap-for-update-row-locking.md`,
  `rfcs/accepted/process/0002-agent-manifest.md` and
  `rfcs/final/economics/0903-virtual-api-key-system.md`.
- 25 parse exactly **one** row, which cannot be non-monotonic by construction.

Both guards are green today: the order lint reports 6 findings, all baselined,
and `scripts/lint-version-record-consistency.py` reports 0 disagreements.

## Why it matters

A Version History that does not run in one direction is a record in which the
row a reader reaches last is not the newest one. RFC-0957-A2's table reads
`A2.3, A2.2, A2.4, A2.1, A2` — `A2.4`, the newest row, sits third — and no gate
in the tree can see it.

## Scope

1. Teach `ROW` the version shapes the corpus actually uses, or make an
   unparseable table a **finding** rather than a skip. A guard that cannot fail
   on a whole class of documents is not a guard.
2. Reconcile the comment at `:56` with the behaviour, either way.
3. Re-run and decide the newly visible backlog: fix, or baseline it the way the
   six current findings are.

## Acceptance criteria

- A Version History table the linter cannot parse is reported, not skipped.
- The comment at `:56` is true.
- No RFC's newest row is unreachable by reading the table top to bottom.
