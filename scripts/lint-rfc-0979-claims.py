#!/usr/bin/env python3
"""Guard RFC-0979's measured claims, and its review severity register.

Two registers, both mechanical.

MEASURED CLAIMS
    Numbers and structural facts RFC-0979 asserts about source. Each is
    recomputed from source on every run. If source moved, the claim is stale
    and the gate fails, forcing the prose to be re-checked.

    A claim whose source cannot be read is REPORTED, never passed. A guard
    that cannot read a path is not a guard. Every extractor also asserts a
    floor: a discovery rule that under-matches is the recorded failure mode
    of the m15 guard, so a count below the floor is treated as a broken
    extractor rather than a pass.

    The derivation's test vectors are recomputed here with the `blake3`
    Python package, which is independent of the tree's Rust implementation.
    That is the point of the vectors: a derivation whose only evidence is a
    determinism test passes while disagreeing with the spec.

SEVERITY FLOOR
    Sweep work is never HIGH and never CRITICAL, and it is never counted at
    all. Sweep is housekeeping and self-correction: an author or maintainer
    field, formatting, a typo, wording, a version-history row, a citation
    style. None of it changes what a reader must build.

    Meta is the same rule for a different class: process and
    document-structure conformance. A finding about whether a document
    carries the sections a process mandates is not a finding about the
    derivation the document specifies. Meta rows are real, they are
    recorded, and they block promotion — they simply cannot be CRITICAL or
    HIGH. This class exists because anchoring alone did not stop it: round
    1's process lens returned two HIGH findings about missing BLUEPRINT
    sections, and both named paths and sections, so the anchor rule passed
    them.

    Three rules enforce it, and all three are mechanical:

      1. A row graded CRITICAL or HIGH that matches a sweep signature
         fails the gate.
      2. A row graded CRITICAL or HIGH that matches a meta signature
         fails the gate.
      3. A row graded CRITICAL or HIGH that names no source symbol and no
         RFC section fails the gate. An unanchored finding is not evidence,
         and a finding that cannot name what it is about cannot be the
         most severe thing in a review.

    Sweep and meta rows are excluded from the CRITICAL and HIGH counts the
    gate prints, so a review summary cannot inflate its own severity by
    reclassifying housekeeping or process conformance.

    A review round on this RFC produced zero findings rows today. That is
    reported as "the floor verified nothing", never as a pass.

    A findings row is a body row of a markdown table whose header names a
    `Severity` column, and the severity is the bare word in that column.
    Header rows and the body of a counts, lens-verdict or deduplication table
    are not findings: requiring a bare severity cell anywhere in a table made
    those summary tables fail the floor and inflated the printed HIGH count.
    Sweep and meta signatures match the phrase that STATES the claim, not a
    bare word that may merely appear in a substantive finding.

ROUND VERDICT
    The severity floor grades a row. The verdict decides whether a review
    round failed, and it is a separate axis because a round that only
    produced housekeeping is not a round that failed.

    Every finding carries exactly one class:

      SUBSTANTIVE  the business this RFC targets — the derivation, its byte
                   layout, the test vectors, R1-R6, the security property,
                   the admission surface, what an implementer must build or
                   must not build. A false statement in this RFC about any
                   of these is substantive.
      DRIFT        a substantive-class falsehood located OUTSIDE this RFC,
                   in a dependent RFC, mission or source comment that
                   restates it.
      META         process and document-structure conformance.
      SWEEP        housekeeping.

    FAIL if and only if there is at least one SUBSTANTIVE finding. Drift,
    meta and sweep are reported with counts and do not affect the verdict.
    This is the recorded correction to an earlier rule that failed a round
    on any MEDIUM row stating a false claim: a stale version pin is a false
    claim, and it is meta, and it must not fail a round.

    The loop's stop condition is one thing: a round returns PASS.
    Drift is fixed by flagging a mission or a note, never by editing the
    dependent document in the round that found it.

SCAN SCOPE
    Rust sources are scanned across every top-level crate directory, not
    only `crates/`. `quota-router-e2e-tests` is a top-level crate, and a
    `crates/`-only scan is the defect the RFC-0981/0982 gate already
    recorded and fixed.

Exit codes:
    0  clean
    1  a stale claim, an unmet requirement, or a severity-floor violation
    2  a source could not be read, so the run verified nothing

Usage:
    lint-rfc-0979-claims.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

RFC = ROOT / "rfcs/accepted/networking/0979-operational-key-derivation.md"
PRIMITIVE = ROOT / "crates/cipherocto-hkdf-blake3/src/lib.rs"
PRIMITIVE_MANIFEST = ROOT / "crates/cipherocto-hkdf-blake3/Cargo.toml"
DERIVATION = ROOT / "crates/octo-ident/src/operational_key.rs"
DERIVATION_MANIFEST = ROOT / "crates/octo-ident/Cargo.toml"
SYNC_MANIFEST = ROOT / "octo-sync/Cargo.toml"
RFC_0853 = ROOT / "rfcs/accepted/networking/0853-overlay-cryptography.md"
RFC_0983 = ROOT / "rfcs/accepted/networking/0983-authorized-writes-to-a-did-document.md"
DID_REGISTRY = ROOT / "crates/octo-ident-storage/src/did_registry.rs"
COORDINATOR_SITE = ROOT / "crates/octo-identity-resolver-node/src/node.rs"
RICH_DOCUMENT = ROOT / "crates/octo-ident/src/rich_document.rs"
REGISTRY = ROOT / "crates/octo-ident/src/registry.rs"
DISPATCH = ROOT / "crates/octo-protocol/src/dispatch.rs"
REGISTRATION_HANDLER = ROOT / "crates/octo-identity-resolver-node/src/handlers/registration.rs"
PAYLOAD_KIND = ROOT / "crates/octo-protocol/src/payload_kind.rs"
IN_MEMORY = ROOT / "crates/octo-ident/src/in_memory_did_registry.rs"
REVIEWS = ROOT / "docs/reviews"

SKIP_DIRS = {".git", "target", "node_modules", ".claude", "docs", "rfcs", "missions"}

# The label RFC-0979 allocates, and the purposes R4 allocates.
LABEL = b"ocrypt:identity:v1:operational"
PURPOSES = {"EnvelopeSign": "envelope-sign", "KeyAgreement": "key-agreement"}
ROOT_KEY = bytes([0x42] * 32)

# TV-0979-1..3, as the RFC's Test Vectors table publishes them.
VECTORS = [
    ("TV-0979-1", 1, "envelope-sign", "047dc4809cae09cab25817fa829be9e67ae51703bdf082e1c68384fdbabacd45"),
    ("TV-0979-2", 2, "envelope-sign", "27bf8768de98c0d44092491cec3470b2a1261ff24d91f380d059bf9baf9dd31f"),
    ("TV-0979-3", 1, "key-agreement", "b25a5023bc7fd4ac8fa221eb6548624542c066e0131d1bdbd43fe42c4d293bd7"),
]

# What counts as sweep. Each entry is a signature, not a judgement: the gate
# must be able to fail without an agent deciding whether something is
# housekeeping.
#
# Each entry matches a phrase that STATES the sweep claim, not a vocabulary
# word that may merely appear in a substantive finding. A bare `\bauthor\b`
# or `\bwording\b` matches "the author's intent" and "the wording of R3
# states", demoting a genuine HIGH finding out of the counted set; the
# pattern has to carry the claim ("author field", "wording change").
SWEEP_SIGNATURES = [
    (r"\bauthor (?:field|line|metadata|handle)\b", "author field"),
    (r"\bmaintainer (?:field|line|metadata|handle)\b", "maintainer field"),
    (r"\b(?:author|maintainer|handle)\s+@[a-z][a-z0-9_-]+\b", "a handle"),
    (r"\bprettier\b", "formatting"),
    (
        r"\b(?:table|markdown|prettier|whitespace) format(?:ting|ted)?\b"
        r"|\bformatting (?:only|issue|defect|nit|change)\b",
        "formatting",
    ),
    (r"\b(?:table|column|cell) padding\b", "table padding"),
    (
        r"\b(?:trailing|leading|table|markdown) whitespace\b"
        r"|\bwhitespace (?:only|formatting|padding)\b",
        "whitespace",
    ),
    (r"\bheading (?:level|hierarchy)\b", "heading style"),
    (r"\btypo\b", "typo"),
    (r"\bmisspell(?:ed|ing)\b|\bspelling (?:error|mistake)\b", "spelling"),
    (
        r"\b(?:wording|reword(?:ing)?) (?:only|change|nit|issue|defect)\b"
        r"|\bwording[- ]only\b",
        "wording",
    ),
    (r"\bprose (?:only|style|nit|wording)\b|\bprose[- ]only\b", "prose"),
    (r"\bversion[- ]history row\b", "version-history row"),
    (r"\bchangelog\b", "changelog wording"),
    (r"\bcitation style\b", "citation style"),
    (
        r"\bline[- ]number (?:citation|reference|style|anchor)\b",
        "line-number citation",
    ),
    (
        r"\bfile:line (?:citation|reference|style|anchor)\b",
        "line-number citation",
    ),
    (r"\bhousekeeping\b", "self-described housekeeping"),
]

# What counts as META: process and document-structure conformance. This is a
# separate class from sweep, and it is here because anchoring alone did not
# stop it. Round 1's process lens returned two HIGH findings about missing
# BLUEPRINT sections; both named paths and sections, so the anchor rule passed
# them. A finding about whether a document carries the sections a process
# mandates is not a finding about the derivation the document specifies, and
# grading it HIGH spends the review's severity budget on the frame rather than
# the picture.
#
# Meta rows are not swept away. They are real, they are recorded, and they
# block promotion. They simply cannot be CRITICAL or HIGH.
#
# The patterns name the conformance claim itself ("missing required section",
# "BLUEPRINT requires"), not an ordinary word a substantive finding can use.
# `\babsent\b`, `\bblueprint\b`, `\btemplate\b`, `\bchecklist\b`, `\bconformance\b`
# and `\bpromotion\b` each matched rows such as "are absent from RFC-0858
# §4.1's table", demoting a genuine HIGH finding out of the counted set.
META_SIGNATURES = [
    (r"\bmissing (?:required |mandated )?section\b", "missing section"),
    (r"\bsections? (?:is|are) absent\b", "absent section"),
    (
        r"\bBLUEPRINT (?:conformance|compliance)\b"
        r"|\b(?:conforms?|complies?) (?:to|with) (?:the )?BLUEPRINT\b"
        r"|\bBLUEPRINT (?:requires|mandates|forbids)\b"
        r"|\b(?:per|under|against) BLUEPRINT\b",
        "BLUEPRINT conformance",
    ),
    (
        r"\btemplate (?:conformance|compliance)\b"
        r"|\b(?:conforms?|complies?) (?:to|with) (?:the )?(?:RFC )?template\b"
        r"|\b(?:missing|mandated|required) template section\b",
        "template conformance",
    ),
    (
        r"\bchecklist (?:conformance|compliance)\b"
        r"|\b(?:fails?|violates?|missing from) (?:the )?(?:Consistency )?checklist\b"
        r"|\bnot (?:in|on) the (?:Consistency )?checklist\b",
        "checklist conformance",
    ),
    (
        r"\b(?:document|structural|process|BLUEPRINT|template|checklist)"
        r" (?:conformance|compliance)\b"
        r"|\b(?:conformance|compliance) (?:with|to) "
        r"(?:the )?(?:BLUEPRINT|template|checklist|process)\b",
        "conformance",
    ),
    (r"\breview[- ]round\b", "review-round record"),
    (r"\bmulti-round review\b", "review-round record"),
    (r"\bseverity classification\b", "review-round record"),
    (r"\breadme\b", "index"),
    (r"\bcanonical list\b", "index"),
    (r"\bnot indexed\b", "index"),
    (r"\bversion pin", "version pin"),
    (r"\bstatus pin", "status pin"),
    (r"\bfrontmatter\b", "frontmatter"),
    (r"\bprocess defect\b", "process"),
    (r"\bnumbering authority\b", "process"),
    (
        r"\bprocess (?:promotion|gate)\b|\bblocks? promotion\b"
        r"|\bpromotion (?:blocker|criteria|gate)\b",
        "process",
    ),
]

# What anchors a finding. A CRITICAL or HIGH row must name at least one.
ANCHOR = re.compile(
    r"(?:crates/[a-z0-9_-]+/|octo-[a-z0-9-]+/"
    r"|\b(?:fn|struct|const|enum|impl|mod|trait)\s+[A-Za-z_][A-Za-z0-9_]*"
    r"|[A-Za-z_][A-Za-z0-9_]*::[A-Za-z_][A-Za-z0-9_]*"
    r"|§|RFC-\d{4})"
)

SEVERITY = re.compile(r"\b(CRITICAL|HIGH|MEDIUM|LOW|INFO)\b")

# A findings row is a BODY row of a table whose header names a `Severity`
# column, and its severity is the bare word in that column's cell.
#
# Matching a bare severity word anywhere in a table row was measured to be a
# false-positive source in two directions. A counts table headed `| HIGH |`
# and a deduplication table whose body records `| M-02 HIGH |` both matched
# and were graded as unanchored HIGH findings, inflating a quotable count.
# Parsing the table structure separates a findings table from a counts,
# lens-verdict, deduplication or changelog table without weakening the floor:
# an unanchored findings row is still graded and still fails.
SEVERITY_WORD = re.compile(r"^(CRITICAL|HIGH|MEDIUM|LOW|INFO)$")
TABLE_SEPARATOR = re.compile(r"^\|[\s:\-|]+\|$")
FINDINGS_HEADER = "severity"


def split_row(line: str) -> list[str]:
    """Split one markdown table row into stripped cells."""
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def findings_rows(text: str):
    """Yield (line_number, raw_row, cells, severity) for every graded row.

    A markdown table is a header row followed by a separator row and body rows
    while the lines start with `|`. Only body rows of a table whose header
    carries a cell named exactly `Severity` are findings; header rows are
    never graded, and a counts, lens-verdict, deduplication or risk table has
    no such column.
    """
    lines = text.splitlines()
    index = 0
    while index + 1 < len(lines):
        header_line = lines[index].strip()
        separator = lines[index + 1].strip()
        if not (header_line.startswith("|") and TABLE_SEPARATOR.match(separator)):
            index += 1
            continue
        header = split_row(header_line)
        severity_col = next(
            (
                i
                for i, cell in enumerate(header)
                if cell.lower() == FINDINGS_HEADER
            ),
            None,
        )
        index += 2
        while index < len(lines) and lines[index].strip().startswith("|"):
            if severity_col is not None:
                raw = lines[index].strip()
                cells = split_row(raw)
                if severity_col < len(cells):
                    match = SEVERITY_WORD.match(cells[severity_col])
                    if match is not None:
                        yield index + 1, raw, cells, match.group(1)
            index += 1


class Unverifiable(Exception):
    """A source could not be read, so nothing about it was verified."""


def read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except OSError as exc:
        raise Unverifiable(f"{path.relative_to(ROOT)}: {exc}") from exc


def rel(path: Path) -> str:
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def rust_files() -> list[Path]:
    """Every .rs under a top-level crate directory, not only `crates/`."""
    found: list[Path] = []
    for entry in sorted(ROOT.iterdir()):
        if not entry.is_dir() or entry.name in SKIP_DIRS:
            continue
        if entry.name == "crates":
            for sub in sorted(entry.iterdir()):
                if sub.is_dir():
                    found.extend(sub.rglob("*.rs"))
        elif (entry / "Cargo.toml").exists():
            found.extend(entry.rglob("*.rs"))
    return [p for p in found if "target" not in p.parts]


def strip_cfg_test(text: str) -> str:
    """Remove `#[cfg(test)]` items by balanced-brace matching.

    A test module is conventionally the last item in a file, so a naive
    "cut from the marker to end of file" would also work today. It would
    stop working the first time a test item is not last, and it would
    silently under-count implementations. Brace matching does not care
    where the item sits. The floor assertions below catch the case where
    a brace inside a string breaks the match.
    """
    out = text
    while True:
        marker = re.search(r"#\[cfg\(test\)\]", out)
        if marker is None:
            return out
        open_brace = out.find("{", marker.end())
        if open_brace < 0:
            return out[: marker.start()]
        depth = 0
        index = open_brace
        while index < len(out):
            if out[index] == "{":
                depth += 1
            elif out[index] == "}":
                depth -= 1
                if depth == 0:
                    break
            index += 1
        out = out[: marker.start()] + out[index + 1 :]


def hkdf_blake3(salt: bytes, ikm: bytes, info: bytes, length: int) -> bytes:
    """RFC-0853 §1.1 extract-and-expand, via the independent `blake3` package."""
    import blake3

    salt_key = bytearray(32)
    keep = min(len(salt), 32)
    salt_key[:keep] = salt[:keep]
    prk = blake3.blake3(ikm, key=bytes(salt_key)).digest()
    out = b""
    counter = 1
    while len(out) < length:
        out += blake3.blake3(info + bytes([counter]), key=prk).digest(length=32)
        counter = (counter + 1) & 0xFF
    return out[:length]


def info_string(epoch: int, purpose: str) -> bytes:
    raw = purpose.encode("ascii")
    return LABEL + epoch.to_bytes(8, "big") + bytes([len(raw)]) + raw


class Report:
    def __init__(self) -> None:
        self.failures: list[str] = []
        self.unverifiable: list[str] = []
        self.checks = 0

    def ok(self, name: str, detail: str) -> None:
        self.checks += 1
        print(f"  ok    {name}: {detail}")

    def fail(self, name: str, detail: str) -> None:
        self.checks += 1
        self.failures.append(f"{name}: {detail}")
        print(f"  STALE {name}: {detail}")

    def cannot(self, name: str, detail: str) -> None:
        self.unverifiable.append(f"{name}: {detail}")
        print(f"  BLIND {name}: {detail}")


# --------------------------------------------------------------------------
# Measured claims
# --------------------------------------------------------------------------


def claim_label(report: Report) -> None:
    """The label is 30 bytes, so the 32-byte salt rule cannot truncate it."""
    source = read(DERIVATION)
    rfc = read(RFC)
    match = re.search(r'pub const OPERATIONAL_LABEL: &\[u8\] = b"([^"]*)"', source)
    if match is None:
        report.cannot("label-is-30-bytes", "OPERATIONAL_LABEL not found in the derivation")
        return
    label = match.group(1).encode("ascii")
    if label != LABEL:
        report.fail("label-is-30-bytes", f"source label is {label!r}, RFC allocates {LABEL!r}")
        return
    if len(label) != 30:
        report.fail("label-is-30-bytes", f"label is {len(label)} bytes, RFC says 30")
        return
    if LABEL.decode() not in rfc:
        report.fail("label-is-30-bytes", "the RFC does not name the label source carries")
        return
    report.ok("label-is-30-bytes", f"{len(label)} bytes, not truncated by the salt rule")


def claim_purposes(report: Report) -> None:
    """R4's allocated set matches the enum, and both purposes are 13 bytes."""
    source = read(DERIVATION)
    rfc = read(RFC)
    arms = dict(re.findall(r'Self::(\w+) => b"([^"]*)"', source))
    if not arms:
        report.cannot("purpose-set-matches", "no OperationalPurpose::as_bytes arms found")
        return
    if arms != PURPOSES:
        report.fail("purpose-set-matches", f"source allocates {arms}, RFC allocates {PURPOSES}")
        return
    for name, purpose in PURPOSES.items():
        if len(purpose) != 13:
            report.fail("purpose-set-matches", f"{name} is {len(purpose)} bytes, RFC says 13")
            return
        if f"`{purpose}`" not in rfc:
            report.fail("purpose-set-matches", f"RFC's R4 table does not name {purpose}")
            return
    report.ok("purpose-set-matches", "two allocated purposes, 13 ASCII bytes each")


def claim_info_length(report: Report) -> None:
    """The info string is 30 + 8 + 1 + 13 = 52 bytes for both purposes."""
    for purpose in PURPOSES.values():
        length = len(info_string(1, purpose))
        if length != 52:
            report.fail("info-string-is-52-bytes", f"{purpose} yields {length} bytes, RFC says 52")
            return
    if "52" not in read(RFC):
        report.fail("info-string-is-52-bytes", "RFC no longer states the 52-byte total")
        return
    report.ok("info-string-is-52-bytes", "30 label + 8 epoch + 1 length + 13 purpose")


def claim_length_prefix(report: Report) -> None:
    """The prefix is one byte, and a wider one is not substituted."""
    source = read(DERIVATION)
    if "u8::try_from(purpose.len())" not in source:
        report.fail("length-prefix-is-one-byte", "the one-byte prefix is not in the derivation")
        return
    if re.search(r"purpose\.len\(\)\.to_be_bytes\(\)", source):
        report.fail("length-prefix-is-one-byte", "a wider prefix replaced the u8 prefix")
        return
    report.ok("length-prefix-is-one-byte", "u8 prefix, no wider substitution")


def claim_vectors(report: Report) -> None:
    """TV-0979-1..3, recomputed independently and compared to both consumers."""
    rfc = read(RFC)
    source = read(DERIVATION)
    try:
        import blake3  # noqa: F401
    except ImportError:
        report.cannot("test-vectors", "the `blake3` package is absent, so nothing was recomputed")
        return
    for name, epoch, purpose, expected in VECTORS:
        derived = hkdf_blake3(LABEL, ROOT_KEY, info_string(epoch, purpose), 32).hex()
        if derived != expected:
            report.fail("test-vectors", f"{name} recomputes to {derived}, RFC publishes {expected}")
            return
        if expected not in rfc:
            report.fail("test-vectors", f"{name} is no longer in the RFC's vector table")
            return
        if expected not in source:
            report.fail("test-vectors", f"{name} is no longer pinned by the derivation's tests")
            return
    report.ok("test-vectors", "three vectors recompute independently and match RFC and source")


def _construction_sites(pattern: str) -> list[tuple[str, int]]:
    hits: list[tuple[str, int]] = []
    for path in rust_files():
        text = strip_cfg_test(read(path))
        count = len(re.findall(pattern, text))
        if count:
            hits.append((rel(path), count))
    return hits


def claim_primitive_count(report: Report) -> None:
    """R5: the RFC-0853 §1.1 primitive has exactly one implementation.

    Two independent extractors are used and REQUIRED TO AGREE. The extract
    step is found by its salt-padded keyed hasher; the expand step by its
    counter byte. A copy that named its salt variable differently would
    evade the first, and a copy that numbered its blocks differently would
    evade the second. Agreement is what makes the count assertable: a
    discovery rule that under-matches is the recorded failure mode of the
    m15 guard, so disagreement is reported rather than resolved in the
    gate's favour.
    """
    extract = _construction_sites(r"new_keyed\(&salt_key\)")
    expand = _construction_sites(r"update\(&\[counter\]\)")

    extract_total = sum(count for _, count in extract)
    expand_total = sum(count for _, count in expand)

    if extract_total < 1 or expand_total < 1:
        report.cannot(
            "primitive-has-one-implementation",
            "no construction found by one of the extractors; the extractor is "
            "broken, not the tree clean",
        )
        return

    # Either extractor exceeding one is a failure. Counting only the extract
    # step was measured to be evadable: a planted copy that named its salt
    # variable `k` instead of `salt_key` went unseen while its counter byte
    # was still there. Taking the maximum of the two is what closes that.
    if extract_total > 1 or expand_total > 1:
        where = ", ".join(f"{path} x{count}" for path, count in extract)
        report.fail(
            "primitive-has-one-implementation",
            f"R5 is unmet: {extract_total} extract steps ({where}), "
            f"{expand_total} counter-expand steps",
        )
        return
    report.ok(
        "primitive-has-one-implementation",
        f"one implementation, in {extract[0][0]} "
        f"({extract_total} extract step, {expand_total} counter-expand step)",
    )


def claim_derivation_count(report: Report) -> None:
    """R5: the derivation has exactly one implementation, in the substrate."""
    hits: list[str] = []
    for path in rust_files():
        text = strip_cfg_test(read(path))
        if re.search(r"\bfn\s+derive_operational_key\b", text):
            hits.append(rel(path))
    if not hits:
        report.cannot(
            "derivation-has-one-implementation",
            "no derive_operational_key found; the extractor is broken",
        )
        return
    if len(hits) > 1:
        report.fail(
            "derivation-has-one-implementation",
            f"R5 is unmet: {len(hits)} implementations ({', '.join(hits)})",
        )
        return
    report.ok("derivation-has-one-implementation", f"one implementation, in {hits[0]}")


def claim_primitive_is_layer_a(report: Report) -> None:
    """The primitive's home depends on nothing in the tree."""
    manifest = read(PRIMITIVE_MANIFEST)
    body = manifest.split("[dependencies]", 1)[-1] if "[dependencies]" in manifest else ""
    if not body:
        report.cannot("primitive-is-layer-a", "no [dependencies] section in the manifest")
        return
    path_deps = re.findall(r'path\s*=\s*"([^"]+)"', body)
    if path_deps:
        report.fail("primitive-is-layer-a", f"the primitive depends on tree crates: {path_deps}")
        return
    if "blake3" not in body:
        report.cannot("primitive-is-layer-a", "the manifest names no blake3 dependency")
        return
    report.ok("primitive-is-layer-a", "no path dependencies; the arrow points inward only")


def claim_reachability(report: Report) -> None:
    """Both crates that need the primitive can reach it."""
    missing = []
    for manifest_path in (DERIVATION_MANIFEST, SYNC_MANIFEST):
        manifest = read(manifest_path)
        if "cipherocto-hkdf-blake3" not in manifest:
            missing.append(rel(manifest_path))
    if missing:
        report.fail("substrate-reaches-primitive", f"no dependency in {', '.join(missing)}")
        return
    report.ok("substrate-reaches-primitive", "octo-ident and octo-sync both depend on it")


def claim_bound_premises(report: Report) -> None:
    """R3's bound accounting rests on three source facts, and all three are gated.

    R3's arithmetic was wrong in three consecutive revisions — allocated
    purposes, then signing purposes in use, then published methods — and each
    was verified by its author before it was committed. The prose was wrong
    while every premise stayed true, which is why the premises are gated here
    and the composition is left to review: a gate can assert that the bound is
    2 and that the root key is a separate field, and cannot assert what a
    reader would conclude from them.
    """
    rich = read(RICH_DOCUMENT)
    registry = read(REGISTRY)
    dispatch = read(DISPATCH)

    bound = re.search(r"pub const MAX_VERIFICATION_METHODS:\s*usize\s*=\s*(\d+)", rich)
    if bound is None:
        report.cannot(
            "r3-bound-premises",
            f"no MAX_VERIFICATION_METHODS in {rel(RICH_DOCUMENT)}; the extractor is broken",
        )
        return
    if bound.group(1) != "2":
        report.fail(
            "r3-bound-premises",
            f"R3's arithmetic assumes a bound of 2 and the tree now has {bound.group(1)}",
        )
        return

    # The root key must be a field of its own, or it consumes a slot and every
    # rotation count in R3 is wrong by one.
    if not re.search(r"pub\s+public_key\s*:\s*\[u8;\s*32\]", registry):
        report.cannot(
            "r3-bound-premises",
            f"no root public_key field in {rel(REGISTRY)}; the extractor is broken",
        )
        return
    if not re.search(r"pub\s+verification_methods\s*:\s*Vec<VerificationMethod>", registry):
        report.cannot(
            "r3-bound-premises",
            f"no verification_methods field in {rel(REGISTRY)}; the extractor is broken",
        )
        return

    # check_key_binding is reached only from the Signature arm, which is what
    # makes a non-signing method an unchecked slot occupant rather than a
    # refused one. One definition and one call site.
    definitions = len(re.findall(r"fn\s+check_key_binding\s*\(", dispatch))
    calls = len(re.findall(r"self\.check_key_binding\s*\(", dispatch))
    if definitions != 1 or calls != 1:
        report.fail(
            "r3-bound-premises",
            f"R3 assumes check_key_binding has one definition and one call site; "
            f"found {definitions} and {calls}",
        )
        return

    report.ok(
        "r3-bound-premises",
        "bound is 2, the root key is a separate field, check_key_binding has "
        "one definition and one call site",
    )

def claim_rfc_0853(report: Report) -> None:
    """RFC-0853 §1.1 is extract-and-expand, and forbids the RFC 5869 form."""
    text = read(RFC_0853)
    if "NOT RFC 5869's HKDF" not in text:
        report.fail("rfc-0853-forbids-rfc-5869", "the forbidding statement is gone from RFC-0853")
        return
    if "extract-and-expand" not in text:
        report.fail("rfc-0853-forbids-rfc-5869", "RFC-0853 no longer names extract-and-expand")
        return
    report.ok("rfc-0853-forbids-rfc-5869", "extract-and-expand, substitution forbidden")


# The two shapes a publication takes: a struct literal carrying a literal list,
# and a struct literal or assignment carrying a list built elsewhere. Storage's
# decode and SQL paths name the field too, so the second pattern refuses `match`
# and requires the identifier to be the whole right-hand side.
PUBLISH_PATTERNS = (
    re.compile(r"verification_methods\s*:\s*(?:vec!\[|\[)"),
    re.compile(r"verification_methods\s*(?:=|:)\s*(?!match\b)[A-Za-z_][A-Za-z0-9_]*\s*[,;]"),
    re.compile(r"verification_methods\s*\.\s*(?:push|extend|insert)\s*\("),
)

# The one file whose whole purpose is to publish an operational key. It is the
# reach test: if neither pattern finds a publisher here, the extractors are
# broken and the zero below means nothing.
PUBLISH_REACH = "crates/octo-protocol/tests/tv_0979_operational_key_rotation.rs"


def claim_publication_surface_scope(report: Report) -> None:
    """Q5, Q7 and Q10: the handler-level request and its wire route exist, while
    no non-test caller constructs a derived method.

    Q5 and Q6 were wrong once each — Q5 said the resolver's request was the
    only producer, and Q6 called the bound saturated on the strength of a doc
    comment — so the fact is gated rather than asserted. RFC-0983's
    implementation landed `PublishMethodRequest::document`, and `v0.9` landed the
    wire route: `IDENTITY_PUBLISH_METHOD` is dispatched by
    `IdentityResolverNode::handle_envelope` to
    `RegisterHandler::handle_publication`. This check pins that state: it fails
    if a publisher appears outside the handler, if `handle_publication` is
    invoked outside the resolver node's envelope dispatch, if the payload kind is
    gone, or if the RFC stops stating the route and the absence of a non-test
    derived-method constructor. PUBLISH_REACH keeps the extractors from passing
    vacuously.
    """
    expected_prefix = "crates/octo-identity-resolver-node/src/handlers/registration.rs:"
    reach_hits = 0
    non_test: list[str] = []
    for path in rust_files():
        text = strip_cfg_test(read(path))
        if rel(path) == PUBLISH_REACH:
            reach_hits = sum(len(p.findall(text)) for p in PUBLISH_PATTERNS)
            continue
        if "tests" in path.parts:
            continue
        for pattern in PUBLISH_PATTERNS:
            for match in pattern.finditer(text):
                line = text[: match.start()].count("\n") + 1
                non_test.append(f"{rel(path)}:{line}")

    if reach_hits < 1:
        report.cannot(
            "publication-surface-scope",
            f"neither extractor found a publisher in {PUBLISH_REACH}; the "
            "extractors are broken, not the tree clean",
        )
        return
    if not non_test:
        report.fail(
            "publication-surface-scope",
            "the handler-level publisher is gone; Q5 and Q10 must be re-checked",
        )
        return
    unexpected = [site for site in non_test if not site.startswith(expected_prefix)]
    if unexpected:
        report.fail(
            "publication-surface-scope",
            "Q5 and Q10 are stale: a publisher outside the handler-level "
            f"publication request exists at {', '.join(sorted(set(unexpected)))}",
        )
        return

    callers: list[str] = []
    for path in rust_files():
        if "tests" in path.parts:
            continue
        text = strip_cfg_test(read(path))
        for match in re.finditer(r"\.handle_publication\s*\(", text):
            line = text[: match.start()].count("\n") + 1
            callers.append(f"{rel(path)}:{line}")
    if not callers:
        report.fail(
            "publication-surface-scope",
            "the publication wire route is gone; Q5 and Q10 must be re-checked",
        )
        return
    unexpected_callers = [
        c
        for c in callers
        if not c.startswith(
            "crates/octo-identity-resolver-node/src/node.rs:"
        )
    ]
    if unexpected_callers:
        report.fail(
            "publication-surface-scope",
            "Q5 and Q10 are stale: handle_publication is invoked outside the "
            f"resolver node's dispatch at {', '.join(sorted(set(unexpected_callers)))}",
        )
        return

    payload = read(PAYLOAD_KIND)
    if "IDENTITY_PUBLISH_METHOD" not in payload:
        report.fail(
            "publication-surface-scope",
            "the IDENTITY_PUBLISH_METHOD payload kind is gone; Q5 and Q10 must be re-checked",
        )
        return

    rfc = re.sub(r"\s+", " ", read(RFC))
    required = (
        "`IDENTITY_PUBLISH_METHOD` allocates the publication message",
        "`PublishMethodRequest::document()` builds a document carrying the one caller-supplied verification method",
        "no non-test caller constructs a derived method",
    )
    for phrase in required:
        if phrase not in rfc:
            report.fail(
                "publication-surface-scope",
                f"RFC-0979 no longer states {phrase!r}",
            )
            return
    report.ok(
        "publication-surface-scope",
        f"one handler-level publisher ({sorted(set(non_test))[0]}), wire route in node.rs, "
        "no non-test derived-method caller",
    )


def claim_coordinator_unwired(report: Report) -> None:
    """Q7: every construction site passes no write coordinator.

    Q7's exposure was overstated once — it described a remote filing that the
    coordinator step refuses — so the scope of the exposure is gated. A site
    that names a coordinator, rather than `None` or a pass-through of the
    field it already holds, changes what Q7 may claim.
    """
    text = strip_cfg_test(read(COORDINATOR_SITE))
    initializers = re.findall(r"write_coordinator\s*:\s*([^\n]*)", text)
    if not initializers:
        report.cannot(
            "coordinator-unwired",
            f"no write_coordinator initializer found in {rel(COORDINATOR_SITE)}; "
            "the extractor is broken",
        )
        return

    unwired = 0
    wired: list[str] = []
    for raw in initializers:
        value = raw.strip().rstrip(",").strip()
        if value.startswith("Option<"):
            continue  # the field declaration, not an initializer
        if value == "None":
            unwired += 1
            continue
        if value.endswith(".clone()"):
            continue  # a pass-through of a field the node already holds
        wired.append(value[:70])

    if unwired < 1:
        report.cannot(
            "coordinator-unwired",
            "no initializer passes None; the extractor's classification is "
            "wrong or the file moved",
        )
        return
    if wired:
        report.fail(
            "coordinator-unwired",
            "Q7's scope is stale: a construction site wires a coordinator "
            f"({', '.join(wired)})",
        )
        return
    report.ok(
        "coordinator-unwired",
        f"{unwired} site passes None, the rest pass the node's own field through",
    )




def claim_rfc0983_status(report: Report) -> None:
    """RFC-0979's R2/R7 text tracks RFC-0983's actual status.

    RFC-0983's acceptance requires RFC-0979 to admit the third root-key use
    and restore R7 (RFC-0983 §W10, Q6). The claim gate previously had no
    check for this status-dependent claim, so when the promotion landed,
    RFC-0979 still called RFC-0983 a Draft and still said R7 was withdrawn.
    That is the defect this check exists to catch.
    """
    accepted = re.search(r"^status:\s*(\w+)", read(RFC_0983)[:400], re.M)
    if accepted is None:
        report.cannot("rfc-0983-status-matches", "RFC-0983 frontmatter status not found")
        return
    status = accepted.group(1)
    # Version-history rows record what earlier published revisions said; an
    # earlier row stating that R7 was withdrawn is history, not a live claim.
    body = read(RFC).split("## Version History", 1)[0]
    rfc = re.sub(r"\s+", " ", body)
    stale = [
        "if RFC-0983 is accepted",
        "R7 stays withdrawn",
        "Both clauses are withdrawn",
        "Three Drafts close the gap",
        "Three Drafts",
        "A Draft now specifies",
        "limited to **two**",
        "R7 — withdrawn",
        "R7 is withdrawn",
        "does not restore R7",
    ]
    if status == "Accepted":
        for phrase in stale:
            if phrase in rfc:
                report.fail(
                    "rfc-0983-status-matches",
                    f"RFC-0983 is Accepted but RFC-0979 still says {phrase!r}",
                )
                return
        for required in (
            "limited to **three**",
            "RFC-0983 is now **Accepted**",
            "R7 — an operational key is published before it signs",
            "restored by RFC-0983's acceptance",
        ):
            if required not in rfc:
                report.fail(
                    "rfc-0983-status-matches",
                    f"RFC-0983 is Accepted but RFC-0979 lacks {required!r}",
                )
                return
    elif status == "Draft":
        if "if RFC-0983 is accepted" not in rfc:
            report.fail(
                "rfc-0983-status-matches",
                "RFC-0983 is Draft but RFC-0979 no longer conditions the amendment on acceptance",
            )
            return
    else:
        report.cannot("rfc-0983-status-matches", f"unrecognised RFC-0983 status {status!r}")
        return
    report.ok("rfc-0983-status-matches", f"R2 and R7 track RFC-0983 status {status}")


def claim_q1_census_scope(report: Report) -> None:
    """Q1's census caption matches what the table prints, and its call sites are calls.

    The caption said "every resolved label passed as the salt" while the table
    printed only the thirteen absent labels; a reader re-deriving the stated
    scope got twenty. A prior review round recorded this and it was not
    applied, so the check now reads the table itself: thirteen rows, the
    total stated, and no call-site cell pointing at a declaration line.
    """
    raw = read(RFC)
    rfc = re.sub(r"\s+", " ", raw)
    required = [
        "Non-test code passes **20** resolved labels",
        "**13 absent**",
        "**7 present**",
        "The labels **absent** from RFC-0858 §4.1's table",
    ]
    for phrase in required:
        if phrase not in rfc:
            report.fail("q1-census-scope", f"RFC-0979 no longer states {phrase!r}")
            return
    rows = []
    for line in raw.splitlines():
        m = re.match(r"^\|\s*`([^`]+)`\s*\|\s*([^|]+?)\s*\|\s*(no[^|]*)\|", line)
        if m:
            rows.append((m.group(1), m.group(2), m.group(3).strip()))
    if len(rows) != 13:
        report.fail(
            "q1-census-scope",
            f"the absent-label table has {len(rows)} rows, RFC-0979 says thirteen",
        )
        return
    for label, site, verdict in rows:
        if not verdict.startswith("no"):
            report.fail("q1-census-scope", f"absent-label row {label} is marked {verdict!r}")
            return
        refs = re.findall(r"([A-Za-z0-9_./-]+\.rs):(\d+(?:,\d+)*)", site)
        if not refs:
            report.fail("q1-census-scope", f"absent-label row {label} cites no call-site line")
            return
        for path, nums in refs:
            source_path = ROOT / path
            try:
                lines = read(source_path).splitlines()
            except Unverifiable as exc:
                report.cannot("q1-census-scope", str(exc))
                return
            for num in (int(n) for n in nums.split(",")):
                if num < 1 or num > len(lines):
                    report.fail("q1-census-scope", f"{path}:{num} is outside the file")
                    return
                text = lines[num - 1]
                if re.match(r"^\s*(?:pub\s+)?const\s+", text):
                    report.fail(
                        "q1-census-scope",
                        f"{path}:{num} is a constant declaration, not a call site",
                    )
                    return
                callish = (
                    "hkdf_blake3(" in text
                    or "hkdf_expand(" in text
                    or f'"{label}"' in text
                    or re.search(r"\b[A-Z][A-Z0-9_]*(?:_DOMAIN|_LABEL)\b", text)
                )
                if not callish:
                    report.fail(
                        "q1-census-scope",
                        f"{path}:{num} carries neither a primitive call nor a label/domain: {text.strip()!r}",
                    )
                    return
    report.ok("q1-census-scope", "20 resolved labels = 13 absent + 7 present, 13 call-site rows")


def claim_q5_producer_scope(report: Report) -> None:
    """Q5 names both non-test write-side DidDocument producers, and their shapes hold.

    The claim previously called `RegisterRequest::document` the only non-test
    DidDocument producer at all; the storage read paths resolve, list and
    resolve_in_chain also construct DidDocument, so the qualifier was added.
    RFC-0983's implementation then added `PublishMethodRequest::document` as a
    second non-test write-side producer, so the count moved from one to two and
    the shapes of both are checked here.
    """
    rfc = re.sub(r"\s+", " ", read(RFC))
    required = (
        "There are now two non-test **write-side** `DidDocument` producers in the workspace",
        "`IDENTITY_PUBLISH_METHOD` allocates the publication message",
    )
    for phrase in required:
        if phrase not in rfc:
            report.fail("q5-producer-scope", f"Q5 no longer states {phrase!r}")
            return
    if "only non-test **write-side** `DidDocument` producer" in rfc:
        report.fail("q5-producer-scope", "Q5 again claims a single write-side producer")
        return
    if "only non-test `DidDocument` producer" in rfc:
        report.fail("q5-producer-scope", "Q5 again claims the unqualified producer scope")
        return

    handler = read(REGISTRATION_HANDLER)
    documents = re.findall(
        r"pub fn document\(&self\) -> DidDocument \{(.*?)\n    \}",
        handler,
        re.S,
    )
    if len(documents) != 2:
        report.cannot(
            "q5-producer-scope",
            f"expected two write-side document() producers in {rel(REGISTRATION_HANDLER)}, "
            f"found {len(documents)}",
        )
        return
    register_doc, publish_doc = documents
    if "..Default::default()" not in register_doc or "verification_methods" in register_doc:
        report.fail(
            "q5-producer-scope",
            "Q5 says RegisterRequest::document leaves verification_methods empty; "
            "the source no longer matches",
        )
        return
    if "verification_methods: vec![self.verification_method.clone()]" not in publish_doc:
        report.fail(
            "q5-producer-scope",
            "Q5 says PublishMethodRequest::document carries one caller-supplied method; "
            "the source no longer matches",
        )
        return

    registry = read(DID_REGISTRY)
    missing = [name for name in ("fn resolve", "fn list", "fn resolve_in_chain") if name not in registry]
    if missing:
        report.cannot(
            "q5-producer-scope",
            f"read-path constructors not found in {rel(DID_REGISTRY)}: {missing}",
        )
        return
    report.ok(
        "q5-producer-scope",
        "two write-side producers verified (empty registration doc, one-method publication doc) "
        "and read paths verified",
    )


def claim_provenance_producer_scope(report: Report) -> None:
    """Q5: the derived constructors populate provenance and no non-test caller invokes them."""
    rich = read(RICH_DOCUMENT)
    for needle in (
        "pub fn derived(",
        "pub fn ed25519_derived(",
        "Self::derived(",
        "method.derivation = Some(OperationalKeyProvenance",
    ):
        if needle not in rich:
            report.cannot(
                "provenance-producer-scope",
                f"derived-constructor marker {needle!r} not found in {rel(RICH_DOCUMENT)}",
            )
            return

    callers: list[str] = []
    for path in rust_files():
        if "tests" in path.parts or path == RICH_DOCUMENT:
            continue
        text = strip_cfg_test(read(path))
        for pattern in (
            r"VerificationMethod::(?:ed25519_)?derived\s*\(",
            r"(?<!::)\bed25519_derived\s*\(",
        ):
            for match in re.finditer(pattern, text):
                line = text[: match.start()].count("\n") + 1
                callers.append(f"{rel(path)}:{line}")
    if callers:
        report.fail(
            "provenance-producer-scope",
            "Q5 is stale: a non-test caller invokes a derived constructor at "
            f"{', '.join(sorted(set(callers)))}",
        )
        return

    rfc = re.sub(r"\s+", " ", read(RFC))
    required = (
        "`VerificationMethod::derived` and `ed25519_derived` populate the provenance",
        "no non-test caller invokes either constructor",
    )
    for phrase in required:
        if phrase not in rfc:
            report.fail(
                "provenance-producer-scope",
                f"RFC-0979 no longer states {phrase!r}",
            )
            return
    report.ok(
        "provenance-producer-scope",
        "derived constructors populate provenance; zero non-test callers",
    )


def claim_write_boundary_enforces_methods(report: Report) -> None:
    """Q6: the write boundary refuses an over-bound method set rather than persisting it."""
    registry = read(REGISTRY)
    if "validate_methods(public_key, &doc.verification_methods)" not in registry:
        report.fail(
            "write-boundary-enforces-methods",
            "validate_document_write no longer calls validate_methods",
        )
        return
    storage = read(DID_REGISTRY)
    for needle in (
        "fn register_in_chain",
        "validate_document_write(public_key, &doc, authorization)",
        "enforce_epoch_rules(existing.as_ref(), &doc)",
    ):
        if needle not in storage:
            report.fail(
                "write-boundary-enforces-methods",
                f"{rel(DID_REGISTRY)} no longer contains {needle!r}",
            )
            return
    memory = read(IN_MEMORY)
    for needle in (
        "validate_document_write(public_key, &doc, authorization)",
        "enforce_epoch_rules(stored.as_ref(), &doc)",
    ):
        if needle not in memory:
            report.fail(
                "write-boundary-enforces-methods",
                f"{rel(IN_MEMORY)} no longer contains {needle!r}",
            )
            return
    rfc = re.sub(r"\s+", " ", read(RFC))
    phrase = "an over-bound set is now refused as `InvalidMethodSet` before anything is persisted"
    if phrase not in rfc:
        report.fail("write-boundary-enforces-methods", f"RFC-0979 no longer states {phrase!r}")
        return
    report.ok(
        "write-boundary-enforces-methods",
        "validate_document_write, register_in_chain and the in-memory registry enforce the method set",
    )


# --------------------------------------------------------------------------
# Severity floor
# --------------------------------------------------------------------------


def finding_sources() -> list[Path]:
    """The RFC, plus any review document that names it."""
    sources = [RFC]
    if REVIEWS.is_dir():
        for path in sorted(REVIEWS.rglob("*.md")):
            try:
                text = path.read_text(encoding="utf-8")
            except OSError:
                continue
            if "0979" in text:
                sources.append(path)
    return sources


def classify(row: str, severity: str) -> tuple[str, list[str], list[str], bool]:
    """Return (severity, sweep reasons, meta reasons, anchored) for one row."""
    sweep = [label for pattern, label in SWEEP_SIGNATURES if re.search(pattern, row, re.I)]
    meta = [label for pattern, label in META_SIGNATURES if re.search(pattern, row, re.I)]
    return severity, sweep, meta, bool(ANCHOR.search(row))


def severity_floor(report: Report, sources: list[Path] | None = None) -> None:
    rows = 0
    counted = {"CRITICAL": 0, "HIGH": 0}
    sweep_excluded = 0
    meta_excluded = 0
    for path in sources if sources is not None else finding_sources():
        try:
            text = read(path)
        except Unverifiable as exc:
            report.cannot("severity-floor", str(exc))
            return
        for _line_no, raw, cells, severity in findings_rows(text):
            # A summary row for a finding of another RFC in a multi-RFC review
            # document is not a finding of this RFC.
            other = re.match(r"R\d+-(\d+)", cells[0])
            if other and other.group(1) != "0979":
                continue
            severity, sweep, meta, anchored = classify(raw, severity)
            rows += 1
            if severity not in ("CRITICAL", "HIGH"):
                continue
            if sweep:
                sweep_excluded += 1
                report.fail(
                    "severity-floor",
                    f"{rel(path)}: a {severity} row is sweep "
                    f"({', '.join(sorted(set(sweep)))}): {raw[:90]}",
                )
                continue
            if meta:
                meta_excluded += 1
                report.fail(
                    "severity-floor",
                    f"{rel(path)}: a {severity} row is meta "
                    f"({', '.join(sorted(set(meta)))}): {raw[:90]}",
                )
                continue
            if not anchored:
                report.fail(
                    "severity-floor",
                    f"{rel(path)}: a {severity} row names no symbol and no section: "
                    f"{raw[:90]}",
                )
                continue
            counted[severity] += 1

    if rows == 0:
        print("  NOTE  severity-floor: no findings rows exist, so the floor verified nothing")
        return
    report.checks += 1
    print(
        f"  ok    severity-floor: {rows} graded rows, "
        f"{counted['CRITICAL']} CRITICAL and {counted['HIGH']} HIGH counted, "
        f"{sweep_excluded} sweep and {meta_excluded} meta rows excluded from the counts"
    )


def main() -> int:
    report = Report()
    print(f"RFC-0979 claim gate ({rel(RFC)})")
    print("\nmeasured claims")
    for claim in (
        claim_label,
        claim_purposes,
        claim_info_length,
        claim_length_prefix,
        claim_vectors,
        claim_primitive_count,
        claim_derivation_count,
        claim_primitive_is_layer_a,
        claim_reachability,
        claim_rfc_0853,
        claim_publication_surface_scope,
        claim_coordinator_unwired,
        claim_bound_premises,
        claim_rfc0983_status,
        claim_q1_census_scope,
        claim_q5_producer_scope,
        claim_provenance_producer_scope,
        claim_write_boundary_enforces_methods,
    ):
        try:
            claim(report)
        except Unverifiable as exc:
            report.cannot(claim.__name__, str(exc))

    print("\nseverity floor")
    severity_floor(report)

    print()
    if report.unverifiable:
        for item in report.unverifiable:
            print(f"UNVERIFIABLE: {item}")
        return 2
    if report.failures:
        for item in report.failures:
            print(f"FAIL: {item}")
        return 1
    print(f"clean ({report.checks} checks)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
