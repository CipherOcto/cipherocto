#!/usr/bin/env python3
"""Sweep-completeness guard for load-bearing cross-document claims.

Round 1 and round 2 of the RFC-0979/0983/0984/0985 adversarial review both
failed for the same structural reason: a claim is asserted at several sites
across several documents, and a fix pass corrects one site and leaves the
others. The finding recurs because the *claim* was never swept, only the
*finding* was fixed.

This guard makes the sweep checkable. For each registered claim it scans the
whole RFC corpus for phrasing that asserts the superseded state, and fails if
any survives. A fix pass is complete when this exits 0.

House rules honoured:
  - a guard that cannot fail is not a gate -> the registry is non-empty and
    each entry carries a live stale pattern
  - an unmeasured metric is null, never 0 -> the reach test reports the probe
    count and refuses to pass on an empty scan
  - a guard that cannot read a path reports rather than passes -> an unreadable
    file is an error, not a skip

Version-history rows are excluded: a historical record of a withdrawn claim is
correct and must not be flagged. A row is treated as history when it sits under
a `## Version History` heading and starts with a version cell.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RFC_GLOB = "rfcs/**/*.md"

VERSION_CELL = re.compile(r"^\|\s*\d+\.\d+\.\d+\s*\|")
HISTORY_HEADING = re.compile(r"^#{2,6}\s+Version History\s*$", re.I)

# A line that records a withdrawal rather than asserting the claim. A stale
# pattern inside one of these is the correction, not the defect.
#
# This is applied to the SENTENCE CONTAINING THE MATCH, never to the whole scan
# window. Applying it to the window was a real bug: a stale assertion that
# immediately follows a withdrawn sentence ("...and that is wrong. A
# `VerificationMethod` has no field that can carry `key_epoch`") inherited the
# preceding sentence's exemption and was reported clean. Round 3 measured that
# failure; this scoping is the fix.
WITHDRAWAL_CONTEXT = re.compile(
    r"earlier revision|withdrawn|withdraws|no longer|an earlier|this revision "
    r"corrected|was wrong|is wrong|corrected to",
    re.I,
)

# Sentence terminator: a period, question or exclamation mark, optionally
# followed by markdown emphasis or closing brackets, then whitespace or
# end-of-string. Without the emphasis allowance "is wrong.** A ..." does not
# terminate, and the sentence containing a stale assertion absorbs the preceding
# withdrawn one — which is exactly the masking round 3 measured.
_SENTENCE_END = re.compile(r"[.?!][*_`\]\)\"']*(?=\s|$)")


def sentence_around(text: str, start: int, end: int) -> str:
    """Return the sentence containing the span [start, end) of `text`.

    Used to scope an exemption to the assertion itself. A withdrawal marker in a
    neighbouring sentence says nothing about this one.
    """
    left = 0
    for m in _SENTENCE_END.finditer(text, 0, start):
        left = m.end()
    right = len(text)
    m = _SENTENCE_END.search(text, end)
    if m:
        right = m.start() + 1
    return text[left:right]


@dataclass
class Claim:
    cid: str
    summary: str
    authoritative: str
    stale: list[str]
    files: list[str] = field(default_factory=lambda: ["rfcs/**/*.md"])
    allow_withdrawal_context: bool = True
    # Patterns that mark a line as legitimate despite matching `stale`. A claim's
    # own authoritative statement, or a cell that names both sides of a pair, is
    # not a stale site. Over-matching is the defect class this guard exists to
    # prevent elsewhere, so it is not permitted here either.
    not_context: list[str] = field(default_factory=list)
    # A literal that this claim's patterns MUST match. The reach test plants
    # one probe per claim and requires scan() to find every claim, so a
    # partially dead pattern list fails rather than passing on the survivors.
    probe: str = ""


CLAIMS: list[Claim] = [
    Claim(
        cid="verification-method-carries-derivation",
        summary=(
            "VerificationMethod carries derivation: Option<OperationalKeyProvenance>, "
            "whose key_epoch is the field RFC-0979 R3 and RFC-0983 W6 both say is missing."
        ),
        authoritative="crates/octo-ident/src/rich_document.rs:274-311",
        stale=[
            r"no field that can carry `key_epoch`",
            r"needs and does not have",
            r"`VerificationMethod` gains a field",
        ],
        probe='no field that can carry `key_epoch`',
    ),
    Claim(
        cid="revoked-at-unit-is-an-epoch-index",
        summary=(
            "revoked_at's unit is an epoch index, defined by RFC-0985 §C8 and carried "
            "by the landed type. No site may still call it undefined."
        ),
        authoritative="rfcs/draft/networking/0979-...:310; crates/octo-ident/src/rich_document.rs:258-273",
        stale=[
            r"unit remains undefined",
            r"Until an RFC defines it",
            r"does not yet carry an epoch index",
        ],
        probe="`revoked_at`'s unit remains undefined",
    ),
    Claim(
        cid="no-precedent-overclaim",
        summary=(
            "RFC-0985 §C11.1 withdrew 'every surveyed precedent refuses rather than "
            "defaults' and recorded Cosmos shipping DefaultGenesis. No site may assert it."
        ),
        authoritative="rfcs/accepted/networking/0985-the-configuration-carrier.md:1101-1122",
        stale=[
            r"[Ee]very (surveyed )?precedent[^.\n]{0,80}refuses rather than defaults",
        ],
        probe='every precedent refuses rather than defaults',
    ),
    Claim(
        cid="genesis-omitting-a-regime-is-unrepresentable",
        summary=(
            "retention_regime is non-optional and BindingRegime has no unset variant, so a "
            "genesis omitting a regime is unrepresentable. UnconfiguredChain is the refusal "
            "for a chain with no ChainGenesis record at all."
        ),
        authoritative="rfcs/accepted/networking/0985-the-configuration-carrier.md:1133",
        stale=[
            r"genesis (that )?omits a regime",
            r"whose genesis material omits a regime",
        ],
        not_context=[
            r"unrepresentable",
        ],
        probe='a chain whose genesis omits a regime',
    ),
    Claim(
        cid="chainid-row-keying-is-an-implementation-property",
        summary=(
            "ChainId keys the shipped storage's document rows, but the trait's default "
            "register_in_chain ignores _chain_id, so chain-keying is an implementation "
            "property and not a trait guarantee."
        ),
        authoritative="rfcs/accepted/networking/0985-the-configuration-carrier.md:1199; crates/octo-ident/src/registry.rs:274-282",
        stale=[
            r"`ChainId` already key the registry's rows",
            # The same claim restated in other words. A claim registry matches
            # phrasing, not meaning, so a restatement escapes a pattern that was
            # written from the first site. This entry exists because that is how
            # the second site survived the first sweep.
            r"chain namespacing is already the row key",
        ],
        not_context=[
            r"trait guarantee",
            r"implementation property",
        ],
        probe="`ChainId` already key the registry's rows",
    ),
    Claim(
        cid="register-in-chain-is-the-enforcement-body",
        summary=(
            "RFC-0983 §W4.1 forces register to delegate to register_in_chain, so the one "
            "enforcement body is register_in_chain. A boundary named on register alone "
            "lets every chain-scoped write bypass it."
        ),
        authoritative="rfcs/accepted/networking/0983-authorized-writes-to-a-did-document.md:453-471",
        stale=[
            r"`DidRegistry::register`, which resolves the policy",
            r"\|\s*Storage boundary\s*\|\s*`DidRegistry::register`\s*\|",
        ],
        not_context=[
            r"register_in_chain",
        ],
        probe='`DidRegistry::register`, which resolves the policy',
    ),
    Claim(
        cid="binding-regime-spelling-is-one-set",
        summary=(
            "RFC-0984 allocates the closed regime set. RFC-0985's enum claims to mirror "
            "that allocation while using a different spelling from RFC-0984's own table."
        ),
        authoritative="rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md:527-529",
        stale=[
            r"\bCHAIN_FIXED\b",
            r"\bDOCUMENT_NAMED\b",
            r"\bSCOPE_MAPPED\b",
        ],
        files=["rfcs/draft/networking/0985-*.md"],
        not_context=[
            # A cross-reference to RFC-0984's own spelling is a citation, not a
            # second spelling of the set.
            r"RFC-0984",
        ],
        probe='the CHAIN_FIXED regime',
    ),
    Claim(
        cid="payload-kind-band-matches-its-cited-sources",
        summary=(
            "octo-scope's is_canonical is 0x0001..=0x0004 and 0x0005..=0x00FF is reserved. "
            "RFC-0985 §C4 claims to follow that source and RFC-0984, then states a third band."
        ),
        authoritative="crates/octo-scope/src/lib.rs:71-72; rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md:116",
        stale=[
            r"canonical `0x0001\.\.=0x00FF` allocated by RFC",
        ],
        probe='canonical `0x0001..=0x00FF` allocated by RFC',
    ),
    Claim(
        cid="scope-kind-band-is-0001-to-0004",
        summary=(
            "ScopeKind's canonical band is 0x0001..=0x0004 with 0x0005..=0x00FF reserved, "
            "because RFC-0985 §C10 allocated IDENTITY at 0x0004. Asserted at five sites "
            "across two RFCs, so a change to the band has five places to miss."
        ),
        authoritative="crates/octo-scope/src/lib.rs:64,67,71-72,83-84",
        stale=[
            r"canonical `0x0001\.\.=0x0003`",
            r"reserved `0x0004\.\.=0x00FF`",
            r"`0x0004\.\.=0x00FF` reserved",
        ],
        not_context=[
            # The superseded band is quoted in the correction itself.
            r"an earlier revision",
            r"stopped being true",
        ],
        probe='canonical `0x0001..=0x0003`',
    ),
    Claim(
        cid="decision-type-discriminants-are-one-based",
        summary=(
            "DecisionType is #[repr(u16)] with 1-based discriminants Admission=0x0001 "
            "through ParticipantExpulsion=0x0007. A 0-based pin derives a different "
            "proposal preimage for the same proposal."
        ),
        authoritative="crates/octo-governance-core/src/proposal.rs:77-89",
        stale=[
            r"Admission\s*=\s*0\b",
            r"RoleAssignment\s*=\s*1\b",
            r"ParticipantExpulsion\s*=\s*6\b",
        ],
        not_context=[
            # A withdrawal or a citation of the source's own wrong doc comment.
            r"an earlier revision",
            r"withdrawn",
            r"doc comment",
        ],
        probe='Admission=0',
    ),
]


def iter_history_masked(path: Path) -> list[tuple[int, str]]:
    """Yield (lineno, line) with version-history rows blanked out."""
    out: list[tuple[int, str]] = []
    in_history = False
    for i, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
        if HISTORY_HEADING.match(line.strip()):
            in_history = True
        elif line.startswith("## ") and not HISTORY_HEADING.match(line.strip()):
            in_history = False
        if in_history and VERSION_CELL.match(line.strip()):
            out.append((i, ""))
            continue
        out.append((i, line))
    return out


def windows(lines: list[tuple[int, str]], span: int = 2):
    """Yield (lineno, text) where text joins `span` consecutive lines.

    A claim wrapped across a line break is still one assertion. A purely
    line-based scan silently misses it — the under-match defect already filed
    against lint-rfc-anchors — so every pattern is tested against a window.
    """
    for i, (lineno, line) in enumerate(lines):
        if not line:
            continue
        parts = [line]
        for j in range(i + 1, min(i + span, len(lines))):
            nxt = lines[j][1]
            if not nxt:
                break
            parts.append(nxt)
        yield lineno, " ".join(parts)


def scan(root: Path = REPO) -> tuple[list[tuple[str, str, Path, int, str]], list[str]]:
    findings: list[tuple[str, str, Path, int, str]] = []
    errors: list[str] = []
    compiled = {c.cid: [re.compile(p) for p in c.stale] for c in CLAIMS}
    exempt = {c.cid: [re.compile(p) for p in c.not_context] for c in CLAIMS}

    corpus: dict[Path, list[tuple[int, str]]] = {}

    def load(path: Path) -> list[tuple[int, str]]:
        if path not in corpus:
            try:
                corpus[path] = iter_history_masked(path)
            except OSError as exc:
                errors.append(f"cannot read {path}: {exc}")
                corpus[path] = []
        return corpus[path]

    for claim in CLAIMS:
        targets: list[Path] = []
        for pattern in claim.files:
            targets.extend(sorted(root.glob(pattern if "/" in pattern else RFC_GLOB)))
        seen: set[Path] = set()
        for path in targets:
            if path in seen:
                continue
            seen.add(path)
            last_hit: dict[str, int] = {}
            for lineno, line in windows(load(path)):
                for rx in compiled[claim.cid]:
                    m = rx.search(line)
                    if not m:
                        continue
                    # Scope both exemptions to the sentence holding the match. A
                    # marker in an adjacent sentence says nothing about this one.
                    sentence = sentence_around(line, m.start(), m.end())
                    if claim.allow_withdrawal_context and WITHDRAWAL_CONTEXT.search(sentence):
                        continue
                    if any(ex.search(sentence) for ex in exempt[claim.cid]):
                        continue
                    # A span-2 window matches at both start positions of one
                    # wrapped assertion. Report the run once.
                    if lineno - last_hit.get(rx.pattern, -99) <= 1:
                        last_hit[rx.pattern] = lineno
                        break
                    last_hit[rx.pattern] = lineno
                    findings.append((claim.cid, rx.pattern, path, lineno, line.strip()[:160]))
                    break
    return findings, errors


def reach_test() -> tuple[bool, str]:
    """Prove the scanner still matches, by running the real scanner on a fixture.

    Round 3 measured that the previous version of this test did NOT test the
    scanner: it re-implemented matching with its own literals against two live
    RFCs and never called `scan()`. Replacing every pattern in `scan()` with a
    never-matching literal still printed "reach test ok" and exited 0. The
    mechanism intended to prevent vacuity was itself vacuous.

    It was also corpus-coupled: it required stale phrasing to survive in two
    live RFCs, so a genuinely completed sweep would have made the guard return
    exit 2 forever.

    This version builds a fixture the guard OWNS, plants one stale assertion per
    claim, and calls the real `scan()` against it. A dead claim, a dead
    window, or a dead exemption all fail here, and the corpus under test is
    not involved.

    The probe is per claim and not per pattern: a claim whose pattern list
    loses one pattern still matches through the others, so this test proves
    that every claim is reachable and not that every pattern is alive.
    """
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        target_dir = root / "rfcs" / "draft" / "networking"
        target_dir.mkdir(parents=True, exist_ok=True)
        body = ["# Reach fixture — owned by the guard, never the corpus", ""]
        for claim in CLAIMS:
            if not claim.probe:
                return False, f"reach test: claim {claim.cid!r} declares no probe, so it cannot be reach-tested"
            body.append(f"- {claim.probe}")
        body.append("")
        # Both fixture names, because one claim scopes its glob to RFC-0985.
        for name in ("0983-fixture.md", "0985-fixture.md"):
            (target_dir / name).write_text("\n".join(body), encoding="utf-8")

        findings, errors = scan(root=root)
        if errors:
            return False, f"reach test could not read its own fixture: {errors[0]}"
        if not findings:
            return False, (
                "reach test planted a probe for every claim and scan() found 0. The scanner is "
                "dead: a clean corpus report would mean nothing."
            )
        covered = {cid for cid, _, _, _, _ in findings}
        missing = [c.cid for c in CLAIMS if c.cid not in covered]
        if missing:
            return False, (
                f"reach test: scan() found no planted probe for {len(missing)} claim(s) — "
                f"{', '.join(missing)}. Those patterns are dead, and a clean corpus report "
                "would not cover them."
            )
        return True, (
            f"reach test ok: scan() found a planted probe for all {len(CLAIMS)}/{len(CLAIMS)} "
            "claims in a fixture the guard owns"
        )


def main() -> int:
    ok, msg = reach_test()
    print(f"reach      {msg}")
    if not ok:
        print("FAIL: reach test did not pass; refusing to report a clean corpus")
        return 2

    findings, errors = scan()

    if errors:
        for e in errors:
            print(f"ERROR      {e}")
        print("FAIL: a path could not be read; reporting rather than passing")
        return 2

    print(f"claims     {len(CLAIMS)} registered, {sum(len(c.stale) for c in CLAIMS)} stale patterns")

    if not findings:
        print("sweeps     ok    every registered claim is swept across the corpus")
        return 0

    by_claim: dict[str, list[tuple[str, Path, int, str]]] = {}
    for cid, pattern, path, lineno, line in findings:
        by_claim.setdefault(cid, []).append((pattern, path, lineno, line))

    print(f"sweeps     {len(findings)} stale site(s) across {len(by_claim)} claim(s)")
    print()
    for claim in CLAIMS:
        rows = by_claim.get(claim.cid)
        if not rows:
            continue
        print(f"  {claim.cid}")
        print(f"    authoritative: {claim.authoritative}")
        for pattern, path, lineno, line in rows:
            rel = path.relative_to(REPO)
            print(f"    STALE {rel}:{lineno}  /{pattern}/")
            print(f"          {line}")
        print()

    print(f"FAIL: {len(findings)} stale site(s); the sweep is incomplete")
    return 1


if __name__ == "__main__":
    sys.exit(main())
