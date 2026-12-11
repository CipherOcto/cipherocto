#!/usr/bin/env python3
"""Fix-protocol record validator.

This tool checks the MODEL OF A FIX, never the wording of a document. It reads
no RFC prose and runs no regex over any corpus. A record is structured data the
author writes at fix time; the validator checks that the enumeration the fix
method requires actually exists and is structurally complete.

Why this exists
---------------
Two CRITICAL findings on RFC-0985's retention chain were the same defect found
twice. The first fix pinned the non-genesis branch of
`EpochRetentionRecord.previous` and left the genesis branch unpinned, because
the acceptance test was "the finding's site now reads correctly" rather than
"the field is determined for every record". No corpus gate caught either: both
were found by reading the document against RFC-0126.

The failure was not a missing regex. It was that nobody enumerated the value
space of the field, and nobody resolved each symbol in the stated rule to
something an implementer produces. This tool makes those omissions impossible
to commit by accident, and makes the enumeration auditable by anyone in a
minute.

What it checks (structure, not correctness)
-------------------------------------------
  1. acceptance  - a property of the mechanism, stated before editing
  2. cases       - the value space: every case the mechanism must handle
  3. symbols     - every symbol in every case's rule resolves to bytes, a
                   value, a source or a decision, with an authority
  4. sweep       - every site asserting or consuming the claim, classified
  5. conflicts   - every other rule constraining the same object, verdicted
  6. divergence  - could two implementations holding identical inputs reach
                   different outcomes? yes/unknown refuses completion

What it does NOT check, stated plainly
--------------------------------------
It cannot verify that a resolution is CORRECT, only that one was written. It
does not catch a design that is wrong rather than under-specified. A record can
be filled with plausible text; the tool's guarantee is that the enumeration
exists and is auditable, not that it is right. An independent reader checking
the record is cheap, which is the gain.

Editorial records (`kind: editorial`) need only sweep and divergence. Running
the full mechanism checks on a wording correction is waste.

Exit codes
----------
  0  every record checked is complete
  1  a record is incomplete or invalid
  2  unverifiable: a record cannot be read, parsed, or the directory is absent

House rules honoured
--------------------
  - a gate that cannot fail is not a gate -> `--self-test` builds a record
    violating each rule in turn and requires the validator to reject every one
  - a guard that cannot read a path reports rather than passes -> an unreadable
    or unparseable record is exit 2, never a silent skip
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RECORDS = REPO / "docs" / "05-process" / "fix-records"

RESOLVES_TO = {"bytes", "value", "source", "decision", "reference"}
SYMBOL_KINDS = {"construction", "predicate"}
SWEEP_STATUS = {"changed", "unchanged", "not-applicable"}
VERDICTS = {"compatible", "incompatible"}
ANSWERS = {"yes", "no", "unknown"}
KINDS = {"mechanism", "editorial"}

# A single-case mechanism is suspicious: the whole point is enumerating the
# value space. One case is allowed only with an explicit justification.
MIN_CASES = 2


class Unverifiable(Exception):
    """A record could not be read or parsed. Exit 2, never a skip."""


def _req(obj: dict, key: str, where: str, problems: list[str]) -> object:
    if key not in obj:
        problems.append(f"{where}: missing required key '{key}'")
        return None
    val = obj[key]
    if val is None or (isinstance(val, (str, list, dict)) and not val):
        problems.append(f"{where}: '{key}' is empty")
        return None
    return val


def _text(obj: dict, key: str, where: str, problems: list[str]) -> None:
    val = _req(obj, key, where, problems)
    if isinstance(val, str) and not val.strip():
        problems.append(f"{where}: '{key}' is whitespace only")


def check_record(rec: dict, name: str) -> list[str]:
    """Return a list of problems. An empty list means the record is complete."""
    p: list[str] = []
    where = name

    kind = rec.get("kind")
    if kind not in KINDS:
        p.append(f"{where}: 'kind' must be one of {sorted(KINDS)}, got {kind!r}")
        return p

    _text(rec, "object", where, p)
    _text(rec, "acceptance", where, p)

    docs = _req(rec, "documents", where, p)
    if docs is not None and not isinstance(docs, list):
        p.append(f"{where}: 'documents' must be a list")

    if kind == "mechanism":
        # Stating the acceptance property is not testing it. This field records
        # what was actually done to check the property holds against the
        # document, and what was found. A-1/B1/C-4 had a correct acceptance
        # property that was never tested.
        _text(rec, "acceptance_test", where, p)
        _check_cases(rec, where, p)
        _check_conflicts(rec, where, p)

    _check_sweep(rec, where, p)
    _check_divergence(rec, where, p)

    return p


def _check_cases(rec: dict, where: str, p: list[str]) -> None:
    cases = rec.get("cases")
    if not isinstance(cases, list) or not cases:
        p.append(f"{where}: 'cases' must be a non-empty list")
        return

    if len(cases) < MIN_CASES and not str(rec.get("single_case_justification", "")).strip():
        p.append(
            f"{where}: {len(cases)} case(s); the value space is normally >= {MIN_CASES}. "
            "Add the missing cases, or state 'single_case_justification'."
        )

    seen: set[str] = set()
    for i, case in enumerate(cases):
        cw = f"{where} cases[{i}]"
        if not isinstance(case, dict):
            p.append(f"{cw}: must be a mapping")
            continue
        cid = case.get("id")
        if not str(cid or "").strip():
            p.append(f"{cw}: 'id' is empty")
        elif cid in seen:
            p.append(f"{cw}: duplicate case id {cid!r}")
        else:
            seen.add(cid)
        _text(case, "trigger", cw, p)
        _text(case, "rule", cw, p)
        symbol_kinds: set[str] = set()

        symbols = case.get("symbols")
        if not isinstance(symbols, list) or not symbols:
            if not str(case.get("symbols_note", "")).strip():
                p.append(
                    f"{cw}: 'symbols' must be a non-empty list, or state 'symbols_note' "
                    "explaining why the rule contains no symbol to resolve"
                )
            continue

        for j, sym in enumerate(symbols):
            sw = f"{cw} symbols[{j}]"
            if not isinstance(sym, dict):
                p.append(f"{sw}: must be a mapping")
                continue
            _text(sym, "symbol", sw, p)
            kind = sym.get("kind")
            if kind not in SYMBOL_KINDS:
                p.append(f"{sw}: 'kind' must be one of {sorted(SYMBOL_KINDS)}, got {kind!r}")
            else:
                symbol_kinds.add(kind)
            resolves = sym.get("resolves_to")
            if resolves not in RESOLVES_TO:
                p.append(f"{sw}: 'resolves_to' must be one of {sorted(RESOLVES_TO)}, got {resolves!r}")
            # The rule this enforces: a symbol naming a category rather than a
            # value is a defect. An empty resolution is that defect, unexamined.
            _text(sym, "resolution", sw, p)
            _text(sym, "authority", sw, p)
            # An authority must quote the sentence that supports the claim. A
            # line range is a citation shape, not evidence: C-2 cited
            # proposal.rs:28-40 for a claim about transition conditions that
            # the file's own transition table contradicts.
            _text(sym, "authority_quote", sw, p)

        # A predicate is any noun phrase a verifier must evaluate to apply the
        # rule, not only a term inside a formula. A-2/B3 put "the anchor's
        # proven prefix" in a table row and it never entered the symbols list,
        # because the row was not a construction.
        if "predicate" not in symbol_kinds and not str(case.get("predicates_note", "")).strip():
            p.append(
                f"{cw}: no symbol of kind 'predicate'. If the rule contains a condition a verifier "
                "must evaluate, declare it. If it genuinely contains none, state 'predicates_note'."
            )


def _check_sweep(rec: dict, where: str, p: list[str]) -> None:
    sweep = rec.get("sweep")
    if not isinstance(sweep, list) or not sweep:
        p.append(f"{where}: 'sweep' must be a non-empty list")
        return
    # How were the candidate sites enumerated? A sweep produced by searching for
    # the phrasing the fix just wrote cannot find a site asserting the same
    # claim in other words - which is how B2 escaped, when RFC-0979 §Q5 still
    # said "which no existing field can carry" four hundred lines from R3.
    _text(rec, "sweep_method", where, p)
    for i, site in enumerate(sweep):
        sw = f"{where} sweep[{i}]"
        if not isinstance(site, dict):
            p.append(f"{sw}: must be a mapping")
            continue
        _text(site, "site", sw, p)
        _text(site, "asserts", sw, p)
        _text(site, "method", sw, p)
        status = site.get("status")
        if status not in SWEEP_STATUS:
            p.append(f"{sw}: 'status' must be one of {sorted(SWEEP_STATUS)}, got {status!r}")
        elif status != "changed" and not str(site.get("note", "")).strip():
            p.append(f"{sw}: status {status!r} requires a 'note' saying why the site is unchanged")


def _check_conflicts(rec: dict, where: str, p: list[str]) -> None:
    conflicts = rec.get("conflicts_checked")
    if not isinstance(conflicts, list) or not conflicts:
        p.append(f"{where}: 'conflicts_checked' must be a non-empty list")
        return
    for i, c in enumerate(conflicts):
        cw = f"{where} conflicts_checked[{i}]"
        if not isinstance(c, dict):
            p.append(f"{cw}: must be a mapping")
            continue
        _text(c, "rule", cw, p)
        verdict = c.get("verdict")
        if verdict not in VERDICTS:
            p.append(f"{cw}: 'verdict' must be one of {sorted(VERDICTS)}, got {verdict!r}")
        elif verdict == "incompatible":
            p.append(f"{cw}: rule {c.get('rule')!r} is INCOMPATIBLE with the new rule; the fix is not done")
        else:
            # "compatible" is a claim, not a derivation. C-1 recorded a
            # compatible verdict for §R5's floor without ever attempting the
            # bypass, and the widened signature let a caller pass the stored id
            # as the incoming one. A verdict needs the counterexample that was
            # tried and why it failed.
            _text(c, "counterexample", cw, p)


def _check_divergence(rec: dict, where: str, p: list[str]) -> None:
    div = rec.get("divergence")
    if not isinstance(div, dict):
        p.append(f"{where}: 'divergence' must be a mapping")
        return
    answer = div.get("answer")
    if answer not in ANSWERS:
        p.append(f"{where}: divergence 'answer' must be one of {sorted(ANSWERS)}, got {answer!r}")
    _text(div, "evidence", f"{where} divergence", p)
    if answer in {"yes", "unknown"}:
        p.append(
            f"{where}: divergence answer is {answer!r}; two implementations could reach different "
            "outcomes from identical inputs, so the fix is not done"
        )


def load(path: Path) -> dict:
    try:
        raw = path.read_text()
    except OSError as exc:
        raise Unverifiable(f"{path}: cannot read ({exc})") from exc
    try:
        import yaml  # type: ignore

        data = yaml.safe_load(raw)
    except ImportError:
        try:
            data = json.loads(raw)
        except json.JSONDecodeError as exc:
            raise Unverifiable(f"{path}: neither yaml nor json parsed ({exc})") from exc
    except Exception as exc:  # yaml parse error
        raise Unverifiable(f"{path}: cannot parse ({exc})") from exc
    if not isinstance(data, dict):
        raise Unverifiable(f"{path}: top level must be a mapping")
    return data


def _classify(tracked: bool, dirty: bool) -> str:
    """Pure classifier, kept free of git so the self-test can exercise it.

    pending - not yet committed, so the schema in force NOW applies in full.
    landed  - committed and unmodified. It was validated under the schema in
              force when it was committed. Demanding the later fields of it
              would mean writing derivations for a fix that has already
              shipped, which is fiction: the sweep would describe a search
              nobody performed. A landed record is still read and still
              reported, so a known-incomplete fix is never silently hidden.
    """
    return "landed" if (tracked and not dirty) else "pending"


def _git_state(path: Path) -> tuple[bool, bool]:
    """Return (tracked, dirty). Raises Unverifiable if git cannot answer.

    A guard that cannot read a path reports rather than passes: if git is
    unavailable or the path is outside the work tree, the answer is not
    "landed" by default, it is exit 2.
    """
    import subprocess

    try:
        top = subprocess.run(
            ["git", "-C", str(path.parent), "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            timeout=60,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        raise Unverifiable(f"{path}: cannot run git ({exc})") from exc
    if top.returncode != 0:
        raise Unverifiable(f"{path}: not inside a git work tree ({top.stderr.strip()})")

    try:
        tracked = subprocess.run(
            ["git", "-C", str(path.parent), "ls-files", "--error-unmatch", "--", path.name],
            capture_output=True,
            text=True,
            timeout=60,
        )
        status = subprocess.run(
            ["git", "-C", str(path.parent), "status", "--porcelain", "--", path.name],
            capture_output=True,
            text=True,
            timeout=60,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        raise Unverifiable(f"{path}: cannot run git ({exc})") from exc
    if tracked.returncode not in (0, 1) or status.returncode != 0:
        raise Unverifiable(f"{path}: git could not classify the record ({status.stderr.strip()})")

    return tracked.returncode == 0, bool(status.stdout.strip())


def cmd_check(paths: list[str]) -> int:
    if paths:
        files = [Path(p) for p in paths]
    else:
        if not RECORDS.is_dir():
            print(f"unverifiable: {RECORDS} does not exist", file=sys.stderr)
            return 2
        files = sorted(list(RECORDS.glob("*.yaml")) + list(RECORDS.glob("*.yml")) + list(RECORDS.glob("*.json")))
        if not files:
            print(f"unverifiable: no records found in {RECORDS}", file=sys.stderr)
            return 2

    pending_failed = 0
    pending_total = 0
    landed_incomplete: list[str] = []

    for path in files:
        try:
            rec = load(path)
            state = _classify(*_git_state(path))
        except Unverifiable as exc:
            print(f"unverifiable: {exc}", file=sys.stderr)
            return 2
        problems = check_record(rec, path.name)

        if state == "pending":
            pending_total += 1
            if problems:
                pending_failed += 1
                print(f"INCOMPLETE {path.name}")
                for prob in problems:
                    print(f"  {prob}")
            else:
                print(f"ok         {path.name}")
        else:
            if problems:
                landed_incomplete.append(path.name)
                # The per-field detail is deliberately not printed. A landed
                # record cannot be brought up to the current schema without
                # re-deriving an enumeration for a fix that has already
                # shipped, and a list of missing fields reads as a to-do list
                # that invites exactly that fabrication.
                print(
                    f"LANDED     {path.name}  ({len(problems)} problem(s) under the current schema; "
                    "committed under an earlier one)"
                )
            else:
                print(f"ok         {path.name}")

    if landed_incomplete:
        print(
            f"\nnote: {len(landed_incomplete)} landed record(s) do not satisfy the current schema: "
            + ", ".join(landed_incomplete)
        )
        print("      These are already committed. They are reported, not silently passed, and they do")
        print("      not fail the gate. Bringing one up to the current schema means re-deriving its")
        print("      enumeration for a fix that has already shipped - do that only if the mechanism")
        print("      is being changed again, in which case the record is pending and the gate applies.")

    if pending_failed:
        print(f"\nFAIL: {pending_failed} of {pending_total} pending record(s) incomplete")
        return 1
    print(f"\nok: {pending_total} pending record(s) complete")
    return 0


def _good_record() -> dict:
    return {
        "kind": "mechanism",
        "object": "X.y",
        "acceptance": "X.y is determined for every record",
        "acceptance_test": "enumerated the shapes against every MUST that applies to each",
        "documents": ["rfcs/draft/x.md"],
        "cases": [
            {
                "id": "first",
                "trigger": "no predecessor",
                "rule": "y = H(D || enc(x))",
                "symbols": [
                    {
                        "symbol": "x",
                        "kind": "construction",
                        "resolves_to": "bytes",
                        "resolution": "u32_be(len) || utf8",
                        "authority": "RFC-0126 §String",
                        "authority_quote": "u32_be(utf8_bytes.len()) || utf8_bytes",
                    }
                ],
                "predicates_note": "the rule states no condition a verifier must evaluate",
            },
            {
                "id": "later",
                "trigger": "a predecessor exists",
                "rule": "y = H(D || enc(prev)) when prev is present",
                "symbols": [
                    {
                        "symbol": "prev",
                        "kind": "construction",
                        "resolves_to": "bytes",
                        "resolution": "dcs(prev)",
                        "authority": "RFC-0126 §Struct",
                        "authority_quote": "Structs serialize fields in declared order",
                    },
                    {
                        "symbol": "prev is present",
                        "kind": "predicate",
                        "resolves_to": "decision",
                        "resolution": "the predecessor is held in the presented set",
                        "authority": "RFC-X §R",
                        "authority_quote": "a record whose previous names a present one",
                    },
                ],
            },
        ],
        "sweep_method": "read every section of the target and marked each sentence touching the mechanism",
        "sweep": [
            {
                "site": "rfcs/draft/x.md §A",
                "asserts": "y is H(D || x)",
                "method": "read §A in full",
                "status": "changed",
                "note": "",
            }
        ],
        "conflicts_checked": [
            {
                "rule": "leaf construction",
                "verdict": "compatible",
                "note": "distinct prefix",
                "counterexample": "tried substituting a leaf hash for a link; the 28-byte and 29-byte prefixes differ, so no collision",
            }
        ],
        "divergence": {"answer": "no", "evidence": "every symbol resolves to bytes"},
    }


def cmd_self_test() -> int:
    """A gate that cannot fail is not a gate. Prove every rule can reject."""
    import copy

    base = _good_record()
    if check_record(base, "self-test-good"):
        print("FAIL: the validator rejected a well-formed record")
        return 2

    mutations = {
        "missing acceptance": lambda r: r.pop("acceptance"),
        "missing acceptance_test": lambda r: r.pop("acceptance_test"),
        "single case, no justification": lambda r: r.__setitem__("cases", r["cases"][:1]),
        "symbol with empty resolution": lambda r: r["cases"][0]["symbols"][0].__setitem__("resolution", ""),
        "symbol with no authority": lambda r: r["cases"][0]["symbols"][0].pop("authority"),
        "symbol with no authority_quote": lambda r: r["cases"][0]["symbols"][0].pop("authority_quote"),
        "symbol with no kind": lambda r: r["cases"][0]["symbols"][0].pop("kind"),
        "symbol kind not in enum": lambda r: r["cases"][0]["symbols"][0].__setitem__("kind", "vibes"),
        "symbol resolves_to not in enum": lambda r: r["cases"][0]["symbols"][0].__setitem__("resolves_to", "vibes"),
        "empty symbol list, no note": lambda r: r["cases"][0].__setitem__("symbols", []),
        "no predicate symbol, no note": lambda r: r["cases"][1].__setitem__(
            "symbols", [s for s in r["cases"][1]["symbols"] if s["kind"] != "predicate"]
        ),
        "empty sweep": lambda r: r.__setitem__("sweep", []),
        "missing sweep_method": lambda r: r.pop("sweep_method"),
        "sweep site with no method": lambda r: r["sweep"][0].pop("method"),
        "unchanged sweep site with no note": lambda r: r["sweep"][0].update({"status": "unchanged", "note": ""}),
        "empty conflicts_checked": lambda r: r.__setitem__("conflicts_checked", []),
        "incompatible conflict": lambda r: r["conflicts_checked"][0].__setitem__("verdict", "incompatible"),
        "compatible conflict with no counterexample": lambda r: r["conflicts_checked"][0].pop("counterexample"),
        "divergence yes": lambda r: r["divergence"].__setitem__("answer", "yes"),
        "divergence unknown": lambda r: r["divergence"].__setitem__("answer", "unknown"),
        "divergence no evidence": lambda r: r["divergence"].__setitem__("evidence", ""),
        "bad kind": lambda r: r.__setitem__("kind", "prose"),
    }

    undetected = []
    for label, mutate in mutations.items():
        rec = copy.deepcopy(base)
        try:
            mutate(rec)
        except KeyError as exc:
            print(f"FAIL: self-test mutation {label!r} is malformed ({exc})")
            return 2
        if not check_record(rec, "self-test"):
            undetected.append(label)

    if undetected:
        print("FAIL: the validator did NOT reject these violations:")
        for label in undetected:
            print(f"  {label}")
        return 2

    # The landed/pending split is a gate too, so it must be able to fail. It is
    # exercised against synthetic git states rather than the live corpus: a test
    # coupled to the corpus would start failing the moment a record is committed.
    expected = {
        (False, False): "pending",  # untracked: a new record, full schema applies
        (False, True): "pending",  # untracked and dirty: impossible in practice, still pending
        (True, True): "pending",  # tracked and modified: being changed again, full schema applies
        (True, False): "landed",  # committed and unmodified: validated under the schema then
    }
    for (tracked, dirty), want in expected.items():
        got = _classify(tracked, dirty)
        if got != want:
            print(f"FAIL: _classify(tracked={tracked}, dirty={dirty}) returned {got!r}, expected {want!r}")
            return 2

    print(f"self-test ok: the validator rejected all {len(mutations)} planted violations")
    print(f"self-test ok: the landed/pending classifier returned all {len(expected)} expected states")
    return 0


def cmd_new(record_id: str) -> int:
    RECORDS.mkdir(parents=True, exist_ok=True)
    path = RECORDS / f"{record_id}.yaml"
    if path.exists():
        print(f"refusing: {path} already exists", file=sys.stderr)
        return 2
    skeleton = {
        "id": record_id,
        "kind": "mechanism",
        "object": "",
        "acceptance": "",
        "acceptance_test": "",
        "documents": [],
        "cases": [],
        "sweep_method": "",
        "sweep": [],
        "conflicts_checked": [],
        "divergence": {"answer": "unknown", "evidence": ""},
        "out_of_scope": [],
    }
    header = (
        "# Fix record. Fill every field; `scripts/fix-protocol.py check` refuses\n"
        "# completion while any is empty or any divergence answer is yes/unknown.\n"
        "# This checks the model of the fix, never the wording of a document.\n"
    )
    import yaml  # type: ignore

    path.write_text(header + yaml.safe_dump(skeleton, sort_keys=False, allow_unicode=True))
    print(f"created {path} (incomplete by construction; check will exit 1)")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check", help="validate records")
    c.add_argument("paths", nargs="*")
    sub.add_parser("self-test", help="prove every rule can reject")
    n = sub.add_parser("new", help="scaffold an incomplete record")
    n.add_argument("id")
    args = ap.parse_args()

    if args.cmd == "check":
        return cmd_check(args.paths)
    if args.cmd == "self-test":
        return cmd_self_test()
    return cmd_new(args.id)


if __name__ == "__main__":
    sys.exit(main())
