#!/usr/bin/env python3
"""Report declared Cargo dependencies that no Rust source in the crate names.

A declared dependency is a statement about what a crate needs. When no `.rs`
file in the crate names it, that statement is unverified by anything the
compiler says: Cargo emits no diagnostic for an unused dependency, and no lint
in this tree reads a manifest against its source.

This is a REPORT, not a blocking gate, until the false-positive classes below
are classified. It exits non-zero when it finds something so a caller can
distinguish "clean" from "findings", and it never edits a manifest.

Known false-positive classes, each of which must be classified before this
could be made blocking:

  * link-only and `-sys` crates, which a build needs and no source names;
  * a crate whose API reaches the source through another crate's re-export;
  * a dependency that is declared for a feature nobody has implemented yet.

Known false-NEGATIVE class, which is why a zero count is evidence and not a
proof: the identifier is matched with a word boundary anywhere in the file, so
a crate named only in a comment, a doc comment or a string literal counts as
used. The count is an upper bound on use, and each finding still has to be read.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

# Directories that hold Rust source belonging to a package.
SOURCE_DIRS = ("src", "tests", "benches", "examples", "fuzz")
# Files at the crate root that are also source.
ROOT_SOURCE_FILES = ("build.rs",)


def cargo_metadata() -> list[dict]:
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=REPO,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)["packages"]


def rust_sources(crate_dir: Path) -> list[Path]:
    files: list[Path] = []
    for name in SOURCE_DIRS:
        d = crate_dir / name
        if d.is_dir():
            files.extend(p for p in d.rglob("*.rs") if "target" not in p.parts)
    for name in ROOT_SOURCE_FILES:
        p = crate_dir / name
        if p.is_file():
            files.append(p)
    # A crate may keep sources outside the conventional dirs; catch them too.
    for p in crate_dir.rglob("*.rs"):
        if "target" in p.parts or p in files:
            continue
        files.append(p)
    return files


def dependency_identifier(dep: dict) -> str:
    name = dep.get("rename") or dep["name"]
    return name.replace("-", "_")


def kind_label(dep: dict) -> str:
    kind = dep.get("kind") or "normal"
    if dep.get("optional"):
        kind += ", optional"
    return kind


def main() -> int:
    packages = cargo_metadata()
    findings: list[tuple[str, str, str, str, bool]] = []
    scanned_files = 0
    declared = 0
    skipped: list[str] = []

    for pkg in packages:
        manifest = Path(pkg["manifest_path"])
        crate_dir = manifest.parent
        sources = rust_sources(crate_dir)
        if not sources:
            # Reported rather than skipped silently: a package with no Rust
            # source would otherwise make this script look cleaner than it is.
            skipped.append(pkg["name"])
            continue
        scanned_files += len(sources)
        blobs = [(p, p.read_text(errors="replace")) for p in sources]

        for dep in pkg["dependencies"]:
            declared += 1
            ident = dependency_identifier(dep)
            pattern = re.compile(rf"\b{re.escape(ident)}\b")
            hits = sum(1 for _, text in blobs if pattern.search(text))
            if hits == 0:
                findings.append(
                    (
                        pkg["name"],
                        dep["name"],
                        ident,
                        kind_label(dep),
                        bool(dep.get("optional")),
                    )
                )

    optional_count = sum(1 for f in findings if f[4])

    print(f"packages:      {len(packages)}")
    print(f"rust files:    {scanned_files}")
    print(f"dependencies:  {declared}")
    print(f"unreferenced:  {len(findings)}")
    print(f"  of which optional (feature-gated): {optional_count}")
    print(f"  of which not optional:            {len(findings) - optional_count}")
    if skipped:
        print(f"skipped:       {len(skipped)} (no Rust source): {', '.join(sorted(skipped))}")
    print()

    if not findings:
        print("no declared dependency is unreferenced.")
        return 0

    by_crate: dict[str, list[tuple[str, str, str]]] = {}
    for crate, dep_name, ident, kind, _optional in findings:
        by_crate.setdefault(crate, []).append((dep_name, ident, kind))

    for crate in sorted(by_crate):
        print(crate)
        for dep_name, ident, kind in sorted(by_crate[crate]):
            note = "" if dep_name == ident else f" (renamed to {ident})"
            print(f"  {dep_name}{note}  [{kind}]")
        print()

    print(
        "Each line is an occurrence count of zero, not a verdict: read the crate\n"
        "before concluding the dependency is vestigial. An OPTIONAL unreferenced\n"
        "dependency is usually a declared feature surface with no implementation\n"
        "yet, which is a different finding from a vestigial one."
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
