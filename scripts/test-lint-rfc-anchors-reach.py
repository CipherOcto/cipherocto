#!/usr/bin/env python3
"""Named-file reach test for the anchor linter's widened capture and counts.

A gate that cannot fail is not a gate. This test plants a dangling multi-word
reference containing a lowercase connector in a scratch document, runs the
linter at the scratch root, and asserts the linter reports the file by name;
then removes the plant and asserts the run is clean.

It also pins the numbered-reference behaviour and the three summary counters:
a bare `§4.1` resolves against a numbered heading when the line cites a
project RFC, and a numeric reference on a line that cites no project RFC is
counted as unchecked rather than verified or clean.

Run: python3 scripts/test-lint-rfc-anchors-reach.py
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINTER = ROOT / "scripts" / "lint-rfc-anchors.py"


def write_corpus(root: Path, mission_text: str, numbered: bool = True) -> None:
    (root / "rfcs").mkdir(parents=True, exist_ok=True)
    (root / "missions").mkdir(parents=True, exist_ok=True)
    heading = "## 4.1 Key Derivation Function\n" if numbered else ""
    (root / "rfcs" / "0001-a.md").write_text(
        "# RFC-0001 Sample\n\n"
        "## Extension over enumeration\n\n"
        + heading
        + "text\n",
        encoding="utf-8",
    )
    (root / "missions" / "m.md").write_text(mission_text, encoding="utf-8")


def run_linter(root: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            sys.executable,
            str(LINTER),
            "--root",
            str(root),
            "--baseline",
            str(root / "baseline.txt"),
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def counters(output: str) -> dict[str, int]:
    match = re.search(
        r"references: verified=(\d+) unresolved=(\d+) unchecked=(\d+)", output
    )
    if not match:
        raise AssertionError(f"summary counters missing from output:\n{output}")
    return {
        "verified": int(match.group(1)),
        "unresolved": int(match.group(2)),
        "unchecked": int(match.group(3)),
    }


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="anchor-reach-") as tmp:
        root = Path(tmp)
        clean = (
            "# Mission\n\n"
            "See §Extension over enumeration and §C1 for the rule.\n"
        )
        write_corpus(root, clean)

        clean_run = run_linter(root)
        if clean_run.returncode != 0:
            print(f"FAIL: clean scratch corpus failed:\n{clean_run.stdout}\n{clean_run.stderr}")
            return 1
        clean_counts = counters(clean_run.stdout)
        assert clean_counts["verified"] >= 1, clean_run.stdout
        assert clean_counts["unresolved"] == 0, clean_run.stdout
        assert clean_counts["unchecked"] == 1, clean_run.stdout

        planted = (
            "# Mission\n\n"
            "See §Extension over enumeration and §Extension over the phantom heading.\n"
        )
        write_corpus(root, planted)
        planted_run = run_linter(root)
        if planted_run.returncode == 0:
            print("FAIL: the linter passed on a planted dangling multi-word reference")
            return 1
        if "missions/m.md:" not in planted_run.stdout:
            print(f"FAIL: the linter did not name the planted file:\n{planted_run.stdout}")
            return 1
        if "extension over the phantom" not in planted_run.stdout:
            print(f"FAIL: the linter did not report the planted anchor:\n{planted_run.stdout}")
            return 1

        # Remove the plant: the same scratch file must now pass.
        write_corpus(root, clean)
        removed_run = run_linter(root)
        if removed_run.returncode != 0:
            print(f"FAIL: the linter still failed after the plant was removed:\n{removed_run.stdout}")
            return 1

        # A bare numbered reference resolves against a numbered heading and is
        # checked when the line cites a project RFC; it is unchecked when the
        # line cites none, and it fails when the heading is absent.
        numbered_clean = "# Mission\n\nRFC-0001 §4.1 is the rule.\n"
        write_corpus(root, numbered_clean)
        numbered_run = run_linter(root)
        if numbered_run.returncode != 0:
            print(f"FAIL: numbered reference did not resolve:\n{numbered_run.stdout}")
            return 1
        numbered_counts = counters(numbered_run.stdout)
        assert numbered_counts["verified"] == 1, numbered_run.stdout

        write_corpus(root, numbered_clean, numbered=False)
        missing_run = run_linter(root)
        if missing_run.returncode == 0:
            print("FAIL: numbered reference passed against an absent heading")
            return 1
        if "4.1" not in missing_run.stdout:
            print(f"FAIL: numbered finding not named:\n{missing_run.stdout}")
            return 1

        unscoped = "# Mission\n\nSee §4.1 in an external specification.\n"
        write_corpus(root, unscoped, numbered=False)
        unscoped_run = run_linter(root)
        if unscoped_run.returncode != 0:
            print(f"FAIL: unscoped numeric reference failed instead of checking unchecked:\n{unscoped_run.stdout}")
            return 1
        unscoped_counts = counters(unscoped_run.stdout)
        assert unscoped_counts["unchecked"] >= 1, unscoped_run.stdout
        assert unscoped_counts["verified"] == 0, unscoped_run.stdout

    print("anchor reach test: ok (plant reported by file, removed clean, numbered verified and unchecked separated)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
