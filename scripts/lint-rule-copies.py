#!/usr/bin/env python3
"""Rule-copy lint — the same normative sentence stated in two sections of one RFC.

Per the round-23 recurrence analysis (2026-12-13) and the RFC-0986 review
rounds, the recurring Substantive defect was a *second statement* of a rule
that already lives in a normative home elsewhere in the document: the copy is
fixed and the original is left stating the superseded rule, or the two drift
apart on the next edit. The diagnosis's remedy is **delete the copy**: state
the rule once, in its normative home, and have the other sections refer to it.

This lint reads RFC prose and reports a sentence of at least `MIN_WORDS`
normalised words that appears in two or more distinct sections of the same RFC.
It is a claim gate in the BLUEPRINT §Claim Gates sense: a repeated rule is a
claim with two homes, and a gate that re-derives the population on every run is
the only thing that stops the copies growing back.

**What is scanned.** Each `rfcs/**/*.md` file's prose blocks: fenced code
blocks, table rows, headings and HTML comments are excluded, because a table
row or a heading is a different shape and this rule is about normative
sentences. Version-history rows are table rows and so are history, not a copy.
Headings are read in both markdown shapes — ATX (`## Heading`) and setext
(`Heading` underlined with `=` or `-`) — and each heading gets an ordinal, so
two sections that share a title are two sections. `docs/` prose is outside this
gate's reach: the rule is a claim gate over the RFC corpus, and a repeated
sentence in the process documents is the review lens's question, not this
gate's.

**What separates a copy from a definition.** A sentence repeated in two
sections of one document is a finding whether it is normative or descriptive;
the rule does not try to decide which. That is why the population is
baselined: the corpus's existing repetitions are debt recorded in the baseline,
and a *new* repetition fails until it is either removed (preferred — refer to
the home) or deliberately accepted in the baseline.

**Every figure this docstring quotes is produced by `--measure`**, which runs
the same code path the lint runs over the same corpus.

Exit codes: 0 clean, 1 new repetitions, 2 unverifiable (missing corpus, too few
files scanned, or the reach probe failed).
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RFC_ROOT = REPO / "rfcs"
BASELINE_PATH = Path(__file__).resolve().parent / "lint-rule-copies-baseline.txt"

MIN_WORDS = 12
# A floor for the extractor: the corpus holds hundreds of RFC files. A scan
# that reads fewer than this is a broken path, not a clean tree.
MIN_FILES = 100

HEADING = re.compile(r"^ {0,3}#{1,6}\s+(.*\S)\s*$")
SETEXT_UNDERLINE = re.compile(r"^ {0,3}(?:=+|-+)\s*$")
FENCE = re.compile(r"^\s*(```|~~~)")
LIST_MARKER = re.compile(r"^\s*(?:[-*+]|\d+\.)\s+")
SENTENCE_SPLIT = re.compile(r"(?<=[.!?])\s+")
NON_WORD = re.compile(r"[^a-z0-9]+")


def normalise(sentence: str) -> str:
    """Lowercase, reduce punctuation to one space, collapse whitespace."""
    return NON_WORD.sub(" ", sentence.lower()).strip()


def iter_blocks(text: str):
    """Yield (section, prose) for each prose block of an RFC.

    A block is one paragraph or bullet item with wrapped lines joined. Fenced
    code, table rows, headings and HTML comments are not prose and are skipped.
    ATX and setext headings both start a section, and each heading carries an
    ordinal so two sections with the same title remain distinct.
    """
    lines = text.splitlines()
    section = "(before first heading)"
    section_counter = 0
    block: list[str] = []
    in_fence = False

    def label(title: str) -> str:
        nonlocal section_counter
        section_counter += 1
        return f"{title} [{section_counter}]"

    def flush():
        if block:
            yield section, " ".join(line.strip() for line in block if line.strip())
            block.clear()

    i = 0
    while i < len(lines):
        line = lines[i].rstrip()
        if FENCE.match(line):
            yield from flush()
            in_fence = not in_fence
            i += 1
            continue
        if in_fence:
            i += 1
            continue
        heading = HEADING.match(line)
        if heading:
            yield from flush()
            section = label(heading.group(1).strip())
            i += 1
            continue
        if (
            line.strip()
            and not block
            and not LIST_MARKER.match(line)
            and not line.lstrip().startswith("|")
            and not line.lstrip().startswith("<!--")
            and i + 1 < len(lines)
            and SETEXT_UNDERLINE.match(lines[i + 1].rstrip())
        ):
            yield from flush()
            section = label(line.strip())
            i += 2
            continue
        if not line.strip() or line.lstrip().startswith("|"):
            yield from flush()
            i += 1
            continue
        if line.lstrip().startswith("<!--"):
            yield from flush()
            i += 1
            continue
        if LIST_MARKER.match(line):
            yield from flush()
        block.append(line)
        i += 1
    yield from flush()


def find_repetitions(text: str, min_words: int = MIN_WORDS) -> list[tuple[str, list[str]]]:
    """Sentences of >= min_words normalised words appearing in >= 2 sections.

    Returns (normalised sentence, sorted sections). The sentence is normalised
    so wrapping, markdown emphasis and backticks do not split one copy from
    another.
    """
    seen: dict[str, set[str]] = {}
    for section, prose in iter_blocks(text):
        for raw in SENTENCE_SPLIT.split(prose):
            norm = normalise(raw)
            if len(norm.split()) >= min_words:
                seen.setdefault(norm, set()).add(section)
    out = []
    for norm, sections in seen.items():
        if len(sections) > 1:
            out.append((norm, sorted(sections)))
    return out


def findings_for(path: Path, rel: str) -> list[tuple[str, str, str]]:
    """Return (site, signature, sentence) for one RFC file."""
    text = path.read_text(encoding="utf-8", errors="replace")
    found = []
    for norm, sections in find_repetitions(text):
        digest = hashlib.sha256(norm.encode("utf-8")).hexdigest()[:12]
        site = f"{rel}#{digest}"
        signature = "|".join(sections)
        found.append((site, signature, norm))
    return found


def reach_probe() -> bool:
    """Prove the extractor can see the shapes it exists for.

    A zero on the real corpus is evidence only when the same code path finds a
    planted repetition in fixtures the lint owns: one repeated under ATX
    headings, one under setext headings, and one under two headings that share
    a title.
    """
    sentence = (
        "The buyer creates the hold before the execution window opens and records the reservation."
    )
    atx = f"# First\n\n{sentence}\n\n## Second\n\n{sentence}\n"
    setext = f"First Section\n=============\n\n{sentence}\n\nSecond Section\n==============\n\n{sentence}\n"
    dup = f"# Notes\n\n{sentence}\n\n# Notes\n\n{sentence}\n"
    for sample in (atx, setext, dup):
        found = find_repetitions(sample)
        if len(found) != 1 or len(found[0][1]) != 2:
            return False
    return True


def read_baseline(path: Path) -> dict[str, str]:
    entries: dict[str, str] = {}
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            site, _, signature = line.partition("\t")
            entries[site] = signature
    return entries


def write_baseline(path: Path, findings: dict[str, str]) -> None:
    path.write_text(
        "\n".join(f"{site}\t{signature}" for site, signature in sorted(findings.items()))
        + ("\n" if findings else ""),
        encoding="utf-8",
    )


def measure(paths: list[Path]) -> None:
    counts = {w: 0 for w in (10, 12, 14, 16)}
    blocks = 0
    for path in paths:
        text = path.read_text(encoding="utf-8", errors="replace")
        blocks += sum(1 for _ in iter_blocks(text))
        for words in counts:
            counts[words] += len(find_repetitions(text, words))
    print(f"RFC files scanned: {len(paths)}")
    print(f"prose blocks: {blocks}")
    for words, count in counts.items():
        print(f"repeated sentences at >= {words} normalised words: {count}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--strict",
        action="store_true",
        help="treat any finding, baselined or not, as a failure",
    )
    parser.add_argument(
        "--write-baseline",
        action="store_true",
        help="rewrite the baseline from current findings",
    )
    parser.add_argument(
        "--measure",
        action="store_true",
        help="print the measurements this lint's docstring quotes, and exit",
    )
    parser.add_argument(
        "--root",
        help="treat this directory as the repository root, for fixture runs",
    )
    parser.add_argument(
        "--baseline",
        help="read and write this baseline file instead of the repository's",
    )
    args = parser.parse_args()

    global RFC_ROOT, BASELINE_PATH
    if args.root:
        root = Path(args.root).resolve()
        RFC_ROOT = root / "rfcs"
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = Path(args.root).resolve() / "baseline.txt"

    if not RFC_ROOT.is_dir():
        print(f"no rfcs/ directory at {RFC_ROOT}", file=sys.stderr)
        return 2

    paths = sorted(RFC_ROOT.rglob("*.md"))
    if len(paths) < MIN_FILES:
        print(
            f"scanned only {len(paths)} RFC file(s), below the floor of {MIN_FILES}; "
            "the extractor is not reading the corpus",
            file=sys.stderr,
        )
        return 2

    if not reach_probe():
        print(
            "reach probe failed: the extractor did not find its own planted repetition",
            file=sys.stderr,
        )
        return 2

    if args.measure:
        measure(paths)
        return 0

    current: dict[str, str] = {}
    sentences: dict[str, str] = {}
    for path in paths:
        rel = str(path.relative_to(RFC_ROOT))
        for site, signature, norm in findings_for(path, rel):
            current[site] = signature
            sentences[site] = norm

    if args.write_baseline:
        write_baseline(BASELINE_PATH, current)
        print(f"baseline written: {len(current)} repeated-sentence site(s)")
        return 0

    baseline = read_baseline(BASELINE_PATH)
    new_sites = sorted(site for site, sig in current.items() if baseline.get(site) != sig)
    baselined = sorted(site for site, sig in current.items() if baseline.get(site) == sig)
    stale = sorted(site for site in baseline if site not in current)

    print(f"scanned: {len(paths)} RFC file(s)")
    print(f"repeated-sentence sites: {len(current)}")
    print(
        f"baselined: {len(baselined)} of {len(current)} finding(s); "
        f"stale baseline entries: {len(stale)}"
    )
    if stale:
        print("baselined findings now fixed — shrink with --write-baseline")
        for site in stale:
            print(f"  {site}")

    if new_sites:
        print("\nNEW sentence(s) repeated across sections — not in baseline:")
        for site in new_sites:
            print(f"  {site}")
            print(f"      sections: {current[site]}")
            print(f"      sentence: {sentences[site][:160]}")
        print(
            "\nA rule stated in two sections is a copy. State it once in its normative\n"
            "home and have the other sections refer to it; a copy is corrected in one\n"
            "place and left stale in the other."
        )
        return 1

    if args.strict and current:
        return 1

    print("\nno new rules repeated across sections.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
