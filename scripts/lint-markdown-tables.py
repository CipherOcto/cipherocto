#!/usr/bin/env python3
r"""Markdown table integrity lint — the table that does not render as a table.

Per RFC-0858 round 83 (2026-11-25), the ORR adversarial-review loop found that
**its own round-75 amendment** had destroyed a table in the network architecture
document. Six of the ten rows of that document's Module Summary table begin with
the literal text `\g<1>` instead of a pipe:

    | Module      | RFC  | Version | Files | Purpose                          |
    | ----------- | ---- | ------- | ----- | -------------------------------- |
    \g<1>v1.6.0  | 41    | Core transport: envelopes, fragmentation, adapters, gateway  |
    | **DGP**     | 0852 | v1.0.0  | 12    | Deterministic gossip: ...        |

A markdown table ends at the first line that does not start with a pipe, so the
table renders **empty** and the ten modules appear as ten paragraphs of garbage.
The rows are also short two cells, which shifts every later column.

Nothing caught it for eight rounds, for two reasons. Round 76's table-integrity
check was a **one-off script over a hand-written file list**, so a file that was
not on the list was never examined. And a **cell-count** check cannot see this
class at all: the corrupted rows do not start with `|`, so they are not rows of
the table, and the table they interrupt is terminated by them rather than
containing them.

This lint checks both:

  1. **a line that interrupts a table** — a non-blank line between two table
     rows, which silently ends the table and turns the rest of the rows into
     paragraphs; and
  2. **a row whose cell count differs from its header's**, which shifts every
     column to its right.

Run: python3 scripts/lint-markdown-tables.py [--strict] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "lint-markdown-tables-baseline.txt"

# A table separator row: pipes, dashes, colons and spaces only.
SEPARATOR = re.compile(r"^\|[\s:\-|]+\|?\s*$")
# A row that is not a table row at all.
BLANK = re.compile(r"^\s*$")


def unescaped_pipes(line: str) -> int:
    """Count the cell boundaries of a table row.

    A pipe inside a cell is written `\\|`, and is not a boundary. Counting every
    pipe would report a row whose prose contains an escaped pipe as having an
    extra cell — which is the mistake this lint exists to catch, committed
    against itself.
    """
    return len(re.findall(r"(?<!\\)\|", line))


def find_defects(lines: list[str]) -> list[tuple[int, str]]:
    """Return (line number, description) for every table defect in a document."""
    defects: list[tuple[int, str]] = []
    index = 0
    count = len(lines)
    while index < count:
        line = lines[index]
        if not line.startswith("|") or SEPARATOR.match(line):
            index += 1
            continue

        header_cells = unescaped_pipes(line)
        row = index + 1
        while row < count and lines[row].startswith("|"):
            if not SEPARATOR.match(lines[row]) and unescaped_pipes(lines[row]) != header_cells:
                defects.append((
                    row + 1,
                    f"row has {unescaped_pipes(lines[row])} cell(s), the table has {header_cells}",
                ))
            row += 1

        # The line that ended the table. If it is not blank and the line after it
        # starts a pipe row, then this line *interrupted* a table: the rows below
        # it are not in the table at all.
        if row < count:
            nxt = lines[row]
            if not BLANK.match(nxt) and not nxt.startswith("#") and row + 1 < count \
                    and lines[row + 1].startswith("|"):
                defects.append((
                    row + 1,
                    "line interrupts a table: it does not start with a pipe, so the rows "
                    "below it are paragraphs and not table rows",
                ))
        index = row
    return defects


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
    args = parser.parse_args()

    global ROOT, BASELINE_PATH
    if args.root:
        ROOT = Path(args.root).resolve()
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = Path(args.root) / "baseline.txt"

    if not ROOT.is_dir():
        print(f"no repository root at {ROOT}", file=sys.stderr)
        return 2

    findings: dict[str, list[str]] = {}
    scanned = 0
    for path in sorted(ROOT.rglob("*.md")):
        relative = path.relative_to(ROOT)
        parts = relative.parts
        # The review scratchpads are ephemeral and gitignored; the agent
        # worktrees under .claude/ are separate checkouts of the repository, not
        # this one. Neither is this repository's document.
        if parts[0] == "docs" and len(parts) > 1 and parts[1] == "reviews":
            continue
        if parts[0] == ".claude" or parts[0] == "target" or parts[0] == "memory":
            continue
        if "node_modules" in parts:
            continue
        scanned += 1
        try:
            lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
        except OSError:
            continue
        defects = find_defects(lines)
        if defects:
            findings[str(relative)] = [f"{line}: {why}" for line, why in defects]

    if args.write_baseline:
        BASELINE_PATH.write_text(
            "\n".join(
                f"{site}\t{detail}"
                for site, details in sorted(findings.items())
                for detail in details
            ) + ("\n" if findings else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {sum(len(v) for v in findings.values())} table defect(s) "
              f"across {len(findings)} file(s)")
        return 0

    baseline: set[tuple[str, str]] = set()
    if BASELINE_PATH.exists():
        for line in BASELINE_PATH.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            site, _, detail = line.partition("\t")
            baseline.add((site, detail))

    current = {
        (site, detail)
        for site, details in findings.items()
        for detail in details
    }
    new_findings = sorted(current - baseline)
    stale = sorted(baseline - current)

    print(f"scanned: {scanned} markdown file(s)")
    print(f"table defect(s): {len(current)}")
    print(f"baselined: {len(current & baseline)} of {len(current)} finding(s); "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined findings now fixed — shrink with --write-baseline")

    if new_findings:
        print("\nNEW table defect(s):")
        for site, detail in new_findings:
            print(f"  {site}\n      {detail}")
        print(
            "\nA row that does not start with a pipe is not a table row: it ends the\n"
            "table, and the rows below it render as paragraphs. A row whose cell\n"
            "count differs from its header's shifts every column to its right."
        )
        return 1

    if args.strict and current:
        return 1

    print("\nno new table defects.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
