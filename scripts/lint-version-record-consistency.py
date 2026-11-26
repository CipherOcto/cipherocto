#!/usr/bin/env python3
"""Version-record consistency lint — one document, one record per RFC.

Per RFC-0858 round 83 (2026-11-25), the ORR adversarial-review loop found that
the network architecture document carried **three** different records of the same
RFC revisions, and that the document's own note asserted they agreed:

  * the Mermaid module table, which said RFC-0858 v1.18.0,
  * the Module Summary table, which said v1.64.0, and
  * the per-section `**RFC:** NNNN | **Version:** vN.N.N` headings, which also
    said v1.64.0.

Round 75 had found the same contradiction once, fixed two of the three places,
and left the third standing — so the document still contradicted itself when
round 83 read it, six RFCs later.

**The rule is one record per RFC per document.** A document that records the
revision of an RFC does so once. A second record of the same revision is either
a copy that will drift or a copy that already has.

This lint compares the **version-record shapes** — the small set of layouts a
document uses to record "this RFC, at this revision":

  * a Mermaid node, `X[Label<br/>RFC-NNNN<br/>vN.N.N]`,
  * a section heading, `**RFC:** NNNN | **Version:** vN.N.N`, and
  * a dependency row, `RFC-NNNN (Area): Title — **Draft vN.N.N**`.

Prose mentions of a revision ("written against RFC-0858 v1.2.0") are **not**
version records: they name a past revision, they are true forever, and they are
not what this lint compares. Only the record shapes are.

Run: python3 scripts/lint-version-record-consistency.py [--strict] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = (
    Path(__file__).resolve().parent / "lint-version-record-consistency-baseline.txt"
)

# The version-record shapes. Each captures (rfc number, revision).
SHAPES = (
    ("mermaid", re.compile(r"RFC-(\d+)<br/>v(\d+\.\d+\.\d+)")),
    ("heading", re.compile(r"\*\*RFC:\*\* (\d+) \| \*\*Version:\*\* v(\d+\.\d+\.\d+)")),
    ("dependency row", re.compile(r"RFC-(\d+) \([A-Za-z]+\): [^—\n]*— \*\*[A-Za-z]+ v(\d+\.\d+\.\d+)\*\*")),
)


def records(text: str) -> dict[str, set[str]]:
    """Every version record in a document, keyed by RFC number."""
    found: dict[str, set[str]] = {}
    for _, pattern in SHAPES:
        for number, revision in pattern.findall(text):
            found.setdefault(number, set()).add(revision)
    return found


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
        if parts[0] == "docs" and len(parts) > 1 and parts[1] == "reviews":
            continue
        if parts[0] in (".claude", "target", "memory", "node_modules"):
            continue
        scanned += 1
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        pins = records(text)
        disagreements = {
            number: sorted(revisions)
            for number, revisions in pins.items()
            if len(revisions) > 1
        }
        if disagreements:
            findings[str(relative)] = [
                f"RFC-{number}: recorded at {', '.join(revisions)}"
                for number, revisions in sorted(disagreements.items())
            ]

    if args.write_baseline:
        BASELINE_PATH.write_text(
            "\n".join(
                f"{site}\t{detail}"
                for site, details in sorted(findings.items())
                for detail in details
            ) + ("\n" if findings else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {sum(len(v) for v in findings.values())} disagreement(s) "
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
    print(f"document(s) recording one RFC at more than one revision: {len(findings)}")
    print(f"disagreement(s): {len(current)}; baselined: {len(current & baseline)}; "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined disagreements now fixed — shrink with --write-baseline")

    if new_findings:
        print("\nNEW version-record disagreement(s):")
        for site, detail in new_findings:
            print(f"  {site}\n      {detail}")
        print(
            "\nA document records the revision of an RFC once. A second record of the\n"
            "same revision is a copy that will drift — or one that already has."
        )
        return 1

    if args.strict and current:
        return 1

    print("\nno new version-record disagreements.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
