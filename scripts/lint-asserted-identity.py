#!/usr/bin/env python3
"""Lint protocol schemas that carry an **asserted** identity string.

RFC-0976 §Rules (Rule G1) says an identity is derived, never asserted: a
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
  reason and a reviewer. RFC-0976 Rule G6 is the only one the RFCs
  sanction: an envelope's signature-form signer field is a signed artifact
  and cannot be re-signed. RFC-0976 Rule G9 sanctions the second class: a DID
  carried as a **subject** — the target of a lookup — is not an assertion of the
  caller's identity.
- The **baseline** (`scripts/lint-asserted-identity-baseline.txt`) holds
  the tree's *current* inventory — the sites RFC-0975's missions migrate.
  It shrinks as the migrations land, and it is what makes the gate green
  today while failing on anything **new** from now on. The baseline may
  only **shrink**: a *new* entry needs an **amnesty record** — a reason, a
  reviewer and a date — in the same file, and a **stale** entry (a finding
  that has disappeared because its migration landed) **fails** the build.

Scope:
    every workspace member's `src` tree, resolved from the root manifest —
    its `members` globs and its path dependencies.

Integration tests live in each member's `tests/` and are not protocol
schemas; a test fixture that asserts a DID is a fixture, not a wire format.
The scope is derived from the manifest rather than written out, so a new
workspace member is scanned from the day it lands instead of the day
somebody remembers to add it.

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

# A **tuple** struct declaration: `pub struct RevokeRequest(pub String)`.
# The named-field regex below cannot see a tuple struct's fields, so a
# tuple struct that carries an asserted identity would be invisible to
# the gate. The field names are positional there, so the type of the
# first string-ish field is what names the identity.
TUPLE_STRUCT = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(([^)]*)\)"
)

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

# The tree's **own** string-carrying identity wrappers. A DID in one of these
# is a DID in a `String`: the newtype adds a name, not an obligation. They are
# matched **exactly**, because a prefix match on `Did` would also match
# `DidRegistry` and every other type that merely starts with the letters.
#
# `WireDid` is the substrate's canonical wire form (octo-ident); `Did` is the
# wallet's local wrapper that RFC-0976 Rule G2 retires; `HolderDid` and
# `OwnerDid` are the network and vault record wrappers.
WRAPPER_TYPES = (
    "WireDid",
    "Did",
    "HolderDid",
    "OwnerDid",
)

# The field names that name an identity. `did` and `*_did` are the substrate's
# convention; the rest are the names a DID takes when the field is not called
# a DID — a vault's **owner**, a record's **holder** or **principal**. A name
# is a signal, not a proof, so a field on this list that turns out to be a
# subject is exempted with a reason (RFC-0976 Rule G9).
#
# `subject` is **not** on this list: in the tree's own vocabulary a subject is
# "a claim about the subject" (the reputation anchor's error text), but a
# WhatsApp group's `subject` is a group title, and a name that matches both
# is a name that cannot be a signal. A subject's DID is caught by the `_did`
# convention instead.
IDENTITY_NAMES = frozenset(
    {
        "did",
        "identity",
        "principal",
        "owner",
        "holder",
        "audience",
        "account",
        "actor",
        "owner_did",
        "holder_did",
        "principal_did",
        "audience_did",
        "actor_did",
    }
)


def names_an_identity(name: str) -> bool:
    """True when a field's name says it holds an identity."""
    return name in IDENTITY_NAMES or name.endswith("_did")


def is_identity_type(ftype: str) -> bool:
    """True when a type carries an identity as text.

    A `String` is one, and so is the tree's own string-carrying wrapper: the
    newtype adds a name, not an obligation.
    """
    if ftype in WRAPPER_TYPES:
        return True
    if any(ftype.startswith(t) for t in STRING_TYPES):
        return True
    inner = ftype
    while inner.startswith("Option<") and inner.endswith(">"):
        inner = inner[len("Option<") : -1]
    return inner in WRAPPER_TYPES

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

# A field that names an identity — the name set is `IDENTITY_NAMES`.


def workspace_members() -> list[Path]:
    """Every workspace member's directory, in a stable order.

    The gate's scope is **every workspace member's `src` tree**, not a
    hand-written list of directories. A member that nobody thought about is a
    member nobody scanned, and a gate whose scope is a hand-written list is a
    gate with a hole in it that opens the next time a crate is added.

    A member is a `members` glob of the root manifest, or a **path
    dependency** of it — path dependencies are workspace members too.
    """
    import glob as globmod

    root_manifest = ROOT / "Cargo.toml"
    try:
        import tomllib

        with root_manifest.open("rb") as handle:
            data = tomllib.load(handle)
    except (OSError, ModuleNotFoundError):  # pragma: no cover - defensive
        return []

    workspace = data.get("workspace", {})
    candidates: list[str] = []
    for pattern in workspace.get("members", []):
        candidates.extend(globmod.glob(str(ROOT / pattern)))
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for dep in workspace.get(section, {}).values():
            if isinstance(dep, dict) and "path" in dep:
                candidates.append(str(ROOT / dep["path"]))
    for dep in data.get("dependencies", {}).values():
        if isinstance(dep, dict) and "path" in dep:
            candidates.append(str(ROOT / dep["path"]))

    out: list[Path] = []
    for candidate in sorted(set(candidates)):
        path = Path(candidate)
        if (path / "Cargo.toml").exists():
            out.append(path)
    return out


def crates() -> list[Path]:
    """Every workspace member's `src` tree, in a stable order."""
    out: list[Path] = []
    for member in workspace_members():
        src = member / "src"
        if src.is_dir():
            out.extend(sorted(src.rglob("*.rs")))
    return out


def exemptions(path: Path | None = None) -> tuple[dict[tuple[str, str], str], list[str]]:
    """The reviewed exemption list, keyed by (file, `Struct::field`).

    Returns the exemptions and the malformed ones. An exemption without a
    reason, a reviewer or a review date is **not** an exemption: RFC-0975
    says an exemption without a reviewer is a finding, and a gate that
    accepts one is a gate with a hole in it.

    An exemption must also name the **rule** it rests on. RFC-0976 Rule G8
    makes the exemption list *reviewed*, and a review that does not say
    which rule sanctions the exception is a review of the site's
    convenience: Rule G6 for an envelope's signature-form signer field,
    Rule G9 for a DID carried as a subject, Rule G5 for a value the
    receiver refuses unless it names the key it travels with. An exemption
    that names no rule is malformed, and a malformed entry is a finding.
    """
    return _entries("exemption", path=path)


def amnesties(path: Path | None = None) -> tuple[dict[str, str], list[str]]:
    """The reviewed amnesty records, keyed by the finding they cover.

    An **amnesty** is the only way to add a *new* finding to the baseline.
    It carries the same discipline as an exemption — a reason, a reviewer and
    a review date — because a baseline entry that nobody reviewed is a hole
    with a list in front of it.

    It also carries the **mission** that migrates the site. An amnesty that
    names no mission is the same hole with one more piece of paperwork: it
    admits a finding without saying who will fix it, and nothing in the
    tree then holds that promise.
    """
    return _entries("amnesty", key_is_field=False, path=path)


def _entries(
    section: str, key_is_field: bool = True, path: Path | None = None
) -> tuple[dict[tuple[str, str] | str, str], list[str]]:
    """Read one section of the reviewed exception file."""
    if path is None:
        path = ROOT / "scripts" / "lint-asserted-identity-exemptions.toml"
    if not path.exists():
        return {}, []
    try:
        import tomllib
    except ModuleNotFoundError:  # pragma: no cover - python < 3.11
        return {}, []
    with path.open("rb") as handle:
        data = tomllib.load(handle)
    out: dict[tuple[str, str] | str, str] = {}
    malformed: list[str] = []
    for entry in data.get(section, []):
        if key_is_field:
            key = f"{entry.get('file', '?')} :: {entry.get('field', '?')}"
        else:
            key = f"{entry.get('file', '?')} :: {entry.get('finding', '?')}"
        missing = [
            field
            for field in ("file", "reason", "reviewer", "reviewed_on")
            if not entry.get(field)
        ]
        if key_is_field:
            # An exemption names the rule it rests on.
            if not entry.get("rule"):
                missing.append("rule")
        else:
            if not entry.get("finding"):
                missing.append("finding")
            # An amnesty names the mission that migrates the site.
            if not entry.get("mission"):
                missing.append("mission")
        if missing:
            malformed.append(f"{key} (missing {', '.join(missing)})")
            continue
        if key_is_field:
            out[(entry["file"], entry["field"])] = entry
        else:
            out[f"{entry['file']} :: {entry['finding']}"] = entry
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
            tuple_match = TUPLE_STRUCT.match(line)
            if tuple_match:
                struct_name = tuple_match.group(1)
                struct_is_input = (
                    "Deserialize" in " ".join(derives)
                    and struct_name.endswith(INPUT_SUFFIXES)
                    and not struct_name.endswith("Response")
                )
                derives = []
                in_struct = True
                brace_depth = line.count("{") - line.count("}")
                # A tuple struct's fields are positional: a string-ish
                # field in one is an asserted identity whatever it is
                # called, and the type is the only name it has.
                if struct_is_input:
                    for field_type in tuple_match.group(2).split(","):
                        # A tuple field carries its own visibility:
                        # `pub String` is a `String` field.
                        field_type = field_type.strip()
                        field_type = re.sub(r"^pub(?:\([^)]*\))?\s+", "", field_type)
                        if is_identity_type(field_type):
                            findings.append((struct_name, "<tuple field>", field_type))
                            break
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
        if not names_an_identity(name):
            continue
        if not is_identity_type(ftype):
            continue
        findings.append((struct_name, name, ftype))
    return findings


def finding_key(line: str) -> str:
    """The `(file, Struct::field)` key of a baseline line.

    A baseline line is `<file>\\t<Struct>::<field>\\t<type>\\t<mission>`. The
    type is redundant — the type is a property of the site, not of the
    finding — so the key is the file and the field, and a change of type
    does not re-open an admitted site. The **mission** is not part of the
    key either: it names who will migrate the site, not which site it is.
    """
    parts = line.split("\t")
    if len(parts) < 2:
        return line.strip()
    return f"{parts[0]} :: {parts[1]}"


def parse_baseline(text: str) -> tuple[dict[str, str], list[str]]:
    """The baseline, keyed by the finding it admits, with its mission.

    A baseline entry that names no **mission** is malformed, and a
    malformed entry is a finding: an admitted site with nobody bound to
    migrate it is the hole the amnesty record exists to prevent, written in
    a different file.
    """
    admitted: dict[str, str] = {}
    malformed: list[str] = []
    for line in text.split("\n"):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        parts = stripped.split("\t")
        if len(parts) < 4 or not parts[3].strip():
            malformed.append(stripped)
            continue
        # The key is the finding itself — file, struct, field and type — and
        # the mission is what the entry carries alongside it.
        admitted["\t".join(parts[:3])] = parts[3].strip()
    return admitted, malformed


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--list-exemptions", action="store_true")
    # The two data files can be pointed elsewhere. This is what makes the
    # gate's own behaviour testable: a test can hand the gate a baseline
    # with a stale entry, or an exception file with a missing rule, without
    # touching the tree's own files.
    ap.add_argument("--baseline", help="path to an alternative baseline file")
    ap.add_argument("--exemptions", help="path to an alternative exception file")
    args = ap.parse_args()

    exception_path = Path(args.exemptions) if args.exemptions else None
    exempt, malformed = exemptions(exception_path)
    pardon, pardon_malformed = amnesties(exception_path)
    malformed.extend(pardon_malformed)
    findings: list[str] = []
    for path in crates():
        rel = str(path.relative_to(ROOT))
        for struct_name, field, ftype in scan(path):
            if (rel, f"{struct_name}::{field}") in exempt:
                continue
            findings.append(f"{rel}\t{struct_name}::{field}\t{ftype}")

    baseline_path = (
        Path(args.baseline)
        if args.baseline
        else ROOT / "scripts" / "lint-asserted-identity-baseline.txt"
    )
    baseline: dict[str, str] = {}
    baseline_malformed: list[str] = []
    if baseline_path.exists():
        baseline, baseline_malformed = parse_baseline(
            baseline_path.read_text(encoding="utf-8")
        )
    malformed.extend(baseline_malformed)

    finding_set = set(findings)
    finding_keys = {finding_key(k) for k in finding_set}
    # A finding is **admitted** when the baseline already lists it, or when
    # an amnesty record covers it. Anything else is new.
    new = sorted(k for k in finding_set if k not in baseline and finding_key(k) not in pardon)
    stale = sorted(set(baseline) - finding_set)
    stale_pardon = sorted(set(pardon) - finding_keys)

    print(f"workspace member source files scanned: {len(crates())}")
    print(f"asserted identity field(s) on an input type: {len(finding_set)}")
    print(f"exempted: {len(exempt)} field(s)")
    if malformed:
        print(f"malformed exemption(s): {len(malformed)}")
    print(f"baselined: {len(finding_set & set(baseline))} of {len(finding_set)} finding(s)")
    print(f"amnesty record(s): {len(pardon)}")
    print(f"stale baseline entries: {len(stale)}")

    if args.list_exemptions:
        print("\nexempted field(s):\n")
        for (file, field), entry in sorted(exempt.items()):
            print(f"  {file} :: {field}")
            print(f"      rule: {entry.get('rule', '?')}")
            if entry.get("reason"):
                print(f"      {entry['reason']}")
        print("\namnesty record(s):\n")
        for key, entry in sorted(pardon.items()):
            print(f"  {key}")
            print(f"      mission: {entry.get('mission', '?')}")
            if entry.get("reason"):
                print(f"      {entry['reason']}")
        return 0

    if args.write_baseline:
        # A malformed record is refused before the baseline is rewritten.
        # A rewrite drops the malformed entry, and dropping it would turn a
        # finding the tree cannot admit into a finding the tree has never
        # seen — the baseline would absorb it by silence.
        if malformed:
            print("\nREFUSING to rewrite the baseline while a record is malformed:\n")
            for k in malformed:
                print(f"  {k}")
            print()
            return 1
        if new:
            print("\nREFUSING to widen the baseline. These findings are new, and a new\n"
                  "baseline entry needs an amnesty record — a reason, a reviewer and a\n"
                  "review date — in scripts/lint-asserted-identity-exemptions.toml:\n")
            for k in new:
                print(f"  {k}")
            print()
            return 1
        # Every kept entry names the mission that migrates it: the baseline's
        # own column when the entry was already there, and the amnesty
        # record's when the entry is new and was admitted by one.
        keep: list[str] = []
        for k in sorted(finding_set):
            mission = baseline.get(k)
            if mission is None:
                record = pardon.get(finding_key(k))
                mission = record.get("mission", "?") if record else "?"
            keep.append(f"{k}\t{mission}")
        baseline_path.write_text(
            "# Baseline of asserted identity strings on protocol input types.\n"
            "# One entry per finding: <file>\\t<Struct>::<field>\\t<type>\\t<mission>.\n"
            "#\n"
            "# The **mission** names the RFC-0975 mission that migrates the site. A\n"
            "# baseline entry that names no mission is a finding: an entry nobody\n"
            "# intends to migrate is an amnesty wearing a list's clothes, and it is\n"
            "# the way the baseline rots into a permanent hole.\n"
            "#\n"
            "# These are the sites RFC-0975's missions migrate. The baseline\n"
            "# shrinks as they land: a finding that disappears is a stale entry\n"
            "# and the baseline must be rewritten -- a stale entry FAILS the build.\n"
            "# The baseline may only shrink: a finding that APPEARS is a new\n"
            "# asserted identity, and it fails the build unless an amnesty record\n"
            "# (file, finding, mission, reason, reviewer, reviewed_on) admits it in\n"
            "# scripts/lint-asserted-identity-exemptions.toml.\n"
            + "\n".join(keep)
            + ("\n" if keep else ""),
            encoding="utf-8",
        )
        print(f"baseline written: {len(keep)} finding(s)")
        return 0

    if malformed:
        print("\nMALFORMED record(s) — an exemption without a rule, a reason, a reviewer or a\n"
              "review date is not an exemption; an amnesty without a mission, a reason, a\n"
              "reviewer or a review date is not an amnesty; a baseline entry without a\n"
              "mission is not an admission:\n")
        for k in malformed:
            print(f"  {k}")
        print()
        return 1

    if new:
        print("\nNEW asserted identity field(s) on a protocol input type:\n")
        for k in new:
            print(f"  {k}")
        print(
            "\nRFC-0976 Rule G1: an identity is derived, never asserted. A protocol\n"
            "input carries the actor's public key and the boundary derives the\n"
            "canonical DID from it. If this field is the permanent exception\n"
            "RFC-0976 Rule G6 sanctions, add it to the exemption list with the\n"
            "rule it rests on, a reason and a reviewer; if it is a site a mission\n"
            "will migrate, add an amnesty record (file, finding, mission, reason,\n"
            "reviewer, reviewed_on) and re-run with --write-baseline.\n"
        )
        return 1

    if stale:
        print("\nSTALE baseline entries — a migration landed, so the baseline must shrink:\n")
        for k in stale:
            print(f"  {k}")
        print("\n  -> shrink with --write-baseline\n")
        return 1

    if stale_pardon:
        print("\nSTALE amnesty record(s) — the finding they covered is gone:\n")
        for k in stale_pardon:
            print(f"  {k}")
        print()
        return 1

    print("\nno new asserted identity strings.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
