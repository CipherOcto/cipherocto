#!/usr/bin/env python3
"""Lint repository paths named inside mission files.

A mission is an **instruction to an implementer**. When it names a path — the
mission that carries the next slice, the file that holds the code, the RFC that
specifies it — it is making a claim the reader can check: that path is there, and
it is what the prose says it is.

Missions are also the documents that move. A mission is promoted out of
`missions/deferred/`, an RFC moves out of `rfcs/draft/`, and every path that
named them goes stale in the same instant. The stale path is the dangerous kind
of defect: nothing fails, the text reads fine, and the implementer follows the
path to a file that is not there — or, worse, to a *different* file.

This gate exists because that exact defect shipped once already: RFC-0858's
mission `0858b` was promoted from `missions/deferred/` to `missions/open/` on
2026-11-26, and the archived mission `0858-orr-onion-relay-routing` kept naming
the old path for a further commit. No other gate covered it: the path gate
(`lint-doc-paths.py`) scans the **description surfaces** — `docs/architecture/`
and `docs/07-developers/` — and, by design, does not scan the missions.

Scope:

    missions/**/*.md

A line that talks about a file's history is not making a claim that the file
exists now, so the history markers are looked for in a small window around the
reference.

Review artifacts are excluded: `docs/reviews/` is gitignored, so a clean
checkout does not have them and a path to one is a path to a local file.

Usage:
    lint-mission-paths.py [--write-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# A repository-relative path in backticks, naming a place a mission points at.
PATH = re.compile(
    r"`((?:missions|rfcs|docs|crates|scripts)/[A-Za-z0-9_./-]+)`",
)

# A line that talks about a path's history is not making a claim that the path
# exists now.
HISTORY = re.compile(
    r"(removed|deleted|no longer|was deleted|were deleted|renamed|git show"
    r"|formerly|previously|before v|since v[0-9]|superseded|does not exist|do not exist"
    r"|never existed|never created|was not created|no longer exists"
    r"|named .* did not)",
    re.IGNORECASE,
)

# Paths that are local to a review, not to the repository.
EXCLUDED_PREFIXES = ("docs/reviews/",)


def documents() -> list[Path]:
    return sorted((ROOT / "missions").rglob("*.md"))


def scan(path: Path) -> list[tuple[int, str]]:
    findings: list[tuple[int, str]] = []
    rel = str(path.relative_to(ROOT))
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    except OSError:
        return findings
    for i, line in enumerate(lines, 1):
        # A historical reference may say "was deleted" on the *next* line, so
        # the history markers are looked for in a small window around the
        # reference, not in the line alone.
        window = " ".join(lines[i - 1 : i + 2])
        if HISTORY.search(window):
            continue
        for m in PATH.finditer(line):
            target = m.group(1)
            if target.startswith(EXCLUDED_PREFIXES):
                continue
            if not (ROOT / target).exists():
                findings.append((i, f"{rel}:{i}\t{target}"))
    return findings


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-baseline", action="store_true")
    args = ap.parse_args()

    findings: list[str] = []
    for doc in documents():
        findings.extend(f for _, f in scan(doc))

    baseline_path = ROOT / "scripts" / "lint-mission-paths-baseline.txt"
    baseline = set()
    if baseline_path.exists():
        baseline = {
            line.strip()
            for line in baseline_path.read_text(encoding="utf-8").split("\n")
            if line.strip() and not line.startswith("#")
        }

    finding_set = set(findings)
    new = sorted(finding_set - baseline)
    stale = sorted(baseline - finding_set)

    print(f"mission files scanned: {len(documents())}")
    print(f"dead path(s) named in a mission: {len(finding_set)}")
    print(f"baselined: {len(finding_set) - len(new)} of {len(finding_set)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if args.write_baseline:
        baseline_path.write_text(
            "# Baseline of dead repository paths named inside mission files.\n"
            "# One entry per finding: <file>:<line>\t<path that does not exist>.\n"
            + "\n".join(sorted(finding_set))
            + ("\n" if finding_set else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(finding_set)} finding(s)")
        return 0

    if new:
        print("\nNEW dead path(s) in a mission — not in baseline:\n")
        for k in new:
            print(f"  {k}")
        print(
            "\nA mission names a path as an instruction. Follow the path yourself:\n"
            "if it is not there, fix the path, or drop the reference.\n"
        )
        return 1

    if stale:
        print("  -> stale baseline entries; shrink with --write-baseline")

    print("\nno new dead paths in missions.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
