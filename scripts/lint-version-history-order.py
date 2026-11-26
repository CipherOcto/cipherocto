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


def version_key(text: str) -> tuple[int, ...]:
    """A comparable key for a version string.

    Compared as numbers, not as strings: `1.10.0` is greater than `1.9.0`
    numerically and smaller as text. Missing components are zero, which is what
    they mean in every version scheme this corpus uses.
    """
    return tuple(int(part) for part in text.split("."))


def history_rows(text: str) -> list[str]:
    """The version column of a document's Version History table, in file order.

    The table is bounded: once a data row has been seen, the first line that is
    neither blank nor a pipe row ends the section. Without that bound a later
    table in the same document would be read as more history — the defect
    `lint_status_vh_sync.sh` documents at length, where RFC-0011-w's error-code
    table was read as Version History rows running to `| 91 |`.
    """
    match = VH_HEADING.search(text)
    if not match:
        return []
    rows: list[str] = []
    for line in text[match.end():].split("\n"):
        row = ROW.match(line)
        if row:
            rows.append(row.group(1))
        elif rows and line.strip() and not line.startswith("|"):
            break
    return rows


def is_monotonic(rows: list[str]) -> bool:
    """Whether the version column runs in one direction throughout."""
    if len(rows) < 2:
        return True
    keys = [version_key(row) for row in rows]
    ascending = all(a <= b for a, b in zip(keys, keys[1:]))
    descending = all(a >= b for a, b in zip(keys, keys[1:]))
    return ascending or descending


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

    global ROOT, RFC_ROOT, BASELINE_PATH
    if args.root:
        ROOT = Path(args.root).resolve()
        RFC_ROOT = ROOT / "rfcs"
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = Path(args.root) / "baseline.txt"

    if not RFC_ROOT.is_dir():
        # A missing corpus is a broken gate, not a clean one.
        print(f"no rfcs/ directory at {RFC_ROOT}", file=sys.stderr)
        return 2

    findings: dict[str, list[str]] = {}
    scanned = 0
    with_history = 0
    for path in sorted(RFC_ROOT.rglob("*.md")):
        scanned += 1
        text = path.read_text(encoding="utf-8", errors="replace")
        if not VH_HEADING.search(text):
            continue
        with_history += 1
        rows = history_rows(text)
        if len(rows) < 2 or is_monotonic(rows):
            continue
        findings[str(path.relative_to(ROOT))] = rows

    if args.write_baseline:
        BASELINE_PATH.write_text(
            "\n".join(f"{site}\t{'|'.join(rows)}" for site, rows in sorted(findings.items()))
            + ("\n" if findings else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(findings)} non-monotonic Version History table(s)")
        return 0

    baseline: dict[str, str] = {}
    if BASELINE_PATH.exists():
        for line in BASELINE_PATH.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            site, _, signature = line.partition("\t")
            baseline[site] = signature

    # (path, signature) pairs. A path-only baseline would make a *new* disorder
    # in an already-known file invisible: the file is already on the list, so
    # the new finding reads as baselined debt. Keying on the row signature means
    # a table that is fixed and then broken again reads as new.
    current = {site: "|".join(rows) for site, rows in findings.items()}
    new_sites = sorted(site for site, sig in current.items() if baseline.get(site) != sig)
    baselined = sorted(site for site, sig in current.items() if baseline.get(site) == sig)
    stale = sorted(site for site, sig in baseline.items() if current.get(site) != sig)

    print(f"scanned: {scanned} RFC file(s); {with_history} carry a Version History")
    print(f"non-monotonic Version History table(s): {len(current)}")
    print(f"baselined: {len(baselined)} of {len(current)} finding(s); "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined findings now fixed — shrink with --write-baseline")
        for site in stale:
            print(f"  {site}")

    if new_sites:
        print("\nNEW non-monotonic Version History table(s):")
        for site in new_sites:
            print(f"  {site}\n      {current[site]}")
        print(
            "\nA Version History that changes direction cannot say which end holds\n"
            "the current revision: the row a reader reaches last is not the newest.\n"
            "Re-order the rows so the version column runs in one direction."
        )
        return 1

    if args.strict and current:
        return 1

    print("\nno new non-monotonic Version History tables.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
