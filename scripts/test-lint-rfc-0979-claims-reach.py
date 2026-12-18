#!/usr/bin/env python3
"""Named-file reach test for the RFC-0979 claim gate's severity floor.

A gate that cannot fail is not a gate, and a gate that cannot find a real
finding is not a floor. This test drives `severity_floor()` over scratch
review artifacts and asserts both directions:

- A findings table is a table whose header names a `Severity` column. A real
  unanchored HIGH row in one fails and is named by file; a clean anchored HIGH
  row is counted.
- A counts table headed with bare severity words is not graded, and neither
  the header nor the body of a deduplication or lens-verdict table is a
  finding, so neither fails the floor nor inflates the count.
- A Substantive row whose prose uses ordinary words the old bare-word
  signatures matched (`absent`, `author`, `wording`, `prose`, `formatted`,
  `whitespace`, `spellings`, `template`) is counted, not demoted to meta or
  sweep.
- A HIGH row that GENUINELY claims a missing required section is still meta
  and still fails; a HIGH row that genuinely claims an author field or a
  handle is still sweep and still fails. Those are the reach assertions that
  keep a zero from meaning the classifier stopped matching.

Finally, when the round-1 and round-2 review artifacts are present locally
(`docs/reviews/` is gitignored, so a clean checkout has neither), it measures
the floor on those two named files and asserts the count is 0 CRITICAL and
10 HIGH, not the 18 the old bare-cell match reported. When the artifacts are
absent the measurement is reported as null, never as a pass.

Run: python3 scripts/test-lint-rfc-0979-claims-reach.py
"""

from __future__ import annotations

import importlib.util
import io
import re
import sys
import tempfile
from contextlib import redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GATE = ROOT / "scripts" / "lint-rfc-0979-claims.py"
R1 = ROOT / "docs/reviews/2026-12-11-new-drafts-adversarial-review-r1.md"
R2 = ROOT / "docs/reviews/2026-12-11-new-drafts-adversarial-review-r2.md"

COUNT = re.compile(r"(\d+) CRITICAL and (\d+) HIGH counted")
EXCLUDED = re.compile(r"(\d+) sweep and (\d+) meta rows excluded")


def load_gate():
    spec = importlib.util.spec_from_file_location("lint_rfc_0979_claims", GATE)
    if spec is None or spec.loader is None:
        raise AssertionError(f"could not load {GATE}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def measure(gate, sources: list[Path]) -> tuple[object, str]:
    report = gate.Report()
    buffer = io.StringIO()
    with redirect_stdout(buffer):
        gate.severity_floor(report, sources=sources)
    return report, buffer.getvalue()


def counts(output: str) -> tuple[int, int]:
    match = COUNT.search(output)
    if not match:
        raise AssertionError(f"count line missing from output:\n{output}")
    return int(match.group(1)), int(match.group(2))


def write(tmp: Path, name: str, text: str) -> Path:
    path = tmp / name
    path.write_text(text, encoding="utf-8")
    return path


def main() -> int:
    gate = load_gate()
    with tempfile.TemporaryDirectory(prefix="claim-floor-reach-") as raw_tmp:
        tmp = Path(raw_tmp)

        # 1. Reach: a findings table's unanchored HIGH row is found and named,
        # while the anchored HIGH row beside it is counted.
        table = write(
            tmp,
            "findings.md",
            "| ID | Class | Severity | Finding | Anchor |\n"
            "| --- | --- | --- | --- | --- |\n"
            "| X-1 | Substantive | HIGH | The byte layout contradicts `fn derive`. | RFC-0979 §R3 |\n"
            "| X-2 | Substantive | HIGH | This row names no symbol and no section. | none |\n",
        )
        report, output = measure(gate, [table])
        if not any("X-2" in f or table.name in f for f in report.failures):
            print(f"FAIL: unanchored HIGH row was not reported by name:\n{output}\n{report.failures}")
            return 1
        if "names no symbol and no section" not in "\n".join(report.failures):
            print(f"FAIL: the planted unanchored row did not fail the floor:\n{report.failures}")
            return 1
        crit, high = counts(output)
        if (crit, high) != (0, 1):
            print(f"FAIL: expected one counted HIGH beside the failed row, got {crit}/{high}:\n{output}")
            return 1

        # 2. A counts table headed with bare severity words is not findings.
        counts_only = write(
            tmp,
            "counts.md",
            "| RFC | Substantive | HIGH | MEDIUM | Verdict |\n"
            "| --- | --- | --- | --- | --- |\n"
            "| RFC-0979 | 2 | 1 | 1 | FAIL |\n",
        )
        report, output = measure(gate, [counts_only])
        if report.failures:
            print(f"FAIL: a counts table headed with bare severity words failed:\n{report.failures}")
            return 1
        if "no findings rows exist" not in output:
            print(f"FAIL: a counts table was read as findings:\n{output}")
            return 1

        # 3. A deduplication table's body row and a lens-verdict header are not
        # findings even when they hold bare severity words.
        summary = write(
            tmp,
            "summary.md",
            "| Lens | Scope | Verdict | Substantive | HIGH |\n"
            "| --- | --- | --- | --- | --- |\n"
            "| D | conformance | FAIL | 10 | 3 |\n"
            "\n"
            "| Merged ID | Lens B | Lens D | Severity taken | Note |\n"
            "| --- | --- | --- | --- | --- |\n"
            "| R2-0985-01 | S-01 HIGH | M-01 HIGH | HIGH | Both lenses agree |\n"
            "| R2-0979-01 | S-01 HIGH | M-01 HIGH | HIGH | This RFC's own duplicate |\n",
        )
        report, output = measure(gate, [summary])
        if report.failures:
            print(f"FAIL: a summary table body row failed the floor:\n{report.failures}")
            return 1
        if "no findings rows exist" not in output:
            print(f"FAIL: a summary table was read as findings:\n{output}")
            return 1

        # 4. Ordinary vocabulary in a Substantive row is not a meta or sweep
        # claim. Every row is anchored so only the classifier decides.
        vocabulary = write(
            tmp,
            "vocabulary.md",
            "| ID | Class | Severity | Target | Finding | Evidence |\n"
            "| --- | --- | --- | --- | --- | --- |\n"
            "| V-1 | Substantive | HIGH | RFC-0979 §Q1 | Seven labels are absent from the table. | RFC-0979 §Q1 |\n"
            "| V-2 | Substantive | HIGH | RFC-0979 §R3 | The author's intent is recorded; the wording of R3 states it twice. | RFC-0979 §R3 |\n"
            "| V-3 | Substantive | HIGH | RFC-0979 §R5 | The prose says otherwise and the formatted input carries whitespace. | RFC-0979 §R5 |\n"
            "| V-4 | Substantive | HIGH | RFC-0979 §R4 | Two spellings of one closed set, as the template field names them. | RFC-0979 §R4 |\n"
            "| V-5 | Substantive | HIGH | RFC-0979 §R6 | The promotion path section contradicts the digest in `fn derive`. | RFC-0979 §R6 |\n",
        )
        report, output = measure(gate, [vocabulary])
        if report.failures:
            print(f"FAIL: ordinary vocabulary demoted a Substantive row:\n{report.failures}")
            return 1
        crit, high = counts(output)
        if (crit, high) != (0, 5):
            print(f"FAIL: expected all five Substantive HIGH rows counted, got {crit}/{high}:\n{output}")
            return 1

        # 5. Reach: a genuine meta claim is still classified meta and fails.
        meta = write(
            tmp,
            "meta.md",
            "| ID | Class | Severity | Target | Finding | Evidence |\n"
            "| --- | --- | --- | --- | --- | --- |\n"
            "| M-1 | Meta | HIGH | RFC-0984 §Structure | The required section is absent: `## Lifecycle Requirements`. | RFC-0984 §R3 |\n",
        )
        report, output = measure(gate, [meta])
        failures = "\n".join(report.failures)
        if "a HIGH row is meta" not in failures or "absent section" not in failures:
            print(f"FAIL: a genuine meta HIGH row was not excluded:\n{report.failures}")
            return 1
        excluded = EXCLUDED.search(output)
        if not excluded or int(excluded.group(2)) != 1:
            print(f"FAIL: the meta exclusion was not counted:\n{output}")
            return 1

        # 6. Reach: a genuine sweep claim is still classified sweep and fails.
        sweep = write(
            tmp,
            "sweep.md",
            "| ID | Class | Severity | Target | Finding | Evidence |\n"
            "| --- | --- | --- | --- | --- | --- |\n"
            "| W-1 | Sweep | HIGH | RFC-0984 frontmatter | The author field holds @someone instead of a maintainer field. | RFC-0984 frontmatter |\n",
        )
        report, output = measure(gate, [sweep])
        failures = "\n".join(report.failures)
        if "a HIGH row is sweep" not in failures or "author field" not in failures:
            print(f"FAIL: a genuine sweep HIGH row was not excluded:\n{report.failures}")
            return 1
        excluded = EXCLUDED.search(output)
        if not excluded or int(excluded.group(1)) != 1:
            print(f"FAIL: the sweep exclusion was not counted:\n{output}")
            return 1

        # 7. Named-file measurement on the round-2 artifact: the gate counts
        # 10 HIGH over the two artifacts, not 18. Absent locally (gitignored),
        # the measurement is null and is never reported as a pass.
        if R1.exists() and R2.exists():
            report, output = measure(gate, [R1, R2])
            if report.failures:
                print(f"FAIL: the review artifacts failed the floor:\n{report.failures}")
                return 1
            crit, high = counts(output)
            if (crit, high) != (0, 10):
                print(
                    f"FAIL: measured {crit} CRITICAL and {high} HIGH over the "
                    f"review artifacts; the known count is 0 CRITICAL and 10 HIGH "
                    f"(not 18):\n{output}"
                )
                return 1
            print(
                "round-2 artifact measured by name: 0 CRITICAL and 10 HIGH counted, "
                "not 18"
            )
        else:
            print("NOTE: review artifacts absent (docs/reviews is gitignored); "
                  "the round-2 HIGH count is null, not asserted")

    print(
        "claim gate reach test: ok (unanchored HIGH found by name, counts and "
        "summary tables excluded, ordinary vocabulary counted, meta and sweep "
        "classification still reachable)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
