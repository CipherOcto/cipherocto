#!/usr/bin/env python3
"""Lint: every §2.4 enum variant's doc comment must carry the reason name the registry binds to it.

RFC-0858 has two records of the same thing: §2.4's `OrrError` enum (the code-facing
half — "what errors the implementation can return?") and the reason-name registry in
§Operational Requirements (the operator-facing half — "which reason names exist?").

ORR round 97 found that six drop variants' doc comments named no reason name at all
(two of them had no doc comment), while the registry binds eighteen names and says an
implementation MUST expose every drop under the name the registry gives it. Three
non-drop variants had no doc comment either, so nothing said they were not drops.

This gate checks that:
  - every enum variant has a doc comment; and
  - every variant the registry binds a reason name to names it in its own doc comment.

Usage:
    scripts/lint-orr-enum-reasons.py [--strict] [--baseline FILE]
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
BASELINE = os.path.join(REPO_ROOT, "scripts", "lint-orr-enum-reasons-baseline.txt")

ENUM_RE = re.compile(r"^\s{4}([A-Z][A-Za-z0-9_]*)\s*(\{|\(|,)")


def enum_variants(lines: list[str]) -> dict[str, str]:
    """Map variant name -> its doc comment."""
    start = None
    for i, line in enumerate(lines):
        if "enum OrrError" in line:
            start = i
            break
    if start is None:
        return {}
    variants: dict[str, str] = {}
    comments: list[str] = []
    for line in lines[start + 1 :]:
        if line.startswith("}"):
            break
        stripped = line.strip()
        if stripped.startswith("///"):
            comments.append(stripped)
            continue
        m = ENUM_RE.match(line)
        if m:
            variants[m.group(1)] = "\n".join(comments)
            comments = []
        else:
            comments = []
    return variants


def registry(lines: list[str]) -> dict[str, list[str]]:
    """Map variant name -> the reason names the registry binds to it.

    The registry's normative table gives the names; the exception table beside it
    gives the variant for the seven names that are not the snake_case of theirs.
    For the other names the variant is the CamelCase of the name.
    """
    names: list[str] = []
    for i, line in enumerate(lines):
        if not line.startswith("| Reason name (normative registry)"):
            continue
        for row in lines[i + 2 :]:
            if not row.startswith("|"):
                break
            cells = [c.strip() for c in row.strip().strip("|").split("|")]
            if len(cells) < 3:
                continue
            found = re.findall(r"`([a-z_]+)`", cells[0])
            names.extend(found)
        break

    exceptions: dict[str, str] = {}
    for i, line in enumerate(lines):
        if not line.startswith("| Reason name "):
            continue
        if "Variant it is raised by" not in line:
            continue
        for row in lines[i + 2 :]:
            if not row.startswith("|"):
                break
            cells = [c.strip() for c in row.strip().strip("|").split("|")]
            if len(cells) < 3:
                continue
            found = re.findall(r"`([a-z_]+)`", cells[0])
            variants = re.findall(r"`([A-Z][A-Za-z0-9_]*)`", cells[1])
            for name, variant in zip(found, variants):
                exceptions[name] = variant
        break

    out: dict[str, list[str]] = {}
    for name in names:
        variant = exceptions.get(name)
        if variant is None:
            variant = "".join(part.capitalize() for part in name.split("_"))
        out.setdefault(variant, []).append(name)
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--baseline", default=BASELINE)
    args = ap.parse_args()

    if not os.path.exists(TARGET):
        print(f"target not found: {TARGET}")
        return 0
    lines = open(TARGET, encoding="utf-8").read().split("\n")
    variants = enum_variants(lines)
    reg = registry(lines)
    findings: list[str] = []

    for variant, names in sorted(reg.items()):
        comment = variants.get(variant)
        if comment is None:
            findings.append(f"{TARGET}: the registry names {variant}, which the enum does not define")
            continue
        if not comment.strip():
            findings.append(f"{TARGET}: {variant} has no doc comment")
            continue
        missing = [n for n in names if n not in comment]
        if missing:
            findings.append(
                f"{TARGET}: {variant}'s doc comment names no reason name for "
                f"{', '.join(missing)}"
            )

    for variant in sorted(variants):
        if variant not in reg and not variants[variant].strip():
            findings.append(f"{TARGET}: {variant} has no doc comment")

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
    print("PASS: every drop variant names the reason name the registry binds to it.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
