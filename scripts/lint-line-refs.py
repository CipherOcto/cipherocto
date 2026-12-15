#!/usr/bin/env python3
"""Lint `path:line` citations in tracked markdown.

A citation like `scripts/fix-protocol.py:231` makes three claims a reader can
check: the file exists, the line is inside it, and the line is not blank. When
any of the three is false the reader follows the citation to nothing, and the
sentence around it reads as though it had evidence.

This class drifted twice in one correction batch: a rewrite of a code snippet
changed the line count of the cited file, and a `path:line` reference in a
sibling document kept pointing at what was now a blank line or past the end of
the file. No existing lint checked line numbers — the path gates check that a
path exists, not that the line it names does.

Scope:

    every tracked *.md file except the committed fixture corpora under
    scripts/lint-line-refs-fixtures/, whose deliberately broken citations must
    not be read as corpus findings

A citation is `path:line` or `path:start-end` where the path starts with
`rfcs/`, `docs/`, `missions/`, `scripts/` or `crates/` and ends with a short
source or document extension. A range must not be reversed and checks both endpoints for range and
blankness. The path is resolved against the repository, not against whatever
happens to exist on this machine: in a git checkout a path is alive when git
tracks it, and a gitignored local file cannot satisfy a citation that a clean
checkout cannot. A fixture corpus outside git falls back to the filesystem.

The lint is BASELINED on (citation, site) pairs, like the anchor linter. The
pre-existing corpus carries a backlog of citations to files that were moved
(docs/research/ describes an unrelated project), so the default run fails only
on NEW breakage; `--strict` prints every unresolved citation and fails when any
remains, and `--write-baseline` rewrites the baseline after a deliberate sweep.

Usage:
    lint-line-refs.py [--strict] [--write-baseline] [--root DIR] [--baseline FILE]
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "lint-line-refs-baseline.txt"

CITATION = re.compile(
    r"(?<![\w/])((?:rfcs|docs|missions|scripts|crates)/[\w./-]+\.[A-Za-z0-9]{1,8})"
    r":(\d+)(?:-(\d+))?(?!\d)"
)

# Committed fixture corpora live inside this repository so the next reader can
# open them, and they carry deliberately broken citations. The corpus scans the
# repository and must not read its own witnesses as findings.
EXCLUDED_PREFIXES = ("scripts/lint-line-refs-fixtures/",)


def tracked_paths(root: Path) -> set[str] | None:
    """Paths git tracks relative to `root`, or None when root is not a checkout root.

    A fixture corpus committed inside this repository is not its own checkout:
    `git -C <fixture>` would answer with paths relative to the real repository
    root, which resolve to nothing under the fixture. So the top level is
    compared with `root`, and a mismatch means "not a checkout" rather than a
    wrong listing.
    """
    try:
        top = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        if Path(top).resolve() != root.resolve():
            return None
        listing = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    except Exception:
        return None
    return {entry for entry in listing.split("\0") if entry}


def markdown_files(root: Path, tracked: set[str] | None) -> list[Path]:
    """Markdown files to scan: tracked files in a checkout, a walk in a fixture."""
    if tracked is not None:
        return sorted(
            root / name
            for name in tracked
            if name.endswith(".md") and not name.startswith(EXCLUDED_PREFIXES)
        )
    return sorted(
        path
        for path in root.rglob("*.md")
        if not str(path.relative_to(root)).startswith(EXCLUDED_PREFIXES)
    )


def check_citation(
    root: Path,
    cited_path: str,
    start: int,
    end: int | None,
    tracked: set[str] | None,
) -> str | None:
    """Why this citation does not resolve, or None when it does."""
    if tracked is not None and cited_path not in tracked:
        return "the cited file does not exist in the repository"
    target = root / cited_path
    if tracked is None and not target.is_file():
        return "the cited file does not exist"
    try:
        lines = target.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError as exc:
        return f"the cited file cannot be read ({exc})"
    if end is not None and end < start:
        return f"range {start}-{end} is reversed"
    endpoints = [start] if end is None else [start, end]
    for line in endpoints:
        if line < 1 or line > len(lines):
            return f"line {line} is outside the file's {len(lines)} line(s)"
    for line in endpoints:
        if not lines[line - 1].strip():
            return f"line {line} is blank"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--strict", action="store_true", help="report every unresolved citation")
    parser.add_argument("--write-baseline", action="store_true", help="rewrite the baseline")
    parser.add_argument("--root", help="treat this directory as the repository root")
    parser.add_argument("--baseline", help="read and write this baseline instead of the repository's")
    args = parser.parse_args()

    root = Path(args.root).resolve() if args.root else ROOT
    baseline_path = Path(args.baseline) if args.baseline else (
        root / "scripts" / "lint-line-refs-baseline.txt" if args.root else BASELINE_PATH
    )

    tracked = tracked_paths(root)
    files = markdown_files(root, tracked)
    if not files:
        print(f"no markdown files found under {root}", file=sys.stderr)
        return 2

    findings: dict[tuple[str, str], str] = {}
    for path in files:
        try:
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            continue
        site_path = str(path.relative_to(root))
        for lineno, line in enumerate(lines, 1):
            for match in CITATION.finditer(line):
                cited_path = match.group(1)
                cited_start = int(match.group(2))
                cited_end = int(match.group(3)) if match.group(3) else None
                reason = check_citation(root, cited_path, cited_start, cited_end, tracked)
                if reason is None:
                    continue
                citation = (
                    f"{cited_path}:{cited_start}"
                    if cited_end is None
                    else f"{cited_path}:{cited_start}-{cited_end}"
                )
                findings[(citation, f"{site_path}:{lineno}")] = reason

    baseline: set[tuple[str, str]] = set()
    if baseline_path.exists():
        for line in baseline_path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            citation, _, site = line.partition("\t")
            if site:
                baseline.add((citation, site))

    if args.write_baseline:
        baseline_path.write_text(
            "# Baseline of unresolved path:line citations in tracked markdown.\n"
            "# One entry per finding: <cited path:line>\t<source file:line>.\n"
            + "\n".join(f"{c}\t{s}" for c, s in sorted(findings))
            + ("\n" if findings else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(findings)} unresolved citation(s)")
        return 0

    new = sorted(key for key in findings if key not in baseline)
    stale = sorted(key for key in baseline if key not in findings)

    print(f"markdown files scanned: {len(files)}")
    print(f"unresolved path:line citation(s): {len(findings)}")
    print(f"baselined: {len(findings) - len(new)} of {len(findings)} finding(s); "
          f"stale baseline entries: {len(stale)}")

    if new:
        print("\nNEW unresolved path:line citation(s) — not in baseline:\n")
        for citation, site in new:
            print(f"  {citation}  (cited at {site})")
            print(f"      {findings[(citation, site)]}")
        print(
            "\nA path:line citation names a file and a line inside it. Follow it:\n"
            "if the file moved, the line shifted, or the line is blank, fix the citation.\n"
        )

    if args.strict:
        if findings:
            print("\nALL unresolved path:line citation(s):\n")
            for citation, site in sorted(findings):
                print(f"  {citation}  (cited at {site})")
                print(f"      {findings[(citation, site)]}")
            return 1
        return 0
    if new:
        return 1
    if stale:
        print("  -> stale baseline entries; shrink with --write-baseline")
    print("\nno new unresolved path:line citations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
