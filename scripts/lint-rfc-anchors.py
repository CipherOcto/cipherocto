#!/usr/bin/env python3
"""Anchor lint for rfcs/, docs/ and missions/ — the defect class adversarial review does not catch.

Every `§Some Section` reference in `rfcs/`, `docs/`, `missions/` and
`CLAUDE.md` must resolve to a real heading in some indexed document. An
unresolvable anchor is a navigation dead-end, and per R41 that is how a
security control becomes unaudited: RFC-0009's A13 defence rests on "Settled
in RFC-0958 §Revocation and freshness", and that heading did not exist.

The scan was widened from `rfcs/` and `CLAUDE.md` to `docs/` and `missions/`
after a correction batch found prose anchors in a mission that nothing
checked; a heading could be cited in a mission, name nothing, and the gate
would stay green while every reference inside `rfcs/` resolved.

Run: python3 scripts/lint-rfc-anchors.py [--strict] [--write-baseline]

The class is endemic, not per-RFC: as of R41 (2026-10-09) the pre-existing
corpus contains ~1.6k references that resolve nowhere. A lint that fails on
1.6k pre-existing findings gets ignored, so findings are baselined and the
default run fails only on NEW breakage. `--strict` reports everything and
always exits 1. `--write-baseline` rewrites the baseline after a deliberate
sweep.

**The baseline is keyed on (name, site), not on name.** A name-only baseline
cannot see a *new place* that cites an already-known-dangling anchor: a section
written today citing `§145` produced exit 0 and no mention of the file, because
the name was in the baseline and the baseline was never asked about lines.
Verified by planting that citation against the old baseline and watching it
pass, then watching it fail here. 576 of 729 entries in the type-reference
linter's baseline had the same shape and were fixed the same way.

**The summary separates verified, unresolved and unchecked references.** The
capture no longer stops at a space followed by a lowercase letter: a lowercase
connector (closed set, see `CONNECTORS`) or the word after one stays inside a
multi-word name (`§Extension over enumeration`). A single-token id followed by a
connector is still not a section reference (`§R5 needs a strength` stays
`§R5`). A bare numbered reference resolves against a numbered heading when its
line cites a project RFC; a numeric reference on a line citing no project RFC,
a single-token anchor, and any stray `§` are counted as **unchecked**, not
clean. The `verified` count has a floor (`VERIFIED_FLOOR`) on the repository
corpus; unchecked references never contribute to it.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# MEASURING THIS LINTER: use the tool that already exists.
#
# `scripts/measure_anchor_lint.py` imports this linter as a module and calls its
# own functions. Do not copy the resolution loop into a scratch script to
# measure it: four proposals in this repository's history did exactly that, and
# all four numbers were wrong. Two copies dropped the numeric-anchor gate and
# discarded the bidirectional word-boundary fallback, reporting 1237 findings
# where this linter reports 599 on the same tree.
#
# See mission `call-the-tools-own-functions-before-measuring-them`.

ROOT = Path(__file__).resolve().parent.parent
RFC_ROOT = ROOT / "rfcs"
BASELINE_PATH = Path(__file__).resolve().parent / "lint-rfc-anchors-baseline.txt"

# Sources whose headings an RFC `§X` reference may legitimately target.
# BLUEPRINT.md is in this list because the single most common dangling
# reference in the corpus is `§Adversarial Review Process`, which is a
# BLUEPRINT section and not an RFC section. CLAUDE.md is in this list for the
# same reason: it is the document that *defines* the `§section_name`
# convention, so a great many references legitimately target its sections and
# none of them could resolve while it went unindexed.
INDEX_SOURCES = [RFC_ROOT, ROOT / "docs", ROOT / "missions", ROOT / "CLAUDE.md"]

# Files checked for dangling anchors, as opposed to indexed as sources of valid
# anchor names. These were the same set, which meant CLAUDE.md was indexed as a
# source of headings while the references *inside* it were never verified.
# Proved by planting the identical invented anchor in both trees: reported in
# rfcs, silently ignored in docs.
#
# CLAUDE.md is checked separately rather than added to SCAN_SOURCES below because
# it is a single file at the repo root, not a directory to walk, and because it is
# the first file any agent reads. It carried three dangling references until this
# was fixed: `§The RFC Process` (cited a BLUEPRINT section that does not exist,
# when the heading is local), `§Multi-Mission Decomposition` (exists in no
# document), and `§RFC Reference Conventions Reaffirmed` (the heading carries a
# parenthesised suffix).
SCAN_FILES = [ROOT / "CLAUDE.md"]
SCAN_SOURCES = [RFC_ROOT, ROOT / "docs", ROOT / "missions"]

# `§Section Name` — the name runs to a backtick, pipe, newline, comma, an em or
# en dash, or the start of the next sentence. The comma terminator matters:
# `§A, §B` is two anchors, not one called "a, b". The dash terminators matter
# because this repo writes `§Data Structures — a note`, and without them the
# dash is swallowed into the name and every such reference reads as dangling.
#
# Lowercase words are part of a section name when they are **connectors** or
# directly follow one: `§Extension over enumeration` is a reference, while
# `§R5 needs a strength` ends at `§R5`. The old terminator stopped at every
# space followed by a lowercase letter, truncating every multi-word reference
# with a lowercase connector to its first word and then dropping it as a
# single-token id. The connector set is closed so prose is not swallowed.
CONNECTORS = (
    "of", "the", "and", "to", "over", "not", "a", "in", "for", "is", "by", "on",
    "with", "as", "from", "or", "at", "an",
)
CONNECTOR = "(?:" + "|".join(sorted(CONNECTORS, key=len, reverse=True)) + r")\b"
# A word continuation after whitespace. The first character may be uppercase,
# a digit, or `(` so a parenthetical qualifier stays attached to the name. A
# lowercase word is consumed only as the word after a connector.
NAME_TAIL = r"[^\s`|,.;:)\]}—–]*"
NAME_WORD = r"[A-Z0-9(]" + NAME_TAIL
CONTINUATION = (
    r"(?:\s+" + NAME_WORD
    + r"|\s+\([^\s`|,.;:)\]}—–]*"
    # A connector directly followed by a lowercase word, or a connector chain
    # ending in a word (so `over the phantom` and `and the Purpose` are names,
    # while `and RFC-0872` ends before the connector).
    + r"|\s+" + CONNECTOR + r"(?:\s+" + CONNECTOR + r")+\s+[A-Za-z0-9(]" + NAME_TAIL
    + r"|\s+" + CONNECTOR + r"\s+[a-z]" + NAME_TAIL
    + r")*"
)
# A bare identifier — a short letter prefix with a number (`A5`, `R5`, `F7`,
# `W7's`) — followed by a lowercase connector is a review-finding id in prose,
# not a section name: `§A5 is the rule` and `§A3" and adds` stay single-token
# and unchecked. An identifier followed by a capitalized word (`§L1 Cache`)
# is still a name, and an identifier followed by a parenthetical keeps the
# old capture.
ID_THEN_CONNECTOR = (
    r"(?![A-Za-z]{1,4}\d+[^\s`|,.;:)\]}—–]*\s+" + CONNECTOR + r")"
)
ANCHOR = re.compile(
    r"§" + ID_THEN_CONNECTOR + r"([A-Z][A-Za-z0-9]" + NAME_TAIL + CONTINUATION + r")"
    r"(?=\s|$|[`|,.;:)\]}—–])"
)

# The floor on references the linter actually verified, measured against the
# pre-widening corpus (named 8824 + numeric 6137 = 14961 occurrences). The
# summary prints verified, unresolved and unchecked separately; only a
# reference that resolved counts toward verified, so unchecked references
# cannot satisfy this floor. A fixture corpus smaller than the real tree sets
# `--root` and is exempt, since it exists to witness failure, not to carry the
# corpus floor.
VERIFIED_FLOOR = 14961

# `§6`, `§3.5.7` — a purely numeric anchor is a section number, and CLAUDE.md
# explicitly permits numbered references "if resolvable". ANCHOR cannot express
# it, by design: its first character class is `[A-Z]`, because a lone capital is
# far more often an adversarial-review finding id (`§A7`) than a section. A
# digit is ambiguous in the same way — `§593` is as likely to be a line number
# in prose as a section — so numeric anchors are matched on their own and gated
# separately in `is_section_anchor` rather than being trusted by ANCHOR.
#
# The negative lookahead forces the longest match: for `§6.1 Public` the shorter
# `6` is rejected because a dot follows, so `6.1` wins.
# The trailing lookahead excludes a word character, not a period. Excluding the
# period as well meant `§9.9.9.` — a numeric anchor at the end of a sentence,
# which is how prose usually writes one — matched nothing at all: the regex
# backtracked from `9.9.9` to `9.9` to `9` and every candidate was rejected by
# the `.` that followed. Verified by planting `§9.9.9.` and `§9.9.9` in the same
# run: the first produced exit 0 and no finding, the second exit 1 naming the
# file. The word-character exclusion still rejects `§3.5.7a`.
NUMBERED_ANCHOR = re.compile(r"§(\d+(?:\.\d+)*)(?![\w])")

# A citation of a four-digit RFC id, the shape this project uses. External
# specifications are cited the same way in prose (`RFC 8032 §5.1.6`), so the id
# alone does not prove ownership — it is checked against the corpus below.
PROJECT_RFC_CITATION = re.compile(r"RFC-(\d{4})\b")

# The leading number of a heading, so `## 6.1 Public surface additions` is
# addressable as `§6.1`. Deliberately matches the number only, never the title,
# so adding numeric support cannot make a *title* reference resolve that it did
# not before.
SECTION_NUMBER = re.compile(r"^(\d+(?:\.\d+)*)(?![\d.])")

# A heading is `## Something` / `### Something`. Strip markdown emphasis and a
# trailing parenthetical qualifier, so `## Additive Changes (per R28 M3)` is
# addressable as `§Additive Changes`.
HEADING = re.compile(r"^#{1,6}\s+(.*?)\s*$")


def normalize(text: str) -> str:
    """Strip emphasis, a leading section sign, and trailing punctuation.

    The leading `§` is the subtle one. ANCHOR captures a cited name *without*
    its `§`, but this repo also authors headings that way — `## §Format
    Bypass Defense`, `## §S6 — TimestampOpaque newtype`. Leaving the sign on
    the heading side made every such heading unaddressable, so the linter
    fabricated dangling findings for it and then baselined them: 44 baselined
    names resolved the moment it was stripped, and the baseline shrank from
    743 entries to 699 with no entry added.

    Parentheticals are handled at match time, not here, because `§Adversarial
    Review (12-finding table)` and `§Adversarial Review` must both resolve.
    """
    text = re.sub(r"[*_`]", "", text)
    return text.strip().lstrip("§").strip().rstrip(".,;:)]}").strip().lower()


def candidates(name: str) -> list[str]:
    """Progressively shorter forms of an anchor, longest first.

    `§Adversarial Review (12-finding table)` yields the full string, then
    `adversarial review` once the parenthetical is removed.
    """
    out: list[str] = []
    current = name
    while current:
        if current not in out:
            out.append(current)
        # Drop everything from an opening paren onward. The capture routinely
        # ends mid-parenthetical (`§Adversarial Review (12-finding` ), so a
        # balanced-group strip alone does not fire.
        stripped = re.sub(r"\s*\(.*$", "", current).strip().rstrip(".,;:)]}")
        if stripped == current:
            break
        current = stripped.lower()
    return out


def is_section_anchor(name: str) -> bool:
    """Distinguish `§Revocation and freshness` from review findings like `§A7`.

    A section anchor is multi-word. Single tokens in this corpus are almost
    always adversarial-review finding ids (`§A1`, `§F4`, `§C1`) or a stray
    `§)` from prose, neither of which has a heading.

    A purely numeric token is the exception: `§6.1` is a section number, and
    CLAUDE.md sanctions numbered references precisely when they resolve. The
    ambiguity that motivates the multi-word rule — a digit might be a line
    number in prose — is why numeric anchors are matched by their own regex and
    verified against a heading rather than waved through.
    """
    return len(name.split()) >= 2 or bool(NUMBERED_ANCHOR.match("§" + name))


def tracked_md_under(root: Path, source: Path) -> list[Path] | None:
    """Git-tracked markdown under `source`, or None when git cannot answer.

    Returns None for a directory that is not inside the checkout, or when git
    fails. Callers fall back to a filesystem walk in that case, which is what
    fixture corpora need — the mutation harness points RFC_ROOT at a mktemp
    directory outside the repository.
    """
    try:
        source.resolve().relative_to(root.resolve())
    except ValueError:
        return None
    try:
        # A fixture corpus inside this repository is not its own checkout: git
        # would answer with paths relative to the real repository root, which
        # resolve to nothing under the fixture. A mismatch means "not a
        # checkout", so callers fall back to the filesystem walk.
        top = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        if Path(top).resolve() != root.resolve():
            return None
        listing = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z", "--", "*.md"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    except Exception:
        return None
    target = source.resolve()
    hits: list[Path] = []
    for entry in listing.split("\0"):
        if not entry:
            continue
        candidate = (root / entry).resolve()
        try:
            candidate.relative_to(target)
        except ValueError:
            continue
        hits.append(candidate)
    return hits


def index_corpus_files(source: Path) -> list[Path]:
    """Markdown under an index source, preferring tracked files.

    A filesystem walk includes gitignored local scratchpads. In this
    repository that is 711 files under `docs/` contributing roughly 13,460
    headings, so a citation resolves on this machine and resolves nowhere in
    a clean checkout — and the baseline recorded the larger index, encoding 31
    resolutions that cannot happen in the environment the gate runs in.

    `lint_section_cites.sh` enumerates with `git ls-files` for the same
    reason. Sources outside the checkout fall back to the walk so that
    fixture corpora keep working.
    """
    tracked = tracked_md_under(ROOT, source)
    if tracked is not None:
        return sorted(tracked)
    return sorted(source.rglob("*.md"))


def heading_names(path: Path) -> set[str]:
    names: set[str] = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        match = HEADING.match(line)
        if match:
            raw = normalize(match.group(1))
            for form in candidates(raw):
                names.add(form)
            number = SECTION_NUMBER.match(raw)
            if number:
                names.add(number.group(1))
    return names


def resolves(name: str, known: set[str]) -> bool:
    """True if any progressive form of the anchor is a real heading.

    Falls back to a word-boundary prefix match so `§Adversarial Review`
    resolves against a heading written as `§Adversarial Review (12-finding
    table covering ...)`, and `§Configuration Validation` resolves against a
    heading carrying a trailing qualifier.
    """
    for form in candidates(name):
        if form in known:
            return True
    longest = candidates(name)[-1]
    if longest and any(k.startswith(longest + " ") for k in known):
        return True
    # The other direction: the anchor may carry a qualifier the heading does
    # not. This corpus writes `§Implementation Phases Phase 1` against a
    # `## Implementation Phases` heading, and `§Adversarial Review Process Dry
    # Run` against `## Adversarial Review Process`, far more often than it
    # writes the heading verbatim. Without this, two thirds of everything the
    # lint reported was an anchor that named a real section with extra prose
    # glued on.
    #
    # Only word-prefixes of two or more words are tried, so this cannot resolve
    # an anchor down to a single common word.
    words = longest.split()
    for cut in range(len(words) - 1, 1, -1):
        if " ".join(words[:cut]) in known:
            return True
    return False


def project_rfc_numbers() -> set[str]:
    """The four-digit ids of the RFCs this repository owns.

    Used to tell `RFC-0957 §3.5.7` (this project, checkable) from
    `RFC 8032 §5.1.6` (an external specification, not ours to resolve). Derived
    from the corpus rather than hardcoded, so a new RFC is covered by landing
    the file and a renamed or deleted one stops being claimed.
    """
    found: set[str] = set()
    for path in RFC_ROOT.rglob("*.md"):
        match = re.match(r"(\d{4})-", path.name)
        if match:
            found.add(match.group(1))
    return found


def main() -> int:
    parser = argparse.ArgumentParser(add_help=True, description=__doc__)
    parser.add_argument(
        "--strict",
        action="store_true",
        help="report every dangling reference and always fail",
    )
    parser.add_argument(
        "--write-baseline",
        action="store_true",
        help="rewrite the baseline from the current findings",
    )
    parser.add_argument(
        "--root",
        help=(
            "treat this directory as the repository root, so the linter can be "
            "run against a fixture corpus instead of the real one. Defaults to "
            "the real root, so omitting it changes nothing."
        ),
    )
    parser.add_argument(
        "--baseline",
        help="read and write this baseline file instead of the repository's",
    )
    parser.add_argument(
        "--corpus",
        action="store_true",
        help=(
            "report how many references resolve only to files git does not "
            "track. Reporting only: findings, the baseline and the exit code "
            "are unchanged, so this cannot turn a gate red or green."
        ),
    )
    args = parser.parse_args()

    # Point the module-level paths at the requested root. They are read from
    # inside several helpers, so rebinding them once here is what makes the
    # override total; the alternative is threading a root parameter through
    # every one of them.
    #
    # Absent, this branch never runs, so the default behaviour is unchanged.
    # It exists so `scripts/mutation-verify-doc-guards.sh` can exercise this
    # guard, which was the last one unverifiable because its corpus root came
    # from `__file__` with no override.
    if args.root:
        global ROOT, RFC_ROOT, INDEX_SOURCES, SCAN_FILES, SCAN_SOURCES
        ROOT = Path(args.root).resolve()
        RFC_ROOT = ROOT / "rfcs"
        INDEX_SOURCES = [
            RFC_ROOT,
            ROOT / "docs",
            ROOT / "missions",
            ROOT / "CLAUDE.md",
        ]
        SCAN_FILES = [ROOT / "CLAUDE.md"]
        SCAN_SOURCES = [RFC_ROOT, ROOT / "docs", ROOT / "missions"]

    # A fixture corpus has a different set of known-dangling sites, so it must
    # not be compared against the repository baseline. Defaulting this to the
    # real file while `--root` points elsewhere would make every fixture
    # finding look baselined and every fixture fix look like a shrink.
    global BASELINE_PATH
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = Path(args.root) / "baseline.txt"

    rfc_files: list[Path] = []
    for source in SCAN_SOURCES:
        if source.is_dir():
            rfc_files.extend(index_corpus_files(source))
    rfc_files += [p for p in SCAN_FILES if p.is_file()]
    rfc_files = sorted(set(rfc_files))
    if not rfc_files:
        # Not a pass. An absent or renamed corpus means this gating step
        # verified nothing, and returning 0 here would let that read as a
        # clean run — the same "reads nothing, reports green" shape this
        # suite exists to catch.
        print(
            "no markdown found under the scan sources: "
            + ", ".join(str(source) for source in SCAN_SOURCES),
            file=sys.stderr,
        )
        return 2

    known: set[str] = set()
    for source in INDEX_SOURCES:
        if source.is_file() and source.suffix == ".md":
            known |= heading_names(source)
        elif source.is_dir():
            for path in index_corpus_files(source):
                known |= heading_names(path)

    unresolved: list[tuple[Path, int, str]] = []
    project_numbers = project_rfc_numbers()
    verified_count = 0
    unchecked_count = 0
    for path in rfc_files:
        for lineno, line in enumerate(
            path.read_text(encoding="utf-8").splitlines(), 1
        ):
            total_marks = line.count("§")
            consumed_marks = 0
            for match in ANCHOR.finditer(line):
                consumed_marks += 1
                name = normalize(match.group(1))
                if not is_section_anchor(name):
                    # A single-token anchor (an adversarial-review finding id or
                    # a stray sign) is not a section reference we can verify.
                    unchecked_count += 1
                    continue
                if resolves(name, known):
                    verified_count += 1
                else:
                    unresolved.append((path, lineno, name))
            # Numbered anchors are collected separately so a numeric reference is
            # checked on its own terms instead of being lost in ANCHOR's
            # leading-letter assumption. Deduped against the pass above so a
            # reference both regexes can see is reported once, not twice.
            #
            # A numeric anchor carries no RFC number of its own, so it cannot say
            # whether it points into this project or into an external spec. That
            # is not hypothetical: `RFC 8032 §5.1.6` cites the IETF Ed25519
            # document, whose headings are not indexed here. Requiring the line
            # to cite a project RFC is what keeps an external reference from
            # being reported as a dangling project section; a numeric anchor on
            # a line that cites no project RFC is reported as **unchecked**,
            # not as clean.
            cited = PROJECT_RFC_CITATION.findall(line)
            scoped = any(num in project_numbers for num in cited)
            for match in NUMBERED_ANCHOR.finditer(line):
                consumed_marks += 1
                raw = match.group(1)
                if not scoped:
                    unchecked_count += 1
                    continue
                # `heading_names` indexes the leading section number of a
                # numbered heading (`## 4.1 Key Derivation Function`), so a
                # bare `§4.1` resolves against it.
                if raw in known or resolves(raw, known):
                    verified_count += 1
                else:
                    unresolved.append((path, lineno, raw))
            # Any remaining `§` was matched by neither extractor: a quoted cite,
            # a lowercase-start name, or a malformed fragment. It was not
            # verified, so it is counted as unchecked rather than dropped.
            unchecked_count += max(0, total_marks - consumed_marks)

    by_name: dict[str, list[str]] = {}
    for path, lineno, name in unresolved:
        by_name.setdefault(name, []).append(f"{path.relative_to(ROOT)}:{lineno}")

    # (name, site) pairs, not names. A name-only baseline cannot see a *new*
    # place that cites an already-known-dangling anchor: a document written
    # today citing `§ac-8 2-cycle` produced exit 0 and no mention of the file,
    # because the name was in the baseline and the baseline was never asked
    # about lines. The thing being measured is violations, not vocabulary.
    findings = {(name, site) for name, sites in by_name.items() for site in sites}

    if not args.root and verified_count < VERIFIED_FLOOR:
        print(
            f"verified reference floor not met: {verified_count} < {VERIFIED_FLOOR} "
            "(unchecked references are not counted as verified)",
            file=sys.stderr,
        )
        return 1

    if args.write_baseline:
        BASELINE_PATH.write_text(
            "\n".join(f"{name}\t{site}" for name, site in sorted(findings))
            + ("\n" if findings else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(findings)} dangling reference(s) across "
              f"{len(by_name)} distinct name(s); summary: verified={verified_count} "
              f"unresolved={len(unresolved)} unchecked={unchecked_count}")
        return 0

    if not unresolved:
        print(
            f"references: verified={verified_count} unresolved=0 "
            f"unchecked={unchecked_count}"
        )
        print(f"anchor lint clean — {len(known)} headings indexed across docs")
        return 0

    baseline: set[tuple[str, str]] = set()
    if BASELINE_PATH.exists():
        for line in BASELINE_PATH.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            name, _, site = line.partition("\t")
            if not site:
                # A bare name from a pre-site-keyed baseline. Kept as a
                # name-only suppression so the migration does not turn the whole
                # corpus red on one run, and reported so the debt stays visible.
                baseline.add((name, "*"))
            else:
                baseline.add((name, site))

    wildcard = {n for n, site in baseline if site == "*"}
    new_findings = sorted(f for f in findings - baseline if f[0] not in wildcard)

    # Two different populations, and this line conflated them for a long time.
    # `baselined_count` is how much of the current debt the baseline already
    # covers. `stale` is how much of the baseline no longer matches any current
    # finding, which is debt that has been fixed or has moved.
    #
    # The printed value was `stale` under the label "baselined", so a fully
    # covered run — 588 findings, 588 baselined, 0 stale — printed
    # `baselined: 0 of 588`, which reads as though the baseline were doing
    # nothing at all. A reader cannot tell from that line whether the gate is
    # holding or the baseline has been abandoned.
    baselined_count = len(findings & baseline)
    stale = len({f for f in baseline if f not in findings and f[1] != "*"})

    print(f"anchors indexed: {len(known)} headings")
    if wildcard:
        print(f"note: {len(wildcard)} name(s) in the baseline are still name-only "
              f"and cannot see a new site — re-run with --write-baseline")
    print(
        f"references: verified={verified_count} unresolved={len(unresolved)} "
        f"unchecked={unchecked_count}"
    )
    print(f"dangling: {len(unresolved)} occurrence(s) over {len(by_name)} distinct name(s)")
    # Two units, printed next to each other. `unresolved` is a list, one entry
    # per citation, so a line citing the same name twice counts twice. The
    # baseline records (name, site) PAIRS, which collapse those. The two
    # numbers are not meant to match — 597 occurrences over 588 pairs is the
    # normal shape — but printed adjacently with no label, 597 against 588
    # reads as nine unaccounted references, which is the same confusion this
    # block already documents once above.
    print(f"findings: {len(findings)} distinct (name, site) pair(s) — the unit the baseline records")
    print(f"baselined: {baselined_count} of {len(findings)} finding(s); "
          f"stale baseline entries: {stale}")
    if stale:
        print(f"  -> {stale} baseline entry(ies) no longer match a finding; "
              f"shrink with --write-baseline")

    if new_findings:
        by_new: dict[str, list[str]] = {}
        for name, site in new_findings:
            by_new.setdefault(name, []).append(site)
        print(f"\nNEW dangling anchor(s) — not in baseline:\n")
        for name, sites in sorted(by_new.items()):
            shown = ", ".join(sorted(sites)[:4])
            extra = f" (+{len(sites) - 4} more)" if len(sites) > 4 else ""
            print(f"  §{name}\n      {shown}{extra}")

    if args.strict and by_name:
        print(f"\n--strict: {len(by_name)} distinct dangling anchor name(s) outstanding.")
        if args.corpus:
            corpus_report()
        return 1

    if new_findings:
        print(
            "\nA dangling anchor in a normative 'settled in RFC-NNNN §X' sentence "
            "is an\nunauditable control: the reader is sent nowhere."
        )
        return 1

    print("\nno new dangling anchors.")
    if args.corpus:
        corpus_report()
    return 0


def corpus_report() -> int:
    """How many references resolve only to files git does not track.

    Reporting only. This never touches `unresolved`, the baseline or the exit
    code, so `--corpus` cannot change what CI rejects. It exists because the
    number could not be measured from outside: every attempt reimplemented the
    population and disagreed with this linter by more than three times, since
    the gates are subtle — single non-numeric tokens are dropped, numeric
    anchors are evaluated only on lines that also cite a project RFC, and
    numeric anchors are tested unnormalised.

    Doing it here means the population is this linter's, by construction, and
    the answer is available to whoever needs to size the work.
    """
    origin: dict[str, set[str]] = {}
    for source in INDEX_SOURCES:
        if source.is_file() and source.suffix == ".md":
            paths = [source]
        elif source.is_dir():
            paths = list(source.rglob("*.md"))
        else:
            paths = []
        for p in paths:
            try:
                names = heading_names(p)
            except Exception:
                continue
            for n in names:
                origin.setdefault(n, set()).add(str(p))

    try:
        listed = subprocess.run(
            ["git", "ls-files"], cwd=ROOT, capture_output=True, text=True
        ).stdout.splitlines()
        tracked = {str(ROOT / t) for t in listed if t}
    except Exception:
        tracked = set()
    if not tracked:
        print("  (not a git checkout, so tracked/untracked cannot be compared)")
        return 0

    # Keys grouped by first word, so the heading-prefix arm can be reached
    # without scanning every indexed heading for every reference.
    by_first: dict[str, set[str]] = {}
    for key in origin:
        by_first.setdefault(key.split(" ", 1)[0], set()).add(key)

    def providers(name: str) -> set[str]:
        """Files whose heading satisfies `name`, per this linter's `resolves`.

        The candidate set is derived from the three arms the linter implements
        so the search is not a full scan, then each candidate is checked with
        `resolves` itself rather than re-judged here. An earlier version of
        this helper implemented the exact and heading-prefix arms and omitted
        the word-prefix backoff, so a reference resolving through the backoff
        was attributed to the wrong file. That is the reimplementation mistake
        this module's header warns about, made inside the linter rather than
        outside it.
        """
        forms = candidates(name)
        words = forms[-1].split() if forms else []

        cands: set[str] = set(forms)
        for f in forms:
            first = f.split(" ", 1)[0]
            cands |= {k for k in by_first.get(first, set()) if k.startswith(f + " ")}
        for cut in range(len(words) - 1, 1, -1):
            prefix = " ".join(words[:cut])
            cands.add(prefix)
            cands |= origin.get(prefix, set())

        hits: set[str] = set()
        for k in cands:
            if k in origin and resolves(name, {k}):
                hits |= origin[k]
        return hits

    numbers = project_rfc_numbers()
    local_only: dict[tuple[str, str], set[str]] = {}
    inside = 0
    for path in sorted(RFC_ROOT.rglob("*.md")):
        rel = str(path.relative_to(ROOT))
        for line in path.read_text(encoding="utf-8").splitlines():
            refs = [(normalize(a), True) for a in ANCHOR.findall(line)]
            if any(n in numbers for n in PROJECT_RFC_CITATION.findall(line)):
                refs += [(raw, False) for raw in NUMBERED_ANCHOR.findall(line)]
            for name, normalised in refs:
                if not name or not is_section_anchor(name):
                    continue
                prov = providers(name)
                if not prov:
                    continue  # reported as a dangling finding instead
                if prov <= tracked:
                    inside += 1
                else:
                    key = (rel, name if normalised else f"{name} (numeric)")
                    local_only.setdefault(key, set()).update(
                        p.rsplit("/", 1)[-1] for p in prov - tracked
                    )

    named = {k: v for k, v in local_only.items() if not k[1].endswith("(numeric)")}
    numeric = {k: v for k, v in local_only.items() if k[1].endswith("(numeric)")}

    print(f"\ncorpus report (reporting only; findings and exit code unchanged)")
    print(f"  references resolving inside the tracked tree    : {inside}")
    print(f"  resolving ONLY in untracked files, named sections: {len(named)}")
    print(f"  resolving ONLY in untracked files, bare numbers : {len(numeric)}")
    if named:
        print()
        print("  Named sections are the meaningful group: a section a reader is told")
        print("  to consult, which exists only in a file this checkout does not track.")
        print("  Bare numbers are a weak match by construction: any heading")
        print("  beginning with that number satisfies them. Counted, not called")
        print("  findings.")
        for (f, n), where in sorted(named.items()):
            print(f"  §{n}")
            print(f"      cited in {f}")
            shown = sorted(where)[:3]
            more = f" (+{len(where) - 3} more files)" if len(where) > 3 else ""
            print(f"      found only in {', '.join(shown)}{more}")
    return 0




if __name__ == "__main__":
    sys.exit(main())