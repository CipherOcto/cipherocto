#!/usr/bin/env python3
"""Markdown link lint — the links that resolve to nothing.

Per RFC-0858 round 84 (2026-11-25), the ORR adversarial-review loop found
that **round 74's own closure was incomplete**. Round 74 repaired the
`§Related Use Cases` links in the four neighbouring RFCs it amended, and
recorded the closure as done. It left the identical defect standing in **four
of RFC-0858's own §Related RFCs** — RFC-0851, RFC-0852, RFC-0854 and RFC-0857
— where eleven links still said `../../docs/use-cases/…`. From
`rfcs/accepted/networking/` that resolves to `rfcs/docs/use-cases/…`, a
directory that does not exist. Every one of them is dead in the rendered
document.

The same round found **fourteen dead anchors** in the end-to-end scenarios
document's table of contents: every scenario link. The anchors were written
with a single hyphen where the headings produce two, because a heading's
punctuation is removed and **each** space then becomes a hyphen, so
`## Scenario 1 — Hello world` is `#scenario-1--hello-world`.

Nothing in the tree checked either. This lint checks both:

  1. **a relative link target that does not exist** — resolved against the
     directory of the file that contains it, because that is what a markdown
     renderer does; and
  2. **a fragment that does not name a heading** — in the same document, or in
     the document a relative link points at.

Because the pre-existing corpus contains many of both, findings are baselined
and the default run fails only on new ones.

Run: python3 scripts/lint-markdown-links.py [--strict] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "lint-markdown-links-baseline.txt"

LINK = re.compile(r"\[([^\]]*)\]\(([^)\s]+)\)")
FENCE = re.compile(r"^\s*```")

# A heading's GitHub anchor.
#
# Lowercase; strip everything that is not a letter, a digit, a space or a
# hyphen; then replace **each** space with a hyphen.
#
# The "each" matters. `## Scenario 1 — Hello world` loses its em-dash and
# leaves two spaces, and two spaces become two hyphens — `#scenario-1--hello-world`.
# Collapsing runs of whitespace instead would produce a single hyphen and a
# dangling link, which is exactly the defect this lint was written to find.
def slug(title: str) -> str:
    text = title.strip().lower()
    text = re.sub(r"[^\w\s\-]", "", text)
    text = text.replace("—", "").replace("–", "")
    return re.sub(r" ", "-", text)


def headings(lines: list[str]) -> set[str]:
    found = set()
    for line in lines:
        match = re.match(r"^#{1,6}\s+(.*)$", line)
        if match:
            found.add(slug(match.group(1)))
    return found


def read_lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8", errors="replace").split("\n")


def links_of(lines: list[str]) -> list[tuple[int, str, str]]:
    """The links in a document, with fenced code blocks skipped.

    A link written inside a fenced block is an example, not a link: the
    round-74 narrative in RFC-0858 quotes its own broken link in a code fence
    precisely to show what was wrong with it, and a linter that counted that
    would report the documentation of a defect as the defect.
    """
    out = []
    fenced = False
    for number, line in enumerate(lines, 1):
        if FENCE.match(line):
            fenced = not fenced
            continue
        if fenced:
            continue
        for _, target in LINK.findall(line):
            out.append((number, target))
    return out


def slug_cache(path: Path) -> set[str] | None:
    try:
        return headings(read_lines(path))
    except OSError:
        return None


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

    findings: list[tuple[str, str, str]] = []
    scanned = 0
    for path in sorted(ROOT.rglob("*.md")):
        relative = path.relative_to(ROOT)
        parts = relative.parts
        if parts[0] == "docs" and len(parts) > 1 and parts[1] == "reviews":
            continue
        # The untracked harness directories: `.claude/` holds agent worktrees
        # and runtime state, `.agents/` holds skill definitions, `memory/` is
        # runtime-owned. None of them is a document this repository ships.
        if parts[0] in (".claude", ".agents", "target", "memory", "node_modules"):
            continue
        scanned += 1
        lines = read_lines(path)
        own = headings(lines)
        for number, target in links_of(lines):
            if target.startswith(("http://", "https://", "mailto:", "data:")):
                continue
            fragment = ""
            if "#" in target:
                target, _, fragment = target.partition("#")
            if not target:
                # A same-document fragment.
                if fragment and fragment not in own:
                    findings.append((str(relative), f"{number}: {target}#{fragment}",
                                     "fragment names no heading in this document"))
                continue
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                findings.append((str(relative), f"{number}: {target}",
                                 "target does not exist"))
                continue
            if fragment and resolved.is_file():
                other = slug_cache(resolved)
                if other is not None and fragment not in other:
                    findings.append((str(relative), f"{number}: {target}#{fragment}",
                                     "fragment names no heading in the linked document"))

    if args.write_baseline:
        # Deduplicated: the finding set is a set, and writing it as a list
        # would put a duplicate line in the baseline for every repeated
        # finding — four of them here — and the baseline would then disagree
        # with itself about its own size.
        unique = sorted(set(findings))
        BASELINE_PATH.write_text(
            "\n".join(f"{site}\t{link}\t{why}" for site, link, why in unique)
            + ("\n" if unique else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(set(findings))} broken link(s)")
        return 0

    baseline: set[tuple[str, str, str]] = set()
    if BASELINE_PATH.exists():
        for line in BASELINE_PATH.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            parts = line.split("\t")
            if len(parts) == 3:
                baseline.add((parts[0], parts[1], parts[2]))

    current = set(findings)
    new_findings = sorted(current - baseline)
    stale = sorted(baseline - current)

    print(f"scanned: {scanned} markdown file(s)")
    print(f"broken link(s): {len(current)}")
    print(f"baselined: {len(current & baseline)} of {len(current)} finding(s); "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined links now resolve — shrink with --write-baseline")

    if new_findings:
        print("\nNEW broken link(s):")
        for site, link, why in new_findings:
            print(f"  {site}\n      {link}\n      {why}")
        print(
            "\nA relative link resolves against the directory of the file that\n"
            "contains it, and a fragment names a heading: punctuation is removed\n"
            "from the heading and each space then becomes a hyphen."
        )
        return 1

    if args.strict and current:
        return 1

    print("\nno new broken links.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
