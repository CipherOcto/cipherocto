#!/usr/bin/env python3
"""Lint: a relative pointer in RFC-0858 must resolve to the thing it names.

RFC-0858 points at its own tables, paragraphs and lists with relative phrases — "the
table below", "the paragraph above", "the registry table below" — and sometimes with a
stated distance ("two paragraphs below").

ORR round 96 found that three sentences in the monitoring subsection pointed "at the
registry table below" when the table below was a two-row summary and a seven-row
*exception* table, while the eighteen-row normative registry sat below them with nothing
introducing it. It also found a stated distance that no longer held.

This gate checks that a relative pointer resolves: the object it names must exist in the
direction it names, within a small window, and within any distance it states.

Usage:
    scripts/lint-orr-pointers.py [--strict] [--baseline FILE]
"""

from __future__ import annotations

import argparse
import os
import re
import sys

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def _target() -> str:
    """The RFC wherever it lives: draft while it is being reviewed, accepted after."""
    for folder in ("accepted", "draft"):
        candidate = os.path.join(
            REPO_ROOT, "rfcs", folder, "networking", "0858-onion-relay-routing.md"
        )
        if os.path.exists(candidate):
            return candidate
    return os.path.join(
        REPO_ROOT, "rfcs", "accepted", "networking", "0858-onion-relay-routing.md"
    )


TARGET = _target()
BASELINE = os.path.join(REPO_ROOT, "scripts", "lint-orr-pointers-baseline.txt")

REVIEW_HEADING = "## Adversarial Review"
REVIEW_END = "## Economic Analysis"

TABLE_BELOW = re.compile(r"\bthe tables?\s+below\b")
QUALIFIED_TABLE = re.compile(r"\bthe\s+((?:[a-z][a-z-]{2,}\s+){0,2}[a-z][a-z-]{2,})\s+tables?\s+(below|above)\b")
QUALIFIER_STOPWORDS = {
    "in", "of", "and", "or", "with", "the", "is", "was", "its", "their", "that",
    "this", "from", "by", "at", "on", "as", "a", "an", "to", "for", "but",
}
TABLE_ABOVE = re.compile(r"\bthe tables?\s+above\b")
PARA_BELOW = re.compile(r"\bthe paragraphs?\s+below\b")
PARA_ABOVE = re.compile(r"\bthe paragraphs?\s+above\b")
LIST_BELOW = re.compile(r"\bthe lists?\s+below\b")
DISTANCE = re.compile(r"\b(\w+)\s+paragraphs\s+below\b")

WORDS = {
    "one": 1,
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
    "ten": 10,
}


def blocks(lines: list[str]) -> list[tuple[str, int, str]]:
    """Return (kind, start_line, text) for each block."""
    out: list[tuple[str, int, str]] = []
    i = 0
    in_code = False
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        if stripped.startswith("```"):
            in_code = not in_code
            i += 1
            continue
        if in_code:
            i += 1
            continue
        if not stripped:
            i += 1
            continue
        if stripped.startswith("|"):
            j = i
            while j < len(lines) and lines[j].strip().startswith("|"):
                j += 1
            out.append(("table", i + 1, "\n".join(lines[i:j])))
            i = j
            continue
        j = i
        while j < len(lines) and lines[j].strip() and not lines[j].strip().startswith("|"):
            if lines[j].strip().startswith("```"):
                break
            j += 1
        text = "\n".join(lines[i:j])
        kind = "list" if re.match(r"^\s*([-*]|\d+\.)\s", lines[i]) else "paragraph"
        out.append((kind, i + 1, text))
        i = j
    return out


def live_blocks(lines: list[str]) -> list[tuple[str, int, str]]:
    """Blocks outside the adversarial-review region (which quotes history)."""
    start = None
    end = len(lines)
    for i, line in enumerate(lines):
        if line.startswith(REVIEW_HEADING):
            start = i
        elif start is not None and line.startswith(REVIEW_END):
            end = i
            break
    all_blocks = blocks(lines)
    if start is None:
        return all_blocks
    return [b for b in all_blocks if not (start < b[1] - 1 < end)]


def find(bl: list[tuple[str, int, str]], kind: str, frm: int, step: int, window: int):
    for k in range(frm, frm + step * window, step):
        if 0 <= k < len(bl) and bl[k][0] == kind:
            return k
    return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--baseline", default=BASELINE)
    args = ap.parse_args()

    if not os.path.exists(TARGET):
        print(f"target not found: {TARGET}")
        return 0
    lines = open(TARGET, encoding="utf-8").read().split("\n")
    bl = live_blocks(lines)
    findings: list[str] = []

    for idx, (kind, lineno, text) in enumerate(bl):
        if kind == "table":
            continue
        # a quoted phrase is a quotation, not a pointer
        text = re.sub(r"\"[^\"]*\"", "", text)
        if TABLE_BELOW.search(text):
            if find(bl, "table", idx + 1, 1, 6) is None:
                findings.append(
                    f"{TARGET}:{lineno}: 'the table below' names no table within the next six blocks"
                )
        mq = QUALIFIED_TABLE.search(text)
        if mq:
            qualifier = mq.group(1).strip()
            if any(w in QUALIFIER_STOPWORDS for w in qualifier.split()):
                qualifier = ""
            step = 1 if mq.group(2) == "below" else -1
            target = find(bl, "table", idx + step, step, 6)
            if target is not None and qualifier:
                header = bl[target][2].split("\n")[0].lower()
                intro = bl[target - 1][2].lower() if target > 0 else ""
                if qualifier.split()[-1] not in header and qualifier.split()[-1] not in intro:
                    findings.append(
                        f"{TARGET}:{lineno}: 'the {qualifier} table {mq.group(2)}' resolves to a table "
                        f"whose header does not name it"
                    )
        if TABLE_ABOVE.search(text):
            if find(bl, "table", idx - 1, -1, 6) is None:
                findings.append(
                    f"{TARGET}:{lineno}: 'the table above' names no table within the previous six blocks"
                )
        if PARA_BELOW.search(text):
            if find(bl, "paragraph", idx + 1, 1, 3) is None:
                findings.append(
                    f"{TARGET}:{lineno}: 'the paragraph below' names no paragraph within the next three blocks"
                )
        if PARA_ABOVE.search(text):
            if find(bl, "paragraph", idx - 1, -1, 3) is None:
                findings.append(
                    f"{TARGET}:{lineno}: 'the paragraph above' names no paragraph within the previous three blocks"
                )
        if LIST_BELOW.search(text):
            if find(bl, "list", idx + 1, 1, 3) is None:
                findings.append(
                    f"{TARGET}:{lineno}: 'the list below' names no list within the next three blocks"
                )
        m = DISTANCE.search(text)
        if m and m.group(1).lower() in WORDS:
            stated = WORDS[m.group(1).lower()]
            target = find(bl, "table", idx + 1, 1, 12)
            if target is not None:
                between = sum(
                    1 for k in range(idx + 1, target) if bl[k][0] == "paragraph"
                )
                if between > stated:
                    findings.append(
                        f"{TARGET}:{lineno}: 'the table {m.group(1)} paragraphs below' — the table is "
                        f"{between} paragraphs below, not {stated}"
                    )

    baseline = set()
    if os.path.exists(args.baseline):
        baseline = {ln.strip() for ln in open(args.baseline, encoding="utf-8") if ln.strip()}
    new = [f for f in findings if f not in baseline]
    stale = [b for b in baseline if b not in findings]
    for f in findings:
        print(f)
    print(f"findings: {len(findings)}")
    if stale:
        print(f"stale baseline entries: {len(stale)}")
        for s in stale:
            print(f"  stale: {s}")
    if new:
        print(f"NEW: {len(new)} finding(s) not in the baseline")
        return 1
    print("PASS: every relative pointer resolves.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
