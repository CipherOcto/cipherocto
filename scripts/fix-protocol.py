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
            resolves = sym.get("resolves_to")
            if resolves not in RESOLVES_TO:
                p.append(f"{sw}: 'resolves_to' must be one of {sorted(RESOLVES_TO)}, got {resolves!r}")
            # The rule this enforces: a symbol naming a category rather than a
            # value is a defect. An empty resolution is that defect, unexamined.
            _text(sym, "resolution", sw, p)
            _text(sym, "authority", sw, p)


def _check_sweep(rec: dict, where: str, p: list[str]) -> None:
    sweep = rec.get("sweep")
    if not isinstance(sweep, list) or not sweep:
        p.append(f"{where}: 'sweep' must be a non-empty list")
        return
    for i, site in enumerate(sweep):
        sw = f"{where} sweep[{i}]"
        if not isinstance(site, dict):
            p.append(f"{sw}: must be a mapping")
            continue
        _text(site, "site", sw, p)
        _text(site, "asserts", sw, p)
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

    failed = 0
    for path in files:
        try:
            rec = load(path)
        except Unverifiable as exc:
            print(f"unverifiable: {exc}", file=sys.stderr)
            return 2
        problems = check_record(rec, path.name)
        if problems:
            failed += 1
            print(f"INCOMPLETE {path.name}")
            for prob in problems:
                print(f"  {prob}")
        else:
            print(f"ok         {path.name}")

    if failed:
        print(f"\nFAIL: {failed} of {len(files)} record(s) incomplete")
        return 1
    print(f"\nok: {len(files)} record(s) complete")
    return 0


def _good_record() -> dict:
    return {
        "kind": "mechanism",
        "object": "X.y",
        "acceptance": "X.y is determined for every record",
        "documents": ["rfcs/draft/x.md"],
        "cases": [
            {
                "id": "first",
                "trigger": "no predecessor",
                "rule": "y = H(D || enc(x))",
                "symbols": [
                    {"symbol": "x", "resolves_to": "bytes", "resolution": "u32_be(len) || utf8", "authority": "RFC-0126 §String"}
                ],
            },
            {
                "id": "later",
                "trigger": "a predecessor exists",
                "rule": "y = H(D || enc(prev))",
                "symbols": [
                    {"symbol": "prev", "resolves_to": "bytes", "resolution": "dcs(prev)", "authority": "RFC-0126 §Struct"}
                ],
            },
        ],
        "sweep": [{"site": "rfcs/draft/x.md §A", "asserts": "y is H(D || x)", "status": "changed", "note": ""}],
        "conflicts_checked": [{"rule": "leaf construction", "verdict": "compatible", "note": "distinct prefix"}],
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
        "single case, no justification": lambda r: r.__setitem__("cases", r["cases"][:1]),
        "symbol with empty resolution": lambda r: r["cases"][0]["symbols"][0].__setitem__("resolution", ""),
        "symbol with no authority": lambda r: r["cases"][0]["symbols"][0].pop("authority"),
        "symbol resolves_to not in enum": lambda r: r["cases"][0]["symbols"][0].__setitem__("resolves_to", "vibes"),
        "empty symbol list, no note": lambda r: r["cases"][0].__setitem__("symbols", []),
        "empty sweep": lambda r: r.__setitem__("sweep", []),
        "unchanged sweep site with no note": lambda r: r["sweep"][0].update({"status": "unchanged", "note": ""}),
        "empty conflicts_checked": lambda r: r.__setitem__("conflicts_checked", []),
        "incompatible conflict": lambda r: r["conflicts_checked"][0].__setitem__("verdict", "incompatible"),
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

    print(f"self-test ok: the validator rejected all {len(mutations)} planted violations")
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
        "documents": [],
        "cases": [],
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
