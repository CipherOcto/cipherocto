#!/usr/bin/env python3
"""Version-history order lint — a document's own record of what it is.

Per RFC-0858 round 82 (2026-11-25), the ORR adversarial-review loop found that
**its own amendments** to three neighbouring RFCs had broken their Version
History tables. RFC-0850 read `1.0.0 … 1.5.0, 1.7.0, 1.6.0`; RFC-0853 read
`1.0.0 … 1.4.0, 1.6.0, 1.5.0`; RFC-0856 read `1.0.0 … 1.3.0, 1.5.0, 1.4.0`. Each
amendment inserted its new row one position too early, so in each table **the
row a reader reaches last is not the newest revision**.

Nothing in the tree could see this. `scripts/lint_status_vh_sync.sh` compares a
document's `## Status` version with the **highest** Version History row
(`sort -V | tail -1`), which is the right comparison for a monotonic table and
the wrong one for a broken one — a table whose rows run `1.5.0, 1.7.0, 1.6.0` has
its highest row in the middle, so the linter reads a correct document as
in-sync. `scripts/lint-orr-review-record.py` checks RFC-0858 and its mission,
and nothing else.

This lint makes the check mechanical.

**The rule is monotonicity, not ascending order.** This corpus uses both
conventions: most RFCs write their history newest-first, and a large minority
write it oldest-first. A history is a sequence read in one direction, and the
defect is a table that **changes direction** — one whose rows run up and then
down, so no reader can tell which end holds the current revision.

The check is therefore: the version column must be non-decreasing throughout
**or** non-increasing throughout. Everything else is reported.

**The baseline is keyed on (path, row signature), not on path.** A path-only
baseline would make a *new* disorder in an already-known file invisible — the
same defect `scripts/lint-rfc-type-refs.py` documents at length. Keying on the
row signature means a table that is fixed and then broken again reads as a new
finding.

Because the pre-existing corpus contains several such tables, findings are
baselined and the default run fails only on new ones.

**Second check: a history row stranded in another table.** RFC-0977's rows for
v0.14 through v0.17 had been appended to Appendix B's comparison table instead of
§Version History, so the history ended at v0.13, the rows ran `0.14, 0.15, 0.17,
0.16`, and this lint reported the document clean — the disorder it exists to
catch, in rows it never read. The table bound below is load-bearing (see
`history_table`) and is **not** widened; a stranded row is found by reading the
rest of the document and asking which rows belong to the history.

A row is reported as stranded when it is outside the history table's span, its
first cell is a version, its second cell is an ISO date, its version is
**greater than every version the document's own history records**, and at least
one of two witnesses says the first cell is a version rather than an ordinal:

- **the containing table is version-keyed** — the header row's first cell is
  itself a version, as Appendix B's `| v0.2 | v0.3 | why |` is; or
- **the version continues the document's own numbering** — its leading
  component equals the leading component of the history's highest version, so
  `0.14` continues a history ending at `0.13`, while a review-round table's `1`,
  `2`, `3` does not.

The two witnesses are a union: each alone reports nothing on the corpus as it
stands, so their union does too, and each alone catches the four stranded rows
in RFC-0977's pre-fix state. The witnesses exist because a bare small integer in
a first column is ambiguous — `| 1 | 2026-11-29 |` is a review round, not a
revision. A document whose stranded row both sits under a non-version header
and crosses a major version boundary (`0.9` to `1.0`) is not reported; that is
the price of zero false positives and it is stated rather than hidden.

The stranded check keeps its own baseline, keyed on (path, version signature)
like the order baseline, so a row that is fixed and stranded again reads as new.

Run: python3 scripts/lint-version-history-order.py [--strict] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RFC_ROOT = ROOT / "rfcs"
BASELINE_PATH = Path(__file__).resolve().parent / "lint-version-history-order-baseline.txt"
STRANDED_BASELINE_PATH = (
    Path(__file__).resolve().parent / "lint-version-history-order-stranded-baseline.txt"
)

# The Version History heading is written in four shapes across this corpus:
# bare, numbered (`## 6. Version History`), and each of those with a leading
# section sign — the sign may lead or follow the number. `lint_no_vh_accepted.sh`
# and `lint_status_vh_sync.sh` are both taught all four; this linter is taught
# the same four, so a document this lint skips is a document it says so about.
VH_HEADING = re.compile(
    r"^##+\s*(?:§)?(?:\d+(?:\.\d+)*\.?\s*)?(?:§)?(?:Version History|Changelog)\s*$",
    re.M,
)

# A Version History table row whose first cell is a version.
#
# The version may be written with or without a leading `v`, may have one, two or
# three components, and may be padded to align the column — so the cell
# boundary is what ends the token, not the whitespace.
ROW = re.compile(r"^\|\s*v?(\d+(?:\.\d+)*)\s*\|")

# The stranded-row check below reads tables the history bound deliberately does
# not, so it needs its own vocabulary for the parts of a table.
ISO_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
BLOCKQUOTE = re.compile(r"^(?:>\s*)+")
# A cell boundary is an unescaped pipe: a cell may carry a literal `\|`.
CELL_SPLIT = re.compile(r"(?<!\\)\|")
SEPARATOR_CELL = re.compile(r"^:?-+:?$")


def version_key(text: str) -> tuple[int, ...]:
    """A comparable key for a version string.

    Compared as numbers, not as strings: `1.10.0` is greater than `1.9.0`
    numerically and smaller as text. Missing components are zero, which is what
    they mean in every version scheme this corpus uses.
    """
    return tuple(int(part) for part in text.split("."))


def history_table(text: str) -> tuple[list[str], int, int]:
    """The version column of a document's Version History table, in file order,
    with the 1-based line span that table occupies.

    The table is bounded: once a data row has been seen, the first line that is
    neither blank nor a pipe row ends the section. Without that bound a later
    table in the same document would be read as more history — the defect
    `lint_status_vh_sync.sh` documents at length, where RFC-0011-w's error-code
    table was read as Version History rows running to `| 91 |`.

    The span is what lets the stranded-row check below say *outside* the history
    without a second copy of this bound. It is (0, 0) when no row was read.
    """
    match = VH_HEADING.search(text)
    if not match:
        return [], 0, 0
    first = text[: match.end()].count("\n") + 1
    rows: list[str] = []
    last = 0
    for offset, line in enumerate(text[match.end():].split("\n")):
        row = ROW.match(line)
        if row:
            rows.append(row.group(1))
            last = first + offset
        elif rows and line.strip() and not line.startswith("|"):
            break
    if not rows:
        return [], 0, 0
    return rows, first, last


def history_rows(text: str) -> list[str]:
    """The version column of a document's Version History table, in file order."""
    return history_table(text)[0]


def cells_of(line: str) -> list[str]:
    """The cells of a pipe row, blockquote markers removed and cells stripped."""
    return [cell.strip() for cell in CELL_SPLIT.split(BLOCKQUOTE.sub("", line).strip())[1:-1]]


def table_header(lines: list[str], row_index: int) -> str | None:
    """The header row of the table containing line `row_index` (0-based).

    Walks up through contiguous pipe rows to the separator row and returns the
    line above it. Returns None for a table with no separator row.
    """
    for index in range(row_index - 1, -1, -1):
        line = BLOCKQUOTE.sub("", lines[index])
        if not line.startswith("|"):
            return None
        cells = cells_of(lines[index])
        if cells and all(SEPARATOR_CELL.match(cell) for cell in cells):
            return lines[index - 1] if index > 0 else None
    return None


def stranded_rows(text: str) -> list[tuple[str, int]]:
    """Version rows that belong to the history and are not in the history table.

    Returns (version, 1-based line) in file order. See the module docstring for
    the rule and for what it deliberately does not catch.
    """
    rows, first, last = history_table(text)
    if not rows:
        return []
    highest = max(version_key(row) for row in rows)
    lines = text.split("\n")
    found: list[tuple[str, int]] = []
    for index, raw in enumerate(lines):
        if first <= index + 1 <= last:
            continue
        row = ROW.match(BLOCKQUOTE.sub("", raw))
        if not row:
            continue
        cells = cells_of(raw)
        if len(cells) < 2 or not ISO_DATE.match(cells[1]):
            continue
        version = row.group(1)
        key = version_key(version)
        if key <= highest:
            continue
        header = table_header(lines, index)
        version_keyed = bool(header and ROW.match(BLOCKQUOTE.sub("", header)))
        continues = key[0] == highest[0]
        if version_keyed or continues:
            found.append((version, index + 1))
    return found


def is_monotonic(rows: list[str]) -> bool:
    """Whether the version column runs in one direction throughout."""
    if len(rows) < 2:
        return True
    keys = [version_key(row) for row in rows]
    ascending = all(a <= b for a, b in zip(keys, keys[1:]))
    descending = all(a >= b for a, b in zip(keys, keys[1:]))
    return ascending or descending


def read_baseline(path: Path) -> dict[str, str]:
    """A baseline file as {site: signature}. A missing baseline is empty."""
    entries: dict[str, str] = {}
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            site, _, signature = line.partition("\t")
            entries[site] = signature
    return entries


def write_baseline(path: Path, findings: dict[str, str]) -> None:
    path.write_text(
        "\n".join(f"{site}\t{signature}" for site, signature in sorted(findings.items()))
        + ("\n" if findings else ""),
        encoding="utf-8",
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true",
                        help="report everything and always fail")
    parser.add_argument("--write-baseline", action="store_true",
                        help="rewrite the baseline from current findings")
    parser.add_argument(
        "--root",
        help=(
            "treat this directory as the repository root, so the linter can be "
            "run against a fixture corpus. Defaults to the real root, so "
            "omitting it changes nothing."
        ),
    )
    parser.add_argument(
        "--baseline",
        help="read and write this baseline file instead of the repository's",
    )
    parser.add_argument(
        "--stranded-baseline",
        help="read and write this baseline file for the stranded-row check",
    )
    args = parser.parse_args()

    global ROOT, RFC_ROOT, BASELINE_PATH, STRANDED_BASELINE_PATH
    if args.root:
        ROOT = Path(args.root).resolve()
        RFC_ROOT = ROOT / "rfcs"
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = Path(args.root) / "baseline.txt"
    if args.stranded_baseline:
        STRANDED_BASELINE_PATH = Path(args.stranded_baseline)
    elif args.root:
        STRANDED_BASELINE_PATH = Path(args.root) / "baseline-stranded.txt"

    if not RFC_ROOT.is_dir():
        # A missing corpus is a broken gate, not a clean one.
        print(f"no rfcs/ directory at {RFC_ROOT}", file=sys.stderr)
        return 2

    findings: dict[str, list[str]] = {}
    stranded: dict[str, list[tuple[str, int]]] = {}
    scanned = 0
    with_history = 0
    for path in sorted(RFC_ROOT.rglob("*.md")):
        scanned += 1
        text = path.read_text(encoding="utf-8", errors="replace")
        if not VH_HEADING.search(text):
            continue
        with_history += 1
        rows = history_rows(text)
        if len(rows) >= 2 and not is_monotonic(rows):
            findings[str(path.relative_to(ROOT))] = rows
        found = stranded_rows(text)
        if found:
            stranded[str(path.relative_to(ROOT))] = found

    # (path, signature) pairs. A path-only baseline would make a *new* disorder
    # in an already-known file invisible: the file is already on the list, so
    # the new finding reads as baselined debt. Keying on the row signature means
    # a table that is fixed and then broken again reads as new.
    current = {site: "|".join(rows) for site, rows in findings.items()}
    # The stranded signature is the versions in file order, not the line numbers:
    # a line number moves with every unrelated edit, and a baseline that moves
    # is a baseline that reports noise.
    current_stranded = {
        site: "|".join(version for version, _ in rows) for site, rows in stranded.items()
    }

    if args.write_baseline:
        write_baseline(BASELINE_PATH, current)
        write_baseline(STRANDED_BASELINE_PATH, current_stranded)
        print(f"baseline written: {len(current)} non-monotonic Version History table(s)")
        print(f"baseline written: {len(current_stranded)} stranded history row(s)")
        return 0

    baseline = read_baseline(BASELINE_PATH)
    stranded_baseline = read_baseline(STRANDED_BASELINE_PATH)

    new_sites = sorted(site for site, sig in current.items() if baseline.get(site) != sig)
    baselined = sorted(site for site, sig in current.items() if baseline.get(site) == sig)
    stale = sorted(site for site, sig in baseline.items() if current.get(site) != sig)

    new_stranded = sorted(
        site for site, sig in current_stranded.items() if stranded_baseline.get(site) != sig
    )
    baselined_stranded = sorted(
        site for site, sig in current_stranded.items() if stranded_baseline.get(site) == sig
    )
    stale_stranded = sorted(
        site for site, sig in stranded_baseline.items() if current_stranded.get(site) != sig
    )

    print(f"scanned: {scanned} RFC file(s); {with_history} carry a Version History")
    print(f"non-monotonic Version History table(s): {len(current)}")
    print(f"baselined: {len(baselined)} of {len(current)} finding(s); "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined findings now fixed — shrink with --write-baseline")
        for site in stale:
            print(f"  {site}")

    print(f"stranded history row(s) outside a history table: {len(current_stranded)}")
    print(f"baselined: {len(baselined_stranded)} of {len(current_stranded)} finding(s); "
          f"stale baseline entries: {len(stale_stranded)}")
    if stale_stranded:
        print("baselined stranded rows now fixed — shrink with --write-baseline")
        for site in stale_stranded:
            print(f"  {site}")

    failed = False

    if new_sites:
        failed = True
        print("\nNEW non-monotonic Version History table(s):")
        for site in new_sites:
            print(f"  {site}\n      {current[site]}")
        print(
            "\nA Version History that changes direction cannot say which end holds\n"
            "the current revision: the row a reader reaches last is not the newest.\n"
            "Re-order the rows so the version column runs in one direction."
        )

    if new_stranded:
        failed = True
        print("\nNEW history row(s) stranded outside a Version History table:")
        for site in new_stranded:
            print(f"  {site}")
            for version, line in stranded[site]:
                print(f"      line {line}: v{version}")
        print(
            "\nA row that belongs to a document's history and sits in another table\n"
            "leaves the history short, and the order check above cannot see it —\n"
            "it reads the history table only. Move the row into §Version History\n"
            "with its text unchanged; the row is historical and is not edited."
        )

    if failed:
        return 1

    if args.strict and (current or current_stranded):
        return 1

    print("\nno new non-monotonic Version History tables.")
    print("no new history rows stranded outside a Version History table.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
