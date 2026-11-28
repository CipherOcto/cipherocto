#!/usr/bin/env python3
"""Lint protocol schemas that carry an **asserted** identity string.

RFC-0975 §Rules (Rule G1) says an identity is derived, never asserted: a
protocol carries an actor's public key, and the boundary derives the
canonical DID from it. RFC-0873 Rule F5 stated the same requirement in
prose, and the tree grew the pattern anyway — which is what a convention
does.

This gate is the enforcement. It scans the crates' **protocol schema
types** for a field that carries a DID **as a string**, and reports the
ones that sit on an **input** type — a request, a command, a query, a
payload, an envelope — because an input type's string is a value the
sender *asserts*. A struct that only *stores* identities is not a finding:
the value it stores was derived at write time, and the artifact's own
migration owns it.

Two mechanisms, deliberately distinct:

- The **exemption list** (`scripts/lint-asserted-identity-exemptions.toml`)
  holds the *permanent* exceptions — the cases the RFCs permit, each with a
  reason and a reviewer. RFC-0975 Rule G6 is the only one the RFCs
  sanction: an envelope's signature-form signer field is a signed artifact
  and cannot be re-signed.
- The **baseline** (`scripts/lint-asserted-identity-baseline.txt`) holds
  the tree's *current* inventory — the sites RFC-0975's missions migrate.
  It shrinks as the migrations land, and it is what makes the gate green
  today while failing on anything **new** from now on.

Scope:
    crates/*/src/**/*.rs

Integration tests live in `crates/*/tests/` and are not protocol schemas;
a test fixture that asserts a DID is a fixture, not a wire format. The
`octo-sync/` workspace member is outside `crates/` and is not scanned.

Usage:
    lint-asserted-identity.py [--write-baseline] [--list-exemptions]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# A struct declaration, with its visibility and generics.
STRUCT = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+([A-Za-z_][A-Za-z0-9_]*)")

# A field declaration inside a struct.
FIELD = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?([a-z_][a-z0-9_]*)\s*:\s*([^,]+),?\s*$"
)

# A derive attribute.
DERIVE = re.compile(r"#\[derive\(([^)]*)\)\]")

# The type names that carry a DID as text rather than as bytes.
STRING_TYPES = (
    "String",
    "&str",
    "&'static str",
    "Cow<str>",
    "Option<String>",
    "Option<&str>",
    "Option<&'static str>",
    "Option<Cow<str>>",
    "Box<str>",
)

# A type whose instances arrive from the outside. The name is the primary
# signal; `Deserialize` is the confirmation, because a wire type is
# deserialized.
INPUT_SUFFIXES = (
    "Request",
    "Command",
    "Query",
    "Input",
    "Inputs",
    "Payload",
    "Envelope",
    "Params",
    "Args",
)

# A field that names an identity.
DID_FIELD = re.compile(r"^(?:did|.*_did)$")


def crates() -> list[Path]:
    """Every crate's `src` tree, in a stable order."""
    out: list[Path] = []
    for crate in sorted((ROOT / "crates").iterdir()):
        src = crate / "src"
        if src.is_dir():
            out.extend(sorted(src.rglob("*.rs")))
    return out


def exemptions() -> tuple[dict[tuple[str, str], str], list[str]]:
    """The reviewed exemption list, keyed by (file, field).

    Returns the exemptions and the malformed ones. An exemption without a
    reason, a reviewer or a review date is **not** an exemption: RFC-0975
    says an exemption without a reviewer is a finding, and a gate that
    accepts one is a gate with a hole in it.
    """
    path = ROOT / "scripts" / "lint-asserted-identity-exemptions.toml"
    if not path.exists():
        return {}, []
    try:
        import tomllib
    except ModuleNotFoundError:  # pragma: no cover - python < 3.11
        return {}, []
    with path.open("rb") as handle:
        data = tomllib.load(handle)
    out: dict[tuple[str, str], str] = {}
    malformed: list[str] = []
    for entry in data.get("exemption", []):
        key = f"{entry.get('file', '?')} :: {entry.get('field', '?')}"
        missing = [
            field
            for field in ("file", "field", "reason", "reviewer", "reviewed_on")
            if not entry.get(field)
        ]
        if missing:
            malformed.append(f"{key} (missing {', '.join(missing)})")
            continue
        out[(entry["file"], entry["field"])] = entry["reason"]
    return out, malformed


def scan(path: Path) -> list[tuple[str, str, str]]:
    """The asserted-identity fields in one file.

    Returns `(struct, field, type)` triples.
    """
    rel = str(path.relative_to(ROOT))
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    except OSError:
        return []
    findings: list[tuple[str, str, str]] = []
    struct_name: str | None = None
    struct_is_input = False
    derives: list[str] = []
    in_struct = False
    brace_depth = 0
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("//"):
            continue
        if not in_struct:
            match = DERIVE.search(line)
            if match:
                derives.extend(match.group(1).split(","))
                continue
            struct_match = STRUCT.match(line)
            if struct_match:
                struct_name = struct_match.group(1)
                # A wire type is an input type when it is deserialized AND
                # its name says it is one. The name is the primary signal
                # (the tree's input types are named `*Request`,
                # `*Command`, `*Query`, `*Input`, `*Payload`,
                # `*Envelope`, `*Params`, `*Args`); `Deserialize` confirms
                # it. A **response** is an output: the value in it was
                # derived by the server, so it is not an assertion.
                struct_is_input = (
                    "Deserialize" in " ".join(derives)
                    and struct_name.endswith(INPUT_SUFFIXES)
                    and not struct_name.endswith("Response")
                )
                derives = []
                in_struct = True
                brace_depth = line.count("{") - line.count("}")
                continue
            if stripped and not stripped.startswith("#["):
                derives = []
            continue
        # Inside a struct body.
        brace_depth += line.count("{") - line.count("}")
        if brace_depth <= 0 and stripped != "}":
            in_struct = False
            struct_name = None
            continue
        if struct_name is None or not struct_is_input:
            continue
        field_match = FIELD.match(line)
        if not field_match:
            continue
        name, ftype = field_match.group(1), field_match.group(2).strip()
        if not DID_FIELD.match(name):
            continue
        if not any(ftype.startswith(t) for t in STRING_TYPES):
            continue
        findings.append((struct_name, name, ftype))
    return findings


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--list-exemptions", action="store_true")
    args = ap.parse_args()

    exempt, malformed = exemptions()
    findings: list[str] = []
    for path in crates():
        rel = str(path.relative_to(ROOT))
        for struct_name, field, ftype in scan(path):
            if (rel, field) in exempt:
                continue
            findings.append(f"{rel}\t{struct_name}::{field}\t{ftype}")

    baseline_path = ROOT / "scripts" / "lint-asserted-identity-baseline.txt"
    baseline = set()
    if baseline_path.exists():
        baseline = {
            line.strip()
            for line in baseline_path.read_text(encoding="utf-8").split("\n")
            if line.strip() and not line.startswith("#")
        }

    finding_set = set(findings)
    new = sorted(finding_set - baseline)
    stale = sorted(baseline - finding_set)

    print(f"crate source files scanned: {len(crates())}")
    print(f"asserted identity field(s) on an input type: {len(finding_set)}")
    print(f"exempted: {len(exempt)} field(s)")
    if malformed:
        print(f"malformed exemption(s): {len(malformed)}")
    print(f"baselined: {len(finding_set) - len(new)} of {len(finding_set)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if args.list_exemptions:
        print("\nexempted field(s):\n")
        for (file, field), reason in sorted(exempt.items()):
            print(f"  {file} :: {field}")
            if reason:
                print(f"      {reason}")
        return 0

    if args.write_baseline:
        baseline_path.write_text(
            "# Baseline of asserted identity strings on protocol input types.\n"
            "# One entry per finding: <file>\\t<Struct>::<field>\\t<type>.\n"
            "#\n"
            "# These are the sites RFC-0975's missions migrate. The baseline\n"
            "# shrinks as they land: a finding that disappears is a stale entry\n"
            "# and the baseline must be rewritten. A finding that APPEARS is a\n"
            "# new asserted identity, and it fails the build.\n"
            + "\n".join(sorted(finding_set))
            + ("\n" if finding_set else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(finding_set)} finding(s)")
        return 0

    if malformed:
        print("\nMALFORMED exemption(s) — an exemption without a reason, a reviewer or a\n"
              "review date is not an exemption:\n")
        for k in malformed:
            print(f"  {k}")
        print()
        return 1

    if new:
        print("\nNEW asserted identity field(s) on a protocol input type:\n")
        for k in new:
            print(f"  {k}")
        print(
            "\nRFC-0975 Rule G1: an identity is derived, never asserted. A protocol\n"
            "input carries the actor's public key and the boundary derives the\n"
            "canonical DID from it. If this field is the permanent exception\n"
            "RFC-0975 Rule G6 sanctions, add it to the exemption list with a\n"
            "reason and a reviewer.\n"
        )
        return 1

    if stale:
        print("  -> stale baseline entries; shrink with --write-baseline")

    print("\nno new asserted identity strings.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
