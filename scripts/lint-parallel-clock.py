#!/usr/bin/env python3
"""Lint for a **parallel clock abstraction** outside the canonical home.

`crates/octo-time` is the canonical home for clock, epoch and finality. It
got there the hard way: the tree carried **three** hand-rolled wall-clock
traits (`octo-cap-macaroon`, `octo-protocol`, `octo-governance`) plus a
re-export path through `quota-router-storage`, so a reader asking "what is
a clock here" had to know which crate it happened to live in. Each of the
three was identical to the others and each drifted independently.

A convention that was violated three times needs enforcement rather than
another paragraph in a module doc. This gate is that enforcement. It
reports two things, and both are measured rather than asserted:

1. **A trait that reads wall-clock time, declared outside `octo-time`.**
   Detected by shape, not by name: a trait declaring a parameterless
   method whose name reads as "the time now" and whose return type is an
   integer. Naming the trait `Clock` or `WallClock` or `TimeSource` all
   fail this gate; so does an unnamed one that reads the clock.

2. **A re-export of the canonical clock types from another crate.** The
   trait is one trait either way, but a second import path is what made
   `quota_router_storage::Clock` and `octo_cap_macaroon::Clock` mean the
   same thing while looking like two.

What is deliberately NOT reported:

- **A direct `SystemTime::now()` call.** That is a real and separate
  question — the tree has hundreds of them, some of which are legitimately
  not an abstraction concern (measuring an elapsed duration, seeding an
  RNG). Folding them into this gate would bury the parallel-abstraction
  signal under an unrelated backlog, and the two want different fixes.
- **Anything inside `crates/octo-time`.** The canonical home declares the
  trait; that is what makes it the home.

The baseline is EMPTY for all three rules, because the tree has been
cleaned: the gate is green today and fails on the first new parallel
clock. The 38 named helpers it found were folded onto the canonical clock
and the baseline was shrunk to nothing. A baseline entry may only shrink,
and a stale entry FAILS, so an entry cannot be left behind to silently
absorb a future finding.

Run: python3 scripts/lint-parallel-clock.py [--root ROOT] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "lint-parallel-clock-baseline.txt"

# The canonical home. Everything it declares is the point.
CANONICAL_CRATE = "octo-time"

# A method that reads as "what time is it now", taking only `&self` and
# returning an integer. The integer return type is what keeps this honest:
# a monotonic `Instant` or a `Duration` is a different question, and a
# wall clock in unix units is always an integer.
TIME_METHOD = re.compile(
    r"^\s*fn\s+"
    r"(now|now_unix|now_unix_ms|now_unix_secs|unix_millis|unix_secs|unix_ms|"
    r"try_unix_millis|unix_nanos|current_unix\w*)"
    r"\s*\(\s*&?\s*self\s*\)\s*->\s*(u64|i64|u32|i32|Option<u64>)\b"
)

TRAIT_DECL = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?trait\s+(\w+)")

# Rule 3. A free function whose NAME says it answers "what time is it" and
# whose BODY reads the operating system clock.
#
# This is the lesser form of the same defect, and it is why a survey was run
# before deciding to gate it: the tree has 269 direct `SystemTime::now()`
# calls, and they are not one population. Most are inline reads in adapters,
# rate limiters and storage rows, some measure an elapsed duration, some seed
# an RNG, 32 are in test files and 24 are comments. A gate over all of them
# would either over-report or need an exemption list longer than the rule.
#
# What IS the same defect as a parallel trait is a NAMED helper: a function
# called `now_unix`, `epoch_millis` or `unix_secs_now` that reads the clock
# itself. That is a second place a caller can ask what time it is, and it
# drifts the same way the three traits did. The name is what makes it a
# finding — an inline read has no name to answer to, a helper does.
#
# A helper that DELEGATES to the canonical clock is not a finding: it reads
# the operating system in exactly one place, which is the whole point. That
# is how `octo-whatsapp`'s helpers were fixed.
HELPER_FN = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+"
    r"((?:now|now_\w+|\w+_now|\w*unix_now\w*|current_unix\w*|unix_millis|"
    r"epoch_millis|now_ms|unix_secs_now|format_rfc3339_now))"
    r"\s*\("
)
OS_CLOCK = re.compile(r"SystemTime::now\(\)")

# The canonical clock's type names, re-exported from somewhere that is not
# the canonical crate.
CLOCK_TYPES = r"(?:WallClock|SystemClock|FixedClock|ManualClock|Clock)"
REEXPORT = re.compile(r"^\s*pub\s+use\s+([^;]*\b" + CLOCK_TYPES + r"\b[^;]*);")
CANONICAL_SOURCE = re.compile(r"\bocto_time\b")


def scan(root: Path) -> list[str]:
    """Return one `path:line: reason` string per finding, sorted."""
    findings: list[str] = []
    crates = root / "crates"
    if not crates.is_dir():
        return findings

    for path in sorted(crates.rglob("*.rs")):
        try:
            relative = path.relative_to(root)
        except ValueError:  # pragma: no cover - defensive
            continue
        parts = relative.parts
        if len(parts) > 1 and parts[1] == CANONICAL_CRATE:
            continue
        # An integration-test file is a fixture, not a substrate.
        if "tests" in parts:
            continue

        text = path.read_text(encoding="utf-8", errors="replace")
        lines = text.split("\n")

        # Rule 1: a trait that reads wall-clock time.
        open_trait: tuple[str, int] | None = None
        for index, line in enumerate(lines):
            declaration = TRAIT_DECL.match(line)
            if declaration:
                open_trait = (declaration.group(1), index + 1)
                continue
            if open_trait is not None and line.strip() == "}":
                open_trait = None
                continue
            if open_trait is not None and TIME_METHOD.match(line):
                name, at = open_trait
                findings.append(
                    f"{relative}:{at}: trait `{name}` declares a wall-clock "
                    f"method outside {CANONICAL_CRATE}"
                )
                # One finding per trait is enough; the reader does not need
                # the same trait reported once per method.
                open_trait = None

        # Rule 3: a named wall-clock helper that reads the OS clock itself.
        # Test scope is excluded: a test that reads the clock is a fixture, not
        # a second answer to "what time is it" that a caller can depend on.
        test_lines: set[int] = set()
        for index, line in enumerate(lines):
            if line.strip() != "#[cfg(test)]":
                continue
            for follow in range(index + 1, min(index + 4, len(lines))):
                if "mod " in lines[follow] and lines[follow].rstrip().endswith("{"):
                    indent = len(lines[follow]) - len(lines[follow].lstrip())
                    for close in range(follow + 1, len(lines)):
                        if lines[close].strip() == "}" and (
                            len(lines[close]) - len(lines[close].lstrip())
                        ) == indent:
                            test_lines.update(range(follow, close + 1))
                            break
                    break

        for index, line in enumerate(lines):
            if index in test_lines:
                continue
            match = HELPER_FN.match(line)
            if not match:
                continue
            indent = len(line) - len(line.lstrip())
            body: list[str] = []
            for follow in lines[index + 1 : index + 40]:
                stripped = follow.strip()
                if stripped == "}" and (len(follow) - len(follow.lstrip())) == indent:
                    break
                body.append(follow)
            if any(OS_CLOCK.search(b) for b in body):
                findings.append(
                    f"{relative}:{index + 1}: fn `{match.group(1)}` is a named "
                    f"wall-clock helper that reads the OS clock outside "
                    f"{CANONICAL_CRATE}"
                )

        # Rule 2: a second import path for the canonical clock.
        for index, line in enumerate(lines):
            match = REEXPORT.match(line)
            if match and not CANONICAL_SOURCE.search(match.group(1)):
                findings.append(
                    f"{relative}:{index + 1}: re-exports a clock type from "
                    f"outside {CANONICAL_CRATE}"
                )

    return sorted(findings)


def read_baseline(path: Path) -> set[str]:
    if not path.exists():
        return set()
    return {line for line in path.read_text(encoding="utf-8").split("\n") if line.strip()}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(ROOT), help="repository root to scan")
    parser.add_argument("--baseline", default=None, help="baseline file to read and write")
    parser.add_argument(
        "--write-baseline",
        action="store_true",
        help="rewrite the baseline from current findings",
    )
    args = parser.parse_args()

    root = Path(args.root).resolve()
    baseline_path = Path(args.baseline) if args.baseline else BASELINE_PATH

    findings = scan(root)
    found = set(findings)

    if args.write_baseline:
        baseline_path.write_text(
            "".join(f"{line}\n" for line in findings), encoding="utf-8"
        )
        print(f"baseline written: {len(findings)} finding(s) -> {baseline_path}")
        return 0

    baselined = read_baseline(baseline_path)
    new = sorted(found - baselined)
    stale = sorted(baselined - found)

    print(f"scanned:      {root / 'crates'}")
    print(f"finding(s):   {len(findings)}")
    print(f"baselined:    {len(found & baselined)} of {len(findings)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if new:
        print("\nNEW parallel clock abstraction(s):")
        for line in new:
            print(f"  {line}")
        print(
            "\nA clock abstraction outside "
            f"`crates/{CANONICAL_CRATE}` is a second answer to a question the\n"
            "tree already answers once. Use `octo_time::wall::WallClock`."
        )

    if stale:
        print("\nSTALE baseline entries (the finding is gone; shrink the baseline):")
        for line in stale:
            print(f"  {line}")

    if new or stale:
        return 1

    print("\nno parallel clock abstractions.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
