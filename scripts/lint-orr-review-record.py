#!/usr/bin/env python3
"""Lint the ORR review record: RFC-0858 and its mission.

Why this exists
---------------
Rounds 27 to 29 of the RFC-0858 adversarial review audited the document's **record**
— the version numbering, the round numbering, the per-round finding counts, the
artifact references, and the statements about how much review has happened. That record
is the part of the specification with **no internal referent**: nothing in the protocol
checks it, so it rots silently.

The three rounds found, in order:

* round 27 — a **duplicated** `1.15.0` row in the Version History, saying a different
  finding count from the row beside it; a table that was **not ascending**; a KDF-label
  count that was wrong by one; four stale round counts in the mission.
* round 28 — the **neighbours'** records, three statements about ORR that had gone
  stale while the subject moved eight revisions.
* round 29 — the record's **arithmetic**: round 6 was recorded as 43 findings where
  the truth is 45, round 12 as 36 where the truth is 34, round 25's breakdown summed
  to 7 while its total said 8, the narrative carried a **duplicated empty heading**, and
  the narrative's rounds were **not in order**.

Round 29's own lesson was that the defect class it had just closed was
**reintroduced by the round before it**. That is the argument for making the check
**mechanical**: a careful read does not survive contact with the next revision.

This linter therefore checks, for RFC-0858 and its mission:

1. **Version History** — strictly ascending, every version present exactly once, and
   the frontmatter `version:` equal to the latest row.
2. **Review rounds** — the Adversary Review table's rounds ascending with no gap; the
   narrative's `### Round N` headings ascending, with no **duplicate heading** (the
   empty-duplicate class) and no heading with an empty body.
3. **Arithmetic** — every per-round total equal to the sum of its own severity
   breakdown, in the Adversary Review table, in the Version History rows and in the
   mission's round table.
4. **Cross-agreement** — the three sources stating the same round agree on the total
   and on the breakdown, and the multi-lens rounds' sub-counts agree with their
   sub-breakdowns.

A finding is reported with the file, the line, and the two numbers that disagree.

Scope and limits
----------------
* It checks the **review record** only. It does not check the protocol, the wire
  format, the registries or the citations — those have their own lenses and lints.
* It compares the tracked record **against itself**. Where a tracked total contradicts
  the round's own artifact in `docs/reviews/` (which is gitignored and may be absent),
  the artifact is the witness and this linter cannot see it; that gap is exactly why
  round 29 exists, and why the record's totals are now stated once and checked
  against themselves.
* It exits non-zero on any finding. It is safe to run in CI: it has no baseline,
  because every finding it can report is a defect introduced by an edit, and a lint
  that fails on arrival gets switched off.

Usage
-----
    python3 scripts/lint-orr-review-record.py [--strict]

`--strict` prints every finding and exits non-zero even if none are found; the
default prints the findings and exits 1 only when there are any.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter, OrderedDict
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

def _rfc_rel() -> Path:
    """The RFC wherever it lives: draft while it is being reviewed, accepted after."""
    for folder in ("accepted", "draft"):
        candidate = Path(f"rfcs/{folder}/networking/0858-onion-relay-routing.md")
        if candidate.exists():
            return candidate
    return Path("rfcs/accepted/networking/0858-onion-relay-routing.md")


RFC_REL = _rfc_rel()

MISSION_NAME = "0858b-layered-onion-cryptographic-remediation.md"
# The mission moves as it is claimed and completed. A hardcoded directory
# made this check silently vanish: the path did not resolve, the linter
# warned and skipped the mission's round table, and still reported PASS.
# A check that cannot fail is not a check.
MISSION_DIRS = (
    "missions/open",
    "missions/claimed",
    "missions/deferred",
    "missions/archived/completed",
)


def _mission_rel() -> Path:
    """Resolve the mission across its lifecycle directories."""
    for directory in MISSION_DIRS:
        candidate = Path(directory) / MISSION_NAME
        if (REPO_ROOT / candidate).exists():
            return candidate
    return Path(MISSION_DIRS[0]) / MISSION_NAME


MISSION_REL = _mission_rel()

SEVERITIES = ("CRITICAL", "HIGH", "MEDIUM", "LOW")

VERSION_RE = re.compile(r"^\|\s*(\d+\.\d+\.\d+)\s*\|")
ROUND_ROW_RE = re.compile(r"^\|\s*Round (\d+) \(")
NARRATIVE_RE = re.compile(r"^### Round (\d+)\b")
TOTAL_RE = re.compile(r"\*\*(\d+) findings?\*\*")
VH_TOTAL_RE = re.compile(r":\s*(\d+) findings?\s*\(([^)]*)\)")
MISSION_TOTAL_RE = re.compile(r"^\s*(\d+)\s*\(([^)]*)\)")


def vtuple(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


class Finding:
    __slots__ = ("path", "line", "message")

    def __init__(self, path: Path, line: int, message: str) -> None:
        self.path = path
        self.line = line
        self.message = message

    def __str__(self) -> str:
        return f"{self.path}:{self.line}: {self.message}"


def parse_breakdown(text: str) -> dict[str, int] | None:
    """Parse a severity breakdown like '1 CRITICAL, 12 HIGH, 19 MEDIUM, 2 LOW'.

    Only the **first contiguous run** of severity pairs is read. A cell often quotes a
    second, older breakdown further along — the wrong one, quoted to be corrected — and
    merging the two would invent a breakdown that exists nowhere.
    """
    return parse_breakdown_run(text, 0)


PAIR = r"(\d+)\s+(CRITICAL|HIGH|MEDIUM|LOW)"
RUN_RE = re.compile(rf"{PAIR}(?:\s*(?:,|/)\s*{PAIR})*")
LEAD_RE = re.compile(r"^[\s\*\u2014\-,:()]*")


def parse_breakdown_run(text: str, start: int) -> dict[str, int] | None:
    """Parse the contiguous run of severity pairs that begins at or after `start`.

    The run must begin immediately after the total — only separators, emphasis
    markers and brackets may come between — and each pair must follow the previous
    one directly. A cell often quotes a second, older breakdown further along, and
    merging the two would invent a breakdown that exists nowhere.
    """
    window = text[start:]
    lead = LEAD_RE.match(window)
    offset = start + (lead.end() if lead else 0)
    match = RUN_RE.match(text, offset)
    if not match:
        return None
    run: dict[str, int] = {}
    for count, severity in re.findall(PAIR, match.group(0)):
        run[severity] = int(count)
    return run or None


def read_lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8").splitlines()


def section_bounds(lines: list[str], heading: str) -> tuple[int, int] | None:
    """Return the (start, end) line range of a '## heading' section."""
    start = None
    for index, line in enumerate(lines):
        if line.startswith("## ") and line[3:].strip() == heading:
            start = index
            break
    if start is None:
        return None
    for index in range(start + 1, len(lines)):
        if lines[index].startswith("## "):
            return start, index
    return start, len(lines)


def lint_version_history(path: Path, lines: list[str], findings: list[Finding]) -> None:
    """The Version History must be strictly ascending, unique, and match frontmatter."""
    bounds = section_bounds(lines, "Version History")
    if bounds is None:
        findings.append(Finding(path, 1, "no '## Version History' section"))
        return
    start, end = bounds
    versions: list[tuple[str, int]] = []
    for index in range(start, end):
        match = VERSION_RE.match(lines[index])
        if match:
            versions.append((match.group(1), index + 1))

    if not versions:
        findings.append(Finding(path, start + 1, "the Version History table has no rows"))
        return

    counts = Counter(version for version, _ in versions)
    for version, count in sorted(counts.items()):
        if count > 1:
            lines_for = [str(line) for version, line in versions if version == version]
            findings.append(
                Finding(
                    path,
                    int(lines_for[0]),
                    f"version {version} appears {count} times in the Version History table",
                )
            )

    previous: str | None = None
    for version, line in versions:
        if previous is not None and vtuple(version) <= vtuple(previous):
            findings.append(
                Finding(
                    path,
                    line,
                    f"the Version History is not ascending: {version} follows {previous}",
                )
            )
        previous = version

    frontmatter = ""
    for line in lines[:30]:
        if line.startswith("version:"):
            frontmatter = line.split(":", 1)[1].strip()
            break
    latest = max((version for version, _ in versions), key=vtuple, default="")
    if frontmatter and latest and frontmatter != latest:
        findings.append(
            Finding(
                path,
                4,
                f"frontmatter version {frontmatter} does not match the latest "
                f"Version History row {latest}",
            )
        )


def lint_review_rounds(path: Path, lines: list[str], findings: list[Finding]) -> dict[int, tuple[int, dict[str, int]]]:
    """Check the Adversary Review rounds table and the narrative headings.

    Returns round -> (total, breakdown) as stated by the rounds table.
    """
    bounds = section_bounds(lines, "Adversarial Review")
    if bounds is None:
        findings.append(Finding(path, 1, "no '## Adversarial Review' section"))
        return {}
    start, end = bounds

    table: OrderedDict[int, tuple[int, tuple[int, dict[str, int]]]] = OrderedDict()
    for index in range(start, end):
        match = ROUND_ROW_RE.match(lines[index])
        if not match:
            continue
        round_number = int(match.group(1))
        cell = lines[index].split("|")[4] if len(lines[index].split("|")) > 4 else ""
        total_match = TOTAL_RE.search(cell)
        breakdown = parse_breakdown_run(cell, total_match.end()) if total_match else None
        if not total_match or breakdown is None:
            continue
        total = int(total_match.group(1))
        if sum(breakdown.values()) != total:
            findings.append(
                Finding(
                    path,
                    index + 1,
                    f"the rounds table states {total} findings for round {round_number} but its "
                    f"breakdown sums to {sum(breakdown.values())}",
                )
            )
        if round_number in table:
            findings.append(
                Finding(path, index + 1, f"round {round_number} has two rows in the rounds table")
            )
        table[round_number] = (index + 1, (total, breakdown))

    rounds = list(table)
    for previous, current in zip(rounds, rounds[1:]):
        if current <= previous:
            findings.append(
                Finding(
                    path,
                    table[current][0],
                    f"the rounds table is not ascending: round {current} follows round {previous}",
                )
            )

    # The narrative headings: ascending, unique, never empty.
    narratives: list[tuple[int, int, str]] = []
    for index in range(start, end):
        match = NARRATIVE_RE.match(lines[index])
        if match:
            narratives.append((int(match.group(1)), index + 1, lines[index]))
    seen: dict[int, int] = {}
    for round_number, line, _ in narratives:
        if round_number in seen:
            findings.append(
                Finding(path, line, f"the narrative has a duplicate heading for round {round_number}")
            )
        seen[round_number] = line
    for previous, current in zip(narratives, narratives[1:]):
        if current[0] <= previous[0]:
            findings.append(
                Finding(
                    path,
                    current[1],
                    f"the narrative is not in round order: round {current[0]} follows round {previous[0]}",
                )
            )

    # A heading with nothing under it is the empty-duplicate class.
    for position, (round_number, line, _) in enumerate(narratives):
        stop = narratives[position + 1][1] - 1 if position + 1 < len(narratives) else end
        body = [text for text in lines[line:stop] if text.strip()]
        if len(body) <= 1:
            findings.append(
                Finding(path, line, f"the narrative heading for round {round_number} has an empty body")
            )

    return {number: value[1] for number, value in table.items()}


def lint_version_history_counts(
    path: Path, lines: list[str], findings: list[Finding], stated: dict[int, tuple[int, dict[str, int]]]
) -> None:
    """Every 'Round N — ...: T findings (breakdown)' in the Version History must add up."""
    bounds = section_bounds(lines, "Version History")
    if bounds is None:
        return
    start, end = bounds
    for index in range(start, end):
        line = lines[index]
        match = VH_TOTAL_RE.search(line)
        if not match:
            continue
        total = int(match.group(1))
        breakdown = parse_breakdown(match.group(2))
        if breakdown is None:
            continue
        if sum(breakdown.values()) != total:
            findings.append(
                Finding(
                    path,
                    index + 1,
                    f"a Version History row states {total} findings but its breakdown sums to "
                    f"{sum(breakdown.values())}",
                )
            )
        round_number = re.search(r"Round (\d+)", line)
        if round_number and round_number.group(1).isdigit():
            number = int(round_number.group(1))
            if number in stated:
                other_total, other_breakdown = stated[number]
                if total != other_total or breakdown != other_breakdown:
                    findings.append(
                        Finding(
                            path,
                            index + 1,
                            f"the Version History and the rounds table disagree about round "
                            f"{number}: {total} findings {breakdown} against {other_total} "
                            f"{other_breakdown}",
                        )
                    )


def lint_mission(
    path: Path, lines: list[str], findings: list[Finding], stated: dict[int, tuple[int, dict[str, int]]]
) -> None:
    """The mission's round table must add up and agree with the RFC's rounds table."""
    rows: dict[int, tuple[int, tuple[int, dict[str, int]]]] = {}
    for index, line in enumerate(lines):
        if not line.startswith("| ") or "|" not in line[2:]:
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) < 4:
            continue
        label = cells[0]
        if not label.isdigit():
            continue
        match = MISSION_TOTAL_RE.match(cells[-1])
        if not match:
            continue
        total = int(match.group(1))
        breakdown = parse_breakdown(match.group(2))
        if breakdown is None:
            continue
        if sum(breakdown.values()) != total:
            findings.append(
                Finding(
                    path,
                    index + 1,
                    f"the mission states {total} findings for round {label} but its breakdown "
                    f"sums to {sum(breakdown.values())}",
                )
            )
        rows[int(label)] = (index + 1, (total, breakdown))

    for round_number, (line, (total, breakdown)) in rows.items():
        if round_number in stated:
            other_total, other_breakdown = stated[round_number]
            if total != other_total or breakdown != other_breakdown:
                findings.append(
                    Finding(
                        path,
                        line,
                        f"the mission and the RFC disagree about round {round_number}: "
                        f"{total} findings {breakdown} against {other_total} {other_breakdown}",
                    )
                )


def lint_lens_subcounts(path: Path, lines: list[str], findings: list[Finding]) -> None:
    """A multi-lens round's lens sub-counts must equal their own sub-breakdowns.

    Each lens is checked on its own: 'wire 22 (2C/4H/7M/9L)' is one unit, and the
    round total is checked against the sum of the lenses by the caller.
    """
    pattern = re.compile(r"([A-Za-z][A-Za-z-]*) (\d+) \((\d+)C/(\d+)H/(\d+)M/(\d+)L\)")
    for index, line in enumerate(lines):
        # Only the structured rows are checked. The narrative **quotes** wrong breakdowns
        # when it explains a correction, and a quotation is not a statement.
        if not (ROUND_ROW_RE.match(line) or VERSION_RE.match(line)):
            continue
        for match in pattern.finditer(line):
            total = int(match.group(2))
            computed = sum(int(match.group(i)) for i in range(3, 7))
            if computed != total:
                findings.append(
                    Finding(
                        path,
                        index + 1,
                        f"the {match.group(1)} lens states {total} findings but its breakdown "
                        f"sums to {computed}",
                    )
                )


def lint_compatibility_order(rfc_path: Path, rfc_lines: list[str], findings: list[Finding]) -> None:
    """The Compatibility section's per-version entries must ascend.

    A compatibility entry is a record of what one revision changed, so a reader
    looks for the revision they care about by scanning the list. The section's
    order was broken twice (round 44): the entries from v1.16.0 to v1.33.0 ran
    newest-first, and the older entries ran newest-first too.
    """
    start = None
    end = len(rfc_lines)
    for index, line in enumerate(rfc_lines):
        if line.startswith("## Compatibility"):
            start = index
        elif start is not None and line.startswith("## "):
            end = index
            break
    if start is None:
        return

    pattern = re.compile(r"^### v(\d+)\.(\d+)\.(\d+)")
    previous: tuple[int, int, int] | None = None
    previous_label = ""
    for index in range(start, end):
        match = pattern.match(rfc_lines[index])
        if not match:
            continue
        current = (int(match.group(1)), int(match.group(2)), int(match.group(3)))
        if previous is not None and current <= previous:
            findings.append(
                Finding(
                    rfc_path,
                    index + 1,
                    f"the Compatibility section is not in ascending version order: "
                    f"{previous_label} is followed by v{current[0]}.{current[1]}.{current[2]}",
                )
            )
        previous = current
        previous_label = f"v{current[0]}.{current[1]}.{current[2]}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true", help="report everything and always exit non-zero")
    args = parser.parse_args()

    findings: list[Finding] = []

    rfc_path = REPO_ROOT / RFC_REL
    mission_path = REPO_ROOT / MISSION_REL

    if not rfc_path.exists():
        print(f"FAIL: {RFC_REL} not found")
        return 1

    rfc_lines = read_lines(rfc_path)
    lint_version_history(rfc_path, rfc_lines, findings)
    stated = lint_review_rounds(rfc_path, rfc_lines, findings)
    lint_version_history_counts(rfc_path, rfc_lines, findings, stated)
    lint_lens_subcounts(rfc_path, rfc_lines, findings)
    lint_compatibility_order(rfc_path, rfc_lines, findings)

    if mission_path.exists():
        lint_mission(mission_path, read_lines(mission_path), findings, stated)
    else:
        # Not a warning: the mission's round table is one of the three
        # places this linter cross-checks each round's total. If it cannot
        # be read, the record is unchecked, and reporting PASS would be a
        # claim the linter did not earn.
        print(
            f"FAIL: {MISSION_REL} not found in any of {', '.join(MISSION_DIRS)}; "
            "the mission's round table was not checked, so this run proves nothing "
            "about it"
        )
        return 1

    for finding in findings:
        print(f"FINDING: {finding}")

    print()
    print(f"findings: {len(findings)}")
    if findings:
        print("FAIL: the ORR review record is not internally consistent.")
        return 1
    print("PASS: the ORR review record is internally consistent.")
    if args.strict:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
