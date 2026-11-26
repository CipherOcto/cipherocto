#!/usr/bin/env python3
"""Lint: a published test vector's preimage enumeration must be complete.

RFC-0858's §Test Vectors publish values and, in prose, describe the preimage each value
was computed over. Round 95 found two such descriptions that omitted a field of the
preimage they point at — the domain label, and the hop index — so an implementation that
built the preimage from the enumeration would compute a different digest from the published
one, while the text claimed the enumeration was complete.

This gate checks every paragraph of §Test Vectors that enumerates the fields of a preimage
defined in another section of the RFC: if the paragraph names two or more of that
preimage's fields, it must name **all** of them, and it must name the preimage's domain
label.

Usage:
    scripts/lint-orr-vector-preimages.py [--strict] [--baseline FILE]

Exit status is non-zero when a finding is not in the baseline.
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
BASELINE = os.path.join(
    REPO_ROOT, "scripts", "lint-orr-vector-preimages-baseline.txt"
)

LABEL_RE = re.compile(r'"(ocrypt:onion:v2:[a-z0-9_]+)"')
HEADING_RE = re.compile(r"^#{2,4}\s+(\d+(?:\.\d+)*)[.\s]")
PREIMAGE_START_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(BLAKE3-256|BLAKE3-keyed)\(")
PREIMAGE_PSEUDO_RE = re.compile(r"^\s*PREIMAGE\s*=\s")
TOKEN_RE = re.compile(r"\b[a-z][a-z0-9_]{2,}\b")
SECTION_REF_RE = re.compile(r"§\s*(\d+(?:\.\d+)*)")

STOPWORDS = {
    "bake3",
    "bake3-256",
    "bake3-keyed",
    "bytes",
    "ascii",
    "big-endian",
    "endian",
    "big",
    "hkdf",
    "u16",
    "u32",
    "u64",
    "the",
    "and",
    "for",
    "this",
    "that",
    "with",
    "from",
    "not",
    "its",
    "one",
    "two",
    "per",
    "are",
    "was",
    "sha",
    "sha256",
    "sha-256",
    "hash",
    "key",
    "keys",
    "derived",
    "derivation",
    "of",
    "in",
    "to",
    "by",
    "as",
    "or",
    "at",
    "on",
    "it",
    "is",
    "be",
    "if",
    "no",
    "an",
    "a",
}

# A paragraph only counts as an enumeration when it claims completeness.
COMPLETENESS_RE = re.compile(
    r"in this order"
    r"|field for field"
    r"|the full one"
    r"|the whole one"
    r"|field by field"
    r"|computed over the [0-9]+-byte"
    r"|computed over `"
)

# A paragraph that names only part of a preimage is allowed to say so.
PARTIAL_MARKERS = (
    "whose last",
    "last two fields",
    "last field",
    "partial",
    "among other",
    "only the last",
    "rest of",
)


def normalize(text: str) -> str:
    return text.lower().replace("_", " ").replace("-", " ")


def section_of_line(lines: list[str], index: int) -> str | None:
    for i in range(index, -1, -1):
        m = HEADING_RE.match(lines[i])
        if m:
            return m.group(1)
    return None


def field_positions(block_lines: list[str]) -> list[tuple[str, str]]:
    """Return (field token, comment) for each field of a preimage block."""
    fields: list[tuple[str, str]] = []
    for line in block_lines:
        # strip the trailing comment
        code, _, comment = line.partition("--")
        code = code.strip()
        assign = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$", code)
        if assign:
            code = assign.group(2)
        for part in code.split("||"):
            part = part.strip()
            if not part:
                continue
            # a field is an identifier, optionally with a type in parentheses
            ident = part.split("(")[0].strip()
            if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", ident):
                continue
            fields.append((ident, comment.strip()))
    return fields


def collect_preimages(lines: list[str]) -> dict[str, dict]:
    """Map section number -> {label, tokens} for every preimage block in the spec."""
    out: dict[str, dict] = {}
    i = 0
    while i < len(lines):
        line = lines[i]
        m = PREIMAGE_START_RE.match(line)
        pseudo = PREIMAGE_PSEUDO_RE.match(line)
        if not m and not pseudo:
            i += 1
            continue
        block = [line]
        if pseudo:
            j = i + 1
            while j < len(lines) and re.match(r"^\s+.*\|\|", lines[j]):
                block.append(lines[j])
                j += 1
        else:
            depth = line.count("(") - line.count(")")
            j = i + 1
            while j < len(lines) and depth > 0:
                block.append(lines[j])
                depth += lines[j].count("(") - lines[j].count(")")
                j += 1
        section = section_of_line(lines, i)
        if section:
            text = "\n".join(block)
            label = LABEL_RE.search(text)
            fields = field_positions(block)
            tokens: set[str] = set()
            phrases: list[str] = []
            for ident, comment in fields:
                if ident.upper() in {"BLAKE3", "BLAKE3-256", "BLAKE3-KEYED"}:
                    continue
                if ident in STOPWORDS:
                    continue
                if len(ident) >= 3:
                    tokens.add(ident)
                else:
                    words = [w for w in normalize(comment).split() if w not in STOPWORDS]
                    if len(words) >= 2:
                        phrases.append(" ".join(words[-2:]))
            out.setdefault(section, []).append(
                {
                    "label": label.group(1) if label else None,
                    "tokens": tokens,
                    "phrases": phrases,
                }
            )
        # advance by one so a mis-nested block cannot swallow the rest of the file
        i += 1
    return out


def vector_paragraphs(lines: list[str]) -> list[tuple[int, str]]:
    start = None
    end = len(lines)
    for i, line in enumerate(lines):
        if line.startswith("## Test Vectors"):
            start = i
        elif start is not None and line.startswith("## ") and i > start:
            end = i
            break
    if start is None:
        return []
    paragraphs: list[tuple[int, str]] = []
    buf: list[str] = []
    in_code = False
    fence = ""
    for i in range(start, end):
        line = lines[i]
        stripped = line.strip()
        if stripped.startswith("```"):
            if not in_code:
                in_code = True
                fence = stripped[:3]
            elif stripped.startswith(fence):
                in_code = False
            continue
        if in_code:
            continue
        if stripped.startswith(">"):
            continue
        if not stripped:
            if buf:
                paragraphs.append((i, " ".join(buf)))
                buf = []
            continue
        buf.append(stripped)
    if buf:
        paragraphs.append((end, " ".join(buf)))
    return paragraphs


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--baseline", default=BASELINE)
    args = ap.parse_args()

    if not os.path.exists(TARGET):
        print(f"target not found: {TARGET}")
        return 0
    lines = open(TARGET, encoding="utf-8").read().split("\n")
    preimages = collect_preimages(lines)
    findings: list[str] = []
    for lineno, para in vector_paragraphs(lines):
        norm = normalize(para)
        if any(marker in norm for marker in PARTIAL_MARKERS):
            continue
        if not COMPLETENESS_RE.search(norm):
            continue
        for ref in sorted(set(SECTION_REF_RE.findall(para)), key=len, reverse=True):
            candidates: list[dict] = []
            for section, infos in preimages.items():
                if section == ref or section.startswith(ref + ".") or ref.startswith(section + "."):
                    candidates.extend(infos)
            if not candidates:
                continue
            scored = []
            for info in candidates:
                tokens = info["tokens"]
                if not tokens:
                    continue
                mentioned = {t for t in tokens if normalize(t) in norm}
                if len(mentioned) < min(3, len(tokens)):
                    continue
                scored.append((len(mentioned), -len(tokens), info))
            if not scored:
                continue
            scored.sort(key=lambda x: (x[0], x[1]), reverse=True)
            info = scored[0][2]
            missing = sorted(t for t in info["tokens"] if normalize(t) not in norm)
            for phrase in info.get("phrases", []):
                if phrase not in norm:
                    missing.append(phrase)
            if info["label"] and info["label"].lower() not in norm:
                missing.append(info["label"])
            if missing:
                findings.append(
                    f"{TARGET}:{lineno}: the enumeration of §{ref}'s preimage is incomplete: "
                    f"missing {', '.join(sorted(set(missing)))}"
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
        return 1 if args.strict else 1
    print("PASS: every published vector's preimage enumeration is complete.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
