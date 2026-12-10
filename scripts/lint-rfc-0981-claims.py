#!/usr/bin/env python3
"""Guard RFC-0981's own claim-sites against derived-section drift.

Across rounds 8, 9 and 10 the dominant defect was not a design error. It was
a rule change that did not reach the sections derived from it: a withdrawn
claim surviving in a table, a threat row, a test vector or a disposition
cell, while the rule text and §Status both recorded the sweep as delivered.
A review round rediscovers that every time, at a cost of one round each.

This gate makes the defect class mechanical. It holds two registers.

MEASURED CLAIMS
    Numbers and structural facts the RFC asserts about source. Each is
    recomputed from source on every run. If source moved, the RFC's claim
    is stale and the gate fails, forcing the prose to be re-checked.

    A claim whose source cannot be read is REPORTED, never passed. A guard
    that cannot read a path is not a guard.

    Every extractor also asserts a floor. A discovery rule that under-matches
    is the recorded failure mode of the m15 guard, so a count of zero is
    treated as a broken extractor rather than a pass.

FORBIDDEN PHRASES
    Phrases a rule change made stale. Each is allowed only where the document
    quotes it as withdrawn or corrected; a window around the line is searched
    for a quoting marker, because the sentence that quotes a phrase often
    sits on the line after it.

    These have no baseline. They are expected to be clean, and a new
    occurrence outside a quoting context fails.

Usage:
    lint-rfc-0981-claims.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RFC = ROOT / "rfcs/draft/networking/0981-a-discovery-kind-may-be-admitted-under-a-broadcast-recipient.md"

# --------------------------------------------------------------------------
# Measured claims.
#
# `count` receives the source text and returns an int. `expected` is what the
# RFC's prose asserts. `floor` is the smallest value that still means the
# extractor found what it was looking for; below it the extractor is broken.
# --------------------------------------------------------------------------

HANDLER = "crates/quota-router-core/src/node/handler.rs"
DISPATCH = "crates/octo-protocol/src/dispatch.rs"

MEASURED = [
    {
        "id": "d2-eleven-kinds",
        "what": "kinds dispatched by on_receive's New branch (D2's anchor)",
        "path": HANDLER,
        "count": lambda t: len(re.findall(r"k if k == &", t)),
        "expected": 11,
        "floor": 11,
        "consequence": "D2 anchors the served-kind set on this match. A change here "
        "invalidates §Rule D2, the per-receiver table and TV-0981-2.",
    },
    {
        "id": "legacy-discriminators",
        "what": "legacy discriminators the Legacy branch dispatches (D10 deletes them)",
        "path": HANDLER,
        "count": lambda t: len(re.findall(r"^\s+0x[0-9A-Fa-f]{2} =>", t, re.M)),
        "expected": 7,
        "floor": 7,
        "consequence": "D10 deletes the legacy branch for every kind. A change here "
        "invalidates §Rule D10 and the RFC-0870 amendment.",
    },
    {
        "id": "refdispatcher-new-call-sites",
        "what": "ReferenceDispatcher::new call sites tree-wide",
        "path": None,  # multi-file; handled by `count_paths`
        "count_paths": ("crates", "octo-transport"),
        "needle": "ReferenceDispatcher::new(",
        "expected": 23,
        "floor": 20,
        "consequence": "v0.10 fabricated a fourteen-call-site blast radius here. "
        "The number is load-bearing for the fence-carrier claim that the "
        "builder changes no call site.",
    },
    {
        "id": "seen-nonces-uncapped",
        "what": "cap constants on ValidationCache.seen_nonces (FW-0981-7 says none)",
        "path": None,
        "count_paths": ("crates",),
        "needle": "MAX_SEEN_NONCES",
        "expected": 0,
        "floor": 0,
        "invert": True,
        "consequence": "FW-0981-7 records seen_nonces as uncapped. If a cap lands, "
        "FW-0981-7's premise is closed and the RFC must say so.",
    },
    {
        "id": "seen-envelope-ids-cap",
        "what": "MAX_SEEN_ENVELOPE_IDS value (the one bounded set, for contrast)",
        "path": DISPATCH,
        "count": lambda t: int(m.group(1).replace("_", ""))
        if (m := re.search(r"MAX_SEEN_ENVELOPE_IDS\s*:\s*usize\s*=\s*([0-9_]+)", t))
        else -1,
        "expected": 65536,
        "floor": 1,
        "consequence": "The RFC contrasts the bounded envelope-id set with the "
        "uncapped nonce map. If the cap moves, the contrast must be re-measured.",
    },
]

# --------------------------------------------------------------------------
# Forbidden phrases.
#
# `allow` is a regex searched in a window around the line. A line whose window
# matches is quoting the phrase as withdrawn or corrected, which is the one
# legitimate use. An empty `allow` means no quoting context excuses it.
# --------------------------------------------------------------------------

QUOTING = (
    r"(?i)(withdraw|unsatisfiable|measured|named site|downstream of|restated"
    r"|corrected|fabricated|false|reversed|no longer|previously|earlier revision"
    r"|this cell|that clause|was false|stale|does not exist|no such)"
)

FORBIDDEN = [
    {
        "id": "d9-charge-site",
        "phrase": "before the `New`-branch dispatch",
        "allow": QUOTING,
        "why": "D9's charge moved to the first statement of on_receive, before "
        "classify_envelope. The old site is downstream of classify_envelope and "
        "the borsh decode. Round 10 found it surviving at eight derived sites.",
    },
    {
        "id": "d2-private-field",
        "phrase": "private `broadcast_admitted_kinds`",
        "allow": QUOTING,
        "why": "The private-field requirement was withdrawn in v0.11: privacy "
        "removes the setter but not the caller-supplied constructor argument. "
        "Round 10 found it surviving at §Algorithms, §Impact, §Rationale and "
        "§Dependencies.",
    },
    {
        "id": "d2-closed-set",
        "phrase": "closed set, a private field",
        "allow": QUOTING,
        "why": "D2 claims the anchor and the set, not closure (FW-0981-6).",
    },
    {
        "id": "d7c-one-override",
        "phrase": "the one override",
        "allow": QUOTING,
        "why": "There are two harness senders overriding send_to_peer outside "
        "cfg(test), and both confine delivery to one inbox. Round 10 found the "
        "singular claim surviving at the Implicit Assumptions Audit row.",
    },
    {
        "id": "d7c-confines-nothing",
        "phrase": "confines nothing",
        "allow": QUOTING,
        "why": "Both harness senders confine delivery to exactly one inbox. The "
        "claim that the override carries no confinement was false on both counts.",
    },
    {
        "id": "d7c-peerunbound",
        "phrase": "returns `PeerUnbound` otherwise",
        "allow": QUOTING,
        "why": "The e2e sender returns Unsupported, not PeerUnbound, and "
        "NodeTransport::send_to_peer treats Unsupported as try-the-next-sender. "
        "The difference is load-bearing for sender selection.",
    },
    {
        "id": "rfc0870-section",
        "phrase": "NodeEnvelope Version Tag Migration",
        "allow": r"corrected to §NodeEnvelope Version Tag",
        "why": "RFC-0870 has no such heading. The section is NodeEnvelope Version "
        "Tag, whose Migration paragraph is inline. Cited three times in error. "
        "The phrase is permitted only in the sentence that names the correction, "
        "so the round-10 finding row can quote the defect it reports.",
    },
    {
        "id": "d9b-charges-budget",
        "phrase": "D9b charges the global budget",
        "allow": "",
        "why": "D9 charges the budget. D9b governs only which reservation set a "
        "frame enters, and its own rule text says so.",
    },
    {
        "id": "fabricated-call-sites",
        "phrase": "fourteen-call-site",
        "allow": QUOTING,
        "why": "The number was fabricated. The tree has 23 ReferenceDispatcher::new "
        "call sites, and the builder changes none of them.",
    },
]


def read_source(rel: str) -> str | None:
    """Return the source text, or None when it cannot be read.

    A guard that cannot read a path reports rather than passes.
    """
    path = ROOT / rel
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def count_in_tree(dirs: tuple[str, ...], needle: str) -> int | None:
    """Count `needle` occurrences across .rs files under `dirs`.

    Worktree copies under .claude/worktrees are excluded: they are stale
    duplicates of the same files and would inflate every count.
    """
    total = 0
    seen_any = False
    for d in dirs:
        base = ROOT / d
        if not base.is_dir():
            return None
        for rs in base.rglob("*.rs"):
            if ".claude/worktrees" in str(rs):
                continue
            try:
                text = rs.read_text(encoding="utf-8", errors="replace")
            except OSError:
                return None
            seen_any = True
            total += text.count(needle)
    return total if seen_any else None


def check_measured() -> tuple[list[str], list[str]]:
    """Return (failures, reports)."""
    failures: list[str] = []
    reports: list[str] = []

    for claim in MEASURED:
        cid = claim["id"]

        if "count_paths" in claim:
            got = count_in_tree(claim["count_paths"], claim["needle"])
            where = " + ".join(claim["count_paths"]) + " (all .rs)"
        else:
            text = read_source(claim["path"])
            if text is None:
                reports.append(
                    f"{cid}: cannot read {claim['path']} — reporting, not passing"
                )
                continue
            got = claim["count"](text)
            where = claim["path"]

        if got is None:
            reports.append(f"{cid}: cannot read {where} — reporting, not passing")
            continue

        if got < claim["floor"]:
            failures.append(
                f"{cid}: extractor found {got} in {where}, below the floor of "
                f"{claim['floor']}. The extractor is broken, not the tree. "
                f"Re-derive it before trusting any count."
            )
            continue

        if got != claim["expected"]:
            verb = "must stay absent" if claim.get("invert") else "RFC asserts"
            failures.append(
                f"{cid}: {where} now yields {got}; {verb} "
                f"{claim['expected']}. {claim['consequence']}"
            )

    return failures, reports


def check_forbidden() -> list[str]:
    if not RFC.exists():
        return [f"cannot read {RFC.relative_to(ROOT)} — reporting, not passing"]

    lines = RFC.read_text(encoding="utf-8", errors="replace").split("\n")
    findings: list[str] = []

    for entry in FORBIDDEN:
        phrase = entry["phrase"]
        allow = entry["allow"]
        for i, line in enumerate(lines, 1):
            if phrase not in line:
                continue
            if allow:
                # The sentence that quotes a phrase often sits on the next line.
                window = " ".join(lines[max(0, i - 2) : i + 2])
                if re.search(allow, window):
                    continue
            findings.append(
                f"{entry['id']}: {RFC.relative_to(ROOT)}:{i} carries "
                f"{phrase!r} outside a quoting context.\n"
                f"      why: {entry['why']}"
            )
    return findings


def main() -> int:
    measured_failures, reports = check_measured()
    forbidden = check_forbidden()

    print(f"measured claims checked: {len(MEASURED)}")
    print(f"forbidden phrases checked: {len(FORBIDDEN)}")
    print(f"source-unreadable reports: {len(reports)}")

    for r in reports:
        print(f"  REPORT  {r}")

    if measured_failures or forbidden:
        if measured_failures:
            print("\nSTALE MEASURED CLAIM(S):\n")
            for f in measured_failures:
                print(f"  {f}")
        if forbidden:
            print("\nSTALE DERIVED PHRASE(S):\n")
            for f in forbidden:
                print(f"  {f}")
        print(
            "\nA claim the RFC makes about source is checkable. When source moves,\n"
            "the prose is stale until a human re-reads it. Fix the prose, or fix\n"
            "the register if the extractor was wrong.\n"
        )
        return 1

    if reports:
        # Reporting is not passing. A gate that cannot read the source it is
        # supposed to check has verified nothing, and a CI run that exits 0
        # here would let a stale claim through unexamined. Exit 2 so an
        # unreadable source is distinguishable from a clean run.
        print(
            "\nUNVERIFIABLE: at least one claim could not be checked. This run\n"
            "verified nothing about those claims. Restore the source, or correct\n"
            "the register's path.\n"
        )
        return 2

    print("\nno stale measured claims, no stale derived phrases.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
