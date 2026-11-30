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
Every gitignored path is excluded on the same grounds, and the exclusion
is derived from git rather than from a hand-written list.

A path is alive when the **repository** has it — when git tracks the file,
or tracks something inside the directory. It is not alive because it
happens to exist on the machine running the lint. That difference is
what made this lint green locally and red in a clean checkout: the
gitignored scratchpads under `docs/` satisfy a path that a clean
checkout cannot satisfy, so the same commit produced 623 findings here
and 805 there, and the 182 the baseline had never seen were reported as
new.

Usage:
    lint-mission-paths.py [--write-baseline] [--root DIR]
"""

from __future__ import annotations

import argparse
import re
import subprocess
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

# Paths that are local to a review, not to the repository. This is the seed of
# the rule; the gitignored set below carries the rest, and this list stays only
# for the case where git cannot answer.
EXCLUDED_PREFIXES = ("docs/reviews/",)


def git_listing(root: Path, args: list[str]) -> set[str] | None:
    """The paths git reports for `args`, or None when git cannot answer.

    None means "not a checkout, or git failed". Callers fall back to the
    filesystem, which is what a fixture corpus outside the repository needs.
    """
    try:
        listing = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z", *args],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    except Exception:
        return None
    return {entry for entry in listing.split("\0") if entry}


class Repository:
    """What the repository has, as opposed to what this machine has."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.tracked = git_listing(root, [])
        # Every directory that holds at least one tracked file. A path naming
        # such a directory names something the repository has.
        self.directories: set[str] = set()
        if self.tracked is not None:
            for path in self.tracked:
                parts = path.split("/")
                for i in range(1, len(parts)):
                    self.directories.add("/".join(parts[:i]))

    def alive(self, target: str) -> bool:
        """Does the repository have this path?"""
        if self.tracked is None:
            # Not a checkout: fall back to the filesystem.
            return (self.root / target).exists()
        # A path may name a directory with a trailing slash. The tracked set
        # names files, and the directory set names directories without one.
        name = target.rstrip("/")
        return name in self.tracked or name in self.directories

    def ignored(self, targets: set[str]) -> set[str]:
        """Which of these paths git ignores, whether or not they exist here.

        The question is asked of the **rules**, not of the working tree: a
        gitignored path is a local artifact whether it is present on this
        machine or not. That is what makes a clean checkout and a working tree
        compute the same set — a clean checkout has no scratchpads to find,
        and asking "is this present" there would report every reference to
        one as dead.
        """
        if not targets:
            return set()
        # Both forms are asked about. A pattern that ends in a slash names a
        # directory, and git only matches it against a path that says so — so
        # `docs/audits` is matched by `docs/audits/` whether or not the
        # directory exists here.
        asked = set(targets)
        asked.update(target + "/" for target in targets)
        try:
            result = subprocess.run(
                ["git", "-C", str(self.root), "check-ignore", "--stdin", "-z"],
                input="\0".join(sorted(asked)) + "\0",
                capture_output=True,
                text=True,
            )
        except Exception:
            return set()
        if result.returncode not in (0, 1):
            return set()
        return {entry for entry in result.stdout.split("\0") if entry}


def documents(root: Path) -> list[Path]:
    return sorted((root / "missions").rglob("*.md"))


def scan(path: Path, repo: Repository) -> list[tuple[int, str]]:
    """The paths a mission names, with the lines they are named on."""
    mentions: list[tuple[int, str]] = []
    rel = str(path.relative_to(repo.root))
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    except OSError:
        return mentions
    for i, line in enumerate(lines, 1):
        # A historical reference may say "was deleted" on the *next* line, so
        # the history markers are looked for in a small window around the
        # reference, not in the line alone.
        window = " ".join(lines[i - 1 : i + 2])
        if HISTORY.search(window):
            continue
        for m in PATH.finditer(line):
            mentions.append((i, f"{rel}:{i}\t{m.group(1)}"))
    return mentions


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument(
        "--root",
        default=str(ROOT),
        help="the checkout to lint (default: the repository this script lives in)",
    )
    args = ap.parse_args()

    root = Path(args.root).resolve()
    repo = Repository(root)

    mentions: list[tuple[int, str]] = []
    for doc in documents(root):
        mentions.extend(scan(doc, repo))

    # The paths git ignores are asked of the rules, in one batch, so the
    # answer does not depend on what this machine happens to hold.
    candidates = {finding.split("\t", 1)[1] for _, finding in mentions}
    ignored = repo.ignored(candidates)

    findings: list[str] = []
    for _, finding in mentions:
        target = finding.split("\t", 1)[1]
        if (
            target in ignored
            or target + "/" in ignored
            or target.startswith(EXCLUDED_PREFIXES)
        ):
            # A local artifact. A mission naming one is not making a claim
            # about the repository.
            continue
        if not repo.alive(target):
            findings.append(finding)

    baseline_path = root / "scripts" / "lint-mission-paths-baseline.txt"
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

    print(f"mission files scanned: {len(documents(root))}")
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
