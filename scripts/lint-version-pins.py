#!/usr/bin/env python3
"""Lint RFC revision pins in descriptive documents.

A pin is a *record*: a place that says which revision of an RFC a document
describes. Two forms are records, and both are mechanical:

  1. a Mermaid node that pairs an RFC with a revision —
     ``ORR[ORR<br/>RFC-0858<br/>v1.74.0]``
  2. a table row whose header names an ``RFC`` column and a ``Version``
     column — ``| **ORR** | 0858 | v1.74.0 | 7 | ... |``

Prose that mentions a revision (``closed in RFC-0858 §9 (v1.4.5)``) is
**history**, not a pin, and is deliberately out of scope: the loop's own
review narratives are made of such references and are correct as history.

The rot this linter exists to stop: RFC-0858 is amended by the loop's own
rounds, so a pin naming its revision goes stale within a round, and a
stale pin is a claim the reader cannot audit — the document says "ORR
v1.74.0" and the RFC is at v1.79.0.

Usage:
    lint-version-pins.py [--write-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# ``RFC-0858`` followed by ``<br/>`` and a revision.
DIAGRAM_PIN = re.compile(r"RFC-(\d{4})\s*<br\s*/?>\s*v(\d+\.\d+\.\d+)")

# A table cell holding an RFC number.
RFC_CELL = re.compile(r"^(?:RFC-?)?(\d{4})$", re.IGNORECASE)
# A table cell holding a revision.
VER_CELL = re.compile(r"^v(\d+\.\d+\.\d+)$", re.IGNORECASE)

# A section header of the form ``**RFC:** 0858 | **Version:** v1.79.0 | **Files:** 7``.
HEADER_PIN = re.compile(
    r"\*\*RFC:?\*\*\s*:?\s*(\d{4}).{0,40}?\*\*Version:?\*\*\s*:?\s*v(\d+\.\d+\.\d+)"
)

SKIP_DIRS = {
    ".git",
    "target",
    "node_modules",
    "reviews",  # docs/reviews — ephemeral scratchpads, never a record
    ".claude",
}


def current_versions() -> dict[str, str]:
    """Map RFC number -> the revision its frontmatter declares."""
    out: dict[str, str] = {}
    rfc_root = ROOT / "rfcs"
    for path in sorted(rfc_root.rglob("*.md")):
        m = re.match(r"^(\d{4})[-.]", path.name)
        if not m:
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        if not text.startswith("---"):
            continue
        end = text.find("\n---", 3)
        if end == -1:
            continue
        head = text[:end]
        vm = re.search(r"^version:\s*(\S+)\s*$", head, re.M)
        if vm:
            out[m.group(1)] = vm.group(1).strip('"')
    return out


def tracked_documents() -> list[Path]:
    out: list[Path] = []
    for base in ("docs", "missions"):
        for path in sorted((ROOT / base).rglob("*.md")):
            if any(part in SKIP_DIRS for part in path.parts):
                continue
            out.append(path)
    return out


def scan(path: Path, versions: dict[str, str]) -> list[tuple[int, str, str, str]]:
    """Return (line, rfc, pinned, current) for every stale pin."""
    findings: list[tuple[int, str, str, str]] = []
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    except OSError:
        return findings

    rel = str(path.relative_to(ROOT))

    # Form 1: the diagram pin.
    for i, line in enumerate(lines, 1):
        for m in DIAGRAM_PIN.finditer(line):
            rfc, pinned = m.group(1), m.group(2)
            current = versions.get(rfc)
            if current and current != pinned:
                findings.append((i, rel, f"RFC-{rfc} v{pinned}", f"v{current}"))

    # Form 2: the section header record.
    for i, line in enumerate(lines, 1):
        m = HEADER_PIN.search(line)
        if m:
            rfc, pinned = m.group(1), m.group(2)
            current = versions.get(rfc)
            if current and current != pinned:
                findings.append((i, rel, f"RFC-{rfc} v{pinned}", f"v{current}"))

    # Form 3: the table row. Find header rows, then check the rows beneath.
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("|") and i + 1 < len(lines) and re.match(
            r"^\|[\s:\-|]+\|$", lines[i + 1]
        ):
            header = [c.strip() for c in line.strip().strip("|").split("|")]
            rfc_col = ver_col = None
            for idx, cell in enumerate(header):
                if rfc_col is None and re.match(r"^rfc$", cell, re.IGNORECASE):
                    rfc_col = idx
                elif ver_col is None and re.match(r"^version$", cell, re.IGNORECASE):
                    ver_col = idx
            if rfc_col is not None and ver_col is not None:
                j = i + 2
                while j < len(lines) and lines[j].startswith("|"):
                    cells = [c.strip() for c in lines[j].strip().strip("|").split("|")]
                    if rfc_col < len(cells) and ver_col < len(cells):
                        rm = RFC_CELL.match(cells[rfc_col])
                        vm = VER_CELL.match(cells[ver_col])
                        if rm and vm:
                            rfc, pinned = rm.group(1), vm.group(1)
                            current = versions.get(rfc)
                            if current and current != pinned:
                                findings.append(
                                    (j + 1, rel, f"RFC-{rfc} v{pinned}", f"v{current}")
                                )
                    j += 1
                i = j
                continue
        i += 1
    return findings


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-baseline", action="store_true")
    args = ap.parse_args()

    versions = current_versions()
    findings: list[tuple[int, str, str, str]] = []
    for doc in tracked_documents():
        findings.extend(scan(doc, versions))

    baseline_path = ROOT / "scripts" / "lint-version-pins-baseline.txt"
    baseline = set()
    if baseline_path.exists():
        baseline = {
            line.strip()
            for line in baseline_path.read_text(encoding="utf-8").split("\n")
            if line.strip() and not line.startswith("#")
        }

    key = lambda f: f"{f[1]}:{f[0]}\t{f[2]}\t{f[3]}"  # noqa: E731
    finding_keys = {key(f) for f in findings}

    if args.write_baseline:
        baseline_path.write_text(
            "# Baseline of stale RFC revision pins. One entry per finding: "
            "<file>:<line>\t<what the document says>\t<what the RFC actually is>.\n"
            "# A stale pin is a record that no longer matches the RFC it names.\n"
            + "\n".join(sorted(finding_keys))
            + ("\n" if finding_keys else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(finding_keys)} stale pin(s)")
        return 0

    new = sorted(finding_keys - baseline)
    stale = sorted(baseline - finding_keys)

    print(f"documents scanned: {len(tracked_documents())}")
    print(f"RFCs indexed: {len(versions)}")
    print(f"stale pin(s): {len(finding_keys)}")
    print(f"baselined: {len(finding_keys) - len(new)} of {len(finding_keys)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if new:
        print("\nNEW stale pin(s) — not in baseline:\n")
        for k in new:
            print(f"  {k}")
        print(
            "\nA pin names the revision a document describes. A stale pin is a\n"
            "claim the reader cannot audit: the document says one revision and\n"
            "the RFC is at another. Update the pin, or drop the pin.\n"
        )
        return 1

    if stale:
        print("  -> stale baseline entries; shrink with --write-baseline")

    print("\nno new stale pins.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
