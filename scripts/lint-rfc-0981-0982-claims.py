#!/usr/bin/env python3
"""Guard RFC-0981 and RFC-0982's own claim-sites against derived-section drift.

Across rounds 8, 9 and 10 the dominant defect was not a design error. It was
a rule change that did not reach the sections derived from it: a withdrawn
claim surviving in a table, a threat row, a test vector or a disposition
cell, while the rule text and §Status both recorded the sweep as delivered.
A review round rediscovers that every time, at a cost of one round each.

This gate makes the defect class mechanical. It holds two registers.

MEASURED CLAIMS
    Numbers and structural facts the RFCs assert about source. Each is
    recomputed from source on every run. If source moved, the claim is stale
    and the gate fails, forcing the prose to be re-checked.

    A claim whose source cannot be read is REPORTED, never passed. A guard
    that cannot read a path is not a guard.

    Every extractor also asserts a floor. A discovery rule that under-matches
    is the recorded failure mode of the m15 guard, so a count below the floor
    is treated as a broken extractor rather than a pass.

FORBIDDEN PHRASES
    Phrases a rule change made stale. Each is allowed only where the document
    quotes it as withdrawn or corrected; a window around the line is searched
    for a quoting marker, because the sentence that quotes a phrase often
    sits on the line after it.

    These have no baseline. They are expected to be clean, and a new
    occurrence outside a quoting context fails.

SCAN SCOPE
    Rust sources are scanned across every top-level crate directory, not only
    `crates/`. `quota-router-e2e-tests` is a top-level crate, and a scan
    limited to `crates/` would have missed the second `send_to_peer` override
    that RFC-0982's D7c evidence rests on. The widened scope is what makes
    the harness-sender count assertable at all.

Exit codes:
    0  clean
    1  a stale measured claim or a stale derived phrase
    2  a source could not be read, so the run verified nothing

Usage:
    lint-rfc-0981-0982-claims.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

RFC_0981 = ROOT / (
    "rfcs/accepted/networking/"
    "0981-a-discovery-kind-may-be-admitted-under-a-broadcast-recipient.md"
)
RFC_0982 = ROOT / (
    "rfcs/accepted/networking/"
    "0982-broadcast-admission-for-the-routers-served-kinds.md"
)

HANDLER = "crates/quota-router-core/src/node/handler.rs"
DISPATCH = "crates/octo-protocol/src/dispatch.rs"

# Every top-level directory that holds Rust sources. Widening this from
# `crates/` alone is load-bearing: `quota-router-e2e-tests` lives at the repo
# root, and a `crates/`-only scan misses it entirely.
RUST_DIRS = (
    "crates",
    "octo-transport",
    "octo-sync",
    "quota-router",
    "quota-router-e2e-tests",
    "sync-e2e-tests",
    "live-tests",
)


# --------------------------------------------------------------------------
# Measured claims.
#
# `count` receives the source text and returns an int. `expected` is what the
# RFCs' prose asserts. `floor` is the smallest value that still means the
# extractor found what it was looking for; below it the extractor is broken.
# --------------------------------------------------------------------------

MEASURED = [
    {
        "id": "d2-eleven-kinds",
        "what": "kinds dispatched by on_receive's New branch (D2's anchor, RFC-0982)",
        "path": HANDLER,
        "count": lambda t: len(re.findall(r"k if k == &", t)),
        "expected": 11,
        "floor": 11,
        "consequence": "D2 anchors the served-kind set on this match. A change here "
        "invalidates §Rule D2, the per-receiver table and TV-0982-4 through -6.",
    },
    {
        "id": "legacy-discriminators",
        "what": "legacy dispatch arms in on_receive (D10 removed the legacy branch, "
        "so this must be zero)",
        "path": HANDLER,
        "count": lambda t: len(re.findall(r"^\s+0x[0-9A-Fa-f]{2} =>", t, re.M)),
        "expected": 0,
        "floor": 0,
        "consequence": "D10 deleted the legacy dispatch branch for every kind. A new "
        "0xNN => arm reopens the bypass and invalidates §Rule D10.",
    },
    {
        "id": "legacy-form-refused",
        "what": "the single EnvelopeForm::Legacy arm in on_receive is the D10 refusal",
        "path": HANDLER,
        "count": lambda t: len(
            re.findall(
                r"EnvelopeForm::Legacy \{ \.\. \} =>",
                t,
            )
        ),
        "expected": 1,
        "floor": 1,
        "consequence": "The post-implementation D10 state is a single Legacy arm that "
        "refuses with TransportError::LegacyFormRemoved (FW-0981-10's named mapping). "
        "If it disappears or forks, §Rule D10 and TV-0981-17 must be re-read.",
    },
    {
        "id": "refdispatcher-new-call-sites",
        "what": "ReferenceDispatcher::new call sites tree-wide",
        "path": None,
        "count_paths": RUST_DIRS,
        "needle": "ReferenceDispatcher::new(",
        "expected": 32,
        "floor": 20,
        "consequence": "v0.10 fabricated a fourteen-call-site blast radius here; "
        "v0.11 measured 23, the RFC-0981 implementation tests raised it to 25, and "
        "the RFC-0982 implementation tests raised it to 32. The live claim is that "
        "the constructor signature is unchanged and the fence builder changes no "
        "call site.",
    },
    {
        "id": "seen-nonces-cap",
        "what": "MAX_SEEN_NONCES value (FW-0981-7 closed: bounded oldest-first)",
        "path": DISPATCH,
        "count": lambda t: int(m.group(1).replace("_", ""))
        if (m := re.search(r"MAX_SEEN_NONCES\s*:\s*usize\s*=\s*([0-9_]+)", t))
        else -1,
        "expected": 65536,
        "floor": 1,
        "consequence": "FW-0981-7 closed by bounding seen_nonces oldest-first at "
        "MAX_SEEN_NONCES (65536). If the cap moves or disappears, both RFCs' "
        "A9/D9b claims must be re-read.",
    },
    {
        "id": "seen-discovery-envelope-ids-cap",
        "what": "MAX_SEEN_DISCOVERY_ENVELOPE_IDS value (the fenced discovery set)",
        "path": DISPATCH,
        "count": lambda t: int(m.group(1).replace("_", ""))
        if (m := re.search(r"MAX_SEEN_DISCOVERY_ENVELOPE_IDS\s*:\s*usize\s*=\s*([0-9_]+)", t))
        else -1,
        "expected": 4096,
        "floor": 1,
        "consequence": "FW-0981-7 closed by bounding the fenced discovery set at "
        "MAX_SEEN_DISCOVERY_ENVELOPE_IDS (4096). If the cap moves or disappears, "
        "both RFCs must be re-read.",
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
        "consequence": "Both RFCs contrast the bounded envelope-id set with the "
        "uncapped nonce map. If the cap moves, the contrast must be re-measured.",
    },
    {
        "id": "harness-senders-outside-cfg-test",
        "what": "NetworkSender send_to_peer overrides not inside a #[cfg(test)] module (D7c, RFC-0982)",
        "path": None,
        "count_override": "send_to_peer",
        "expected": 3,
        "floor": 3,
        "consequence": "D7c names two harness senders outside cfg(test), both "
        "confining delivery to one inbox, and the RFC-0982 v0.9 carrier "
        "`PlatformAdapterBridge::send_to_peer`. A change here changes that "
        "evidence or the carrier.",
    },
    {
        "id": "adapter-carrier-overrides-send-to-peer",
        "what": "NetworkSender send_to_peer overrides in non-test crates (D7c's carrier)",
        "path": None,
        "count_override_non_test": "send_to_peer",
        "expected": 1,
        "floor": 1,
        "consequence": "RFC-0982 v0.9 landed FW-0981-4's carrier: "
        "`PlatformAdapterBridge` overrides `send_to_peer` and delegates to "
        "`PlatformAdapter::send_message_to_peer`. If it disappears, D7c's "
        "precondition fails again and D7 must not be enabled.",
    },
    {
        "id": "external-dispatcherconfig-struct-literals",
        "what": "DispatcherConfig struct-literal sites outside its defining file",
        "path": None,
        "count_struct_literal": "DispatcherConfig {",
        "exclude": DISPATCH,
        "expected": 8,
        "floor": 4,
        "consequence": "D2's carrier adds a field to DispatcherConfig, which breaks "
        "every exhaustive struct literal regardless of visibility. Both RFCs "
        "state eight external sites break (re-measured at v0.8 after RFC-0981's "
        "implementation added two files).",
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

# Shared by both documents: a rule change that made the phrase stale applies
# wherever the rule is discussed, and the split moved rules between documents
# without moving the phrases that could go stale about them.
SHARED_FORBIDDEN = [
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
        "why": "The private-field requirement was withdrawn: privacy removes the "
        "setter but not the caller-supplied constructor argument. Round 10 found "
        "it surviving at §Algorithms, §Impact, §Rationale and §Dependencies.",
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
        "allow": r"integration-tests",
        "why": "The e2e sender returns Unsupported, not PeerUnbound, and "
        "NodeTransport::send_to_peer treats Unsupported as try-the-next-sender. "
        "The difference is load-bearing for sender selection. The phrase is "
        "correct when it describes the integration sender alone, so it is "
        "permitted only where that crate is named in the window.",
    },
    {
        "id": "rfc0870-section",
        "phrase": "NodeEnvelope Version Tag Migration",
        "allow": r"corrected to §NodeEnvelope Version Tag",
        "why": "RFC-0870 has no such heading. The section is NodeEnvelope Version "
        "Tag, whose Migration paragraph is inline. The phrase is permitted only "
        "in the sentence that names the correction, so a finding row can quote "
        "the defect it reports.",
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
        "why": "The number was fabricated. The tree had 23 ReferenceDispatcher::new "
        "call sites at v0.11, 25 after the RFC-0981 implementation tests, and 32 "
        "after the RFC-0982 implementation tests; the builder changes none of them.",
    },
]

DOCUMENTS = [
    {"label": "RFC-0981", "path": RFC_0981, "forbidden": SHARED_FORBIDDEN},
    {"label": "RFC-0982", "path": RFC_0982, "forbidden": SHARED_FORBIDDEN},
]


def read_source(rel: str) -> str | None:
    """Return the source text, or None when it cannot be read.

    A guard that cannot read a path reports rather than passes.
    """
    try:
        return (ROOT / rel).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def rust_files(dirs: tuple[str, ...]) -> list[Path] | None:
    """Every .rs file under `dirs`, excluding stale worktree copies.

    Returns None when a declared directory is absent, which the caller
    reports rather than treats as an empty result.
    """
    out: list[Path] = []
    for d in dirs:
        base = ROOT / d
        if not base.is_dir():
            return None
        for rs in base.rglob("*.rs"):
            if ".claude/worktrees" in str(rs):
                continue
            out.append(rs)
    return out or None


def count_in_tree(dirs: tuple[str, ...], needle: str) -> int | None:
    files = rust_files(dirs)
    if files is None:
        return None
    total = 0
    for rs in files:
        try:
            total += rs.read_text(encoding="utf-8", errors="replace").count(needle)
        except OSError:
            return None
    return total


def count_overrides_outside_cfg_test(dirs: tuple[str, ...], fn_name: str) -> int | None:
    """Count `fn <fn_name>` overrides inside `impl ... NetworkSender for ...`.

    A plain `fn <fn_name>` search over-counts, and did: it found four where
    the truth is two, because `octo-transport/src/sender.rs` declares the
    trait's own default method and `node_transport.rs` declares an inherent
    `pub async fn send_to_peer` that is not a trait override at all. Only a
    definition inside a `NetworkSender` impl is an override.

    A `#[cfg(test)]` at column 0 above the impl is taken as the module gate.
    This is a text heuristic, not a parse: it is stated as such so a reader
    knows the limit, and the floor asserts it still finds what it must.
    """
    files = rust_files(dirs)
    if files is None:
        return None
    pattern = re.compile(rf"\bfn\s+{re.escape(fn_name)}\b")
    impl_re = re.compile(r"^\s*impl\b.*\bNetworkSender\s+for\b")
    gate = re.compile(r"^#\[cfg\(test\)\]")
    close = re.compile(r"^\}")
    count = 0
    for rs in files:
        try:
            lines = rs.read_text(encoding="utf-8", errors="replace").split("\n")
        except OSError:
            return None
        in_impl = False
        for i, line in enumerate(lines):
            if impl_re.match(line):
                in_impl = True
                continue
            if in_impl and close.match(line):
                in_impl = False
            if in_impl and pattern.search(line):
                if not any(gate.match(prev) for prev in lines[:i]):
                    count += 1
    return count


def count_overrides_in_non_test_crates(
    dirs: tuple[str, ...], fn_name: str
) -> int | None:
    """Count NetworkSender `fn_name` overrides outside test crates.

    D7c's substance is that no **transport adapter** ships an addressed
    carrier. The two live overrides are both in `*-tests` crates, so the
    claim is that this count is zero. A non-test override appearing here
    would falsify D7c, not merely stale its evidence.
    """
    files = rust_files(dirs)
    if files is None:
        return None
    pattern = re.compile(rf"\bfn\s+{re.escape(fn_name)}\b")
    impl_re = re.compile(r"^\s*impl\b.*\bNetworkSender\s+for\b")
    gate = re.compile(r"^#\[cfg\(test\)\]")
    close = re.compile(r"^\}")
    count = 0
    for rs in files:
        rel = str(rs.relative_to(ROOT))
        if re.search(r"tests?/", rel) or re.search(r"tests?\.rs$", rel):
            continue
        try:
            lines = rs.read_text(encoding="utf-8", errors="replace").split("\n")
        except OSError:
            return None
        in_impl = False
        for i, line in enumerate(lines):
            if impl_re.match(line):
                in_impl = True
                continue
            if in_impl and close.match(line):
                in_impl = False
            if in_impl and pattern.search(line):
                if not any(gate.match(prev) for prev in lines[:i]):
                    count += 1
    return count


def count_struct_literal_sites(
    dirs: tuple[str, ...], needle: str, exclude: str
) -> int | None:
    """Count files containing `needle`, excluding the file that defines it."""
    files = rust_files(dirs)
    if files is None:
        return None
    hits = 0
    for rs in files:
        try:
            rel = str(rs.relative_to(ROOT))
        except ValueError:
            return None
        if rel == exclude:
            continue
        try:
            if needle in rs.read_text(encoding="utf-8", errors="replace"):
                hits += 1
        except OSError:
            return None
    return hits


def check_measured() -> tuple[list[str], list[str]]:
    """Return (failures, reports)."""
    failures: list[str] = []
    reports: list[str] = []

    for claim in MEASURED:
        cid = claim["id"]

        if "count_override_non_test" in claim:
            got = count_overrides_in_non_test_crates(
                RUST_DIRS, claim["count_override_non_test"]
            )
            where = "non-test Rust dirs (NetworkSender overrides)"
        elif "count_override" in claim:
            got = count_overrides_outside_cfg_test(RUST_DIRS, claim["count_override"])
            where = "all Rust dirs (NetworkSender overrides outside cfg(test))"
        elif "count_struct_literal" in claim:
            got = count_struct_literal_sites(
                RUST_DIRS, claim["count_struct_literal"], claim["exclude"]
            )
            where = "all Rust dirs (struct-literal files, definition excluded)"
        elif "count_paths" in claim:
            got = count_in_tree(claim["count_paths"], claim["needle"])
            where = "all Rust dirs"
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
            verb = "must stay absent" if claim.get("invert") else "the RFCs assert"
            failures.append(
                f"{cid}: {where} now yields {got}; {verb} "
                f"{claim['expected']}. {claim['consequence']}"
            )

    return failures, reports


def check_forbidden() -> tuple[list[str], list[str]]:
    """Return (failings, reports)."""
    findings: list[str] = []
    reports: list[str] = []

    for doc in DOCUMENTS:
        path = doc["path"]
        label = doc["label"]
        try:
            lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
        except OSError:
            reports.append(
                f"{label}: cannot read {path.relative_to(ROOT)} — reporting, not passing"
            )
            continue

        for entry in doc["forbidden"]:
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
                    f"{entry['id']}: {path.relative_to(ROOT)}:{i} carries "
                    f"{phrase!r} outside a quoting context.\n"
                    f"      why: {entry['why']}"
                )
    return findings, reports


def main() -> int:
    measured_failures, measured_reports = check_measured()
    forbidden, doc_reports = check_forbidden()
    reports = measured_reports + doc_reports

    print(f"measured claims checked: {len(MEASURED)}")
    print(f"documents checked: {len(DOCUMENTS)}")
    print(f"forbidden phrases checked: {len(SHARED_FORBIDDEN)} per document")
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
            "\nA claim the RFCs make about source is checkable. When source moves,\n"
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
