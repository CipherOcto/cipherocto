#!/usr/bin/env python3
"""Lint crate paths named in the description surfaces.

A document that names `crates/octo-network/src/orr/onion.rs` is making a
checkable claim: that the file is there, and that it is what the prose says
it is. When the file is not there, the reader follows the path and finds
nothing — or, worse, finds a *different* file.

Scope is deliberate: the **description surfaces** — the documents that
describe the substrate for readers and implementers.

    docs/architecture/
    docs/07-developers/

The RFCs and missions are a different matter: their review narratives name
files and revisions **as history**, and a file that was deleted is a
historical fact, not a defect. The ORR's own documents are included because
they name paths as instructions, not as history.

Usage:
    lint-doc-paths.py [--write-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# A crate path in backticks: crates/<path>[/<file>].
PATH = re.compile(r"`(crates/[A-Za-z0-9_./-]+)`")

# A line that talks about a file's history is not making a claim that the
# file exists now.
HISTORY = re.compile(
    r"(removed|deleted|no longer|was deleted|renamed|git show|formerly|previously"
    r"|before v|since v[0-9])",
    re.IGNORECASE,
)

SCOPES = ("docs/architecture", "docs/07-developers")


def documents() -> list[Path]:
    out: list[Path] = []
    for scope in SCOPES:
        out.extend(sorted((ROOT / scope).rglob("*.md")))
    return out


def scan(path: Path) -> list[tuple[int, str]]:
    findings: list[tuple[int, str]] = []
    rel = str(path.relative_to(ROOT))
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    except OSError:
        return findings
    for i, line in enumerate(lines, 1):
        # A historical reference may say "were deleted" on the *next* line, so
        # the history markers are looked for in a small window around the
        # reference, not in the line alone.
        window = " ".join(lines[i - 1 : i + 2])
        if HISTORY.search(window):
            continue
        for m in PATH.finditer(line):
            target = m.group(1)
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

    baseline_path = ROOT / "scripts" / "lint-doc-paths-baseline.txt"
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

    print(f"documents scanned: {len(documents())}")
    print(f"dead crate path(s): {len(finding_set)}")
    print(f"baselined: {len(finding_set) - len(new)} of {len(finding_set)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if args.write_baseline:
        baseline_path.write_text(
            "# Baseline of dead crate paths named in the description surfaces.\n"
            "# One entry per finding: <file>:<line>\t<path that does not exist>.\n"
            + "\n".join(sorted(finding_set))
            + ("\n" if finding_set else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(finding_set)} finding(s)")
        return 0

    if new:
        print("\nNEW dead crate path(s) — not in baseline:\n")
        for k in new:
            print(f"  {k}")
        print(
            "\nA document that names a crate path makes a claim the reader can\n"
            "check. Fix the path, or drop the reference.\n"
        )
        return 1

    if stale:
        print("  -> stale baseline entries; shrink with --write-baseline")

    print("\nno new dead crate paths.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
