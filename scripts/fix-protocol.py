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
  4. sweep       - every site asserting or consuming the claim, classified,
                   plus the OBJECTS the edit touches
  5. conflicts   - every other rule constraining the same object, verdicted
  6. divergence  - could two implementations holding identical inputs reach
                   different outcomes? yes/unknown refuses completion
  7. defect_class + class_sweep - what KIND of defect this was, and where
                   else that kind lives in the document
  8. surface_added - every normative surface the edit creates or widens,
                   each attacked against the POST-edit text

Why 7 and 8 were added, and what they cost
------------------------------------------
Three rounds after this protocol was built, every record passed and every
independent read still found new Substantive defects - 5, then 2, then 2. The
count was flat, not falling. Two patterns explain it.

The fix reproduces its own defect class. The fix for "a caller supplies
unbound ids" was "the method cannot check it, so the caller MUST supply the
right id"; that produced "the method cannot check it, so the boundary MUST
enforce it"; that produced "the boundary MUST is unsatisfiable". Three
generations of one move. The fix is authored by the same mental model that
produced the defect, and a model that believes an enforcement point must exist
writes one whether or not one exists. Field 7 is the one thing that model does
not do by default: name the class and go looking for its other instances.

The defect is in the repair's side effects, not the repair. Every Substantive
HIGH in those rounds sat on a surface the fix ADDED - a widened signature, a
new MUST, a new error variant - never on the claim being repaired. And the
counterexample in field 5 is attempted against the mechanism as it stood
BEFORE the edit, which the edit then deletes, so the new surface was never
attacked. Field 8 moves the attack after the edit and names the party for
every MUST, because a MUST whose party holds nothing is not a rule.

These fields raise the cost of writing a record. They are not free, and on an
eleven-defect sample they are the best-supported additions available - not a
proof that the rate will fall.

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

# What a fix can add or widen. Every Substantive HIGH in the three rounds after
# the protocol was built sat on a surface the fix ADDED - a widened signature
# (C-1), a new MUST on a party (F1, then the same MUST again one round later),
# a new error variant - and not on the claim being repaired. The repair was
# usually right; its side effects were not. So the record must enumerate the
# surfaces the edit creates and attack each one AFTER the edit.
SURFACE_KINDS = {
    "must",
    "error_variant",
    "widened_signature",
    "precondition",
    "construction",
    "state",
    "other",
}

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
        _check_surface_added(rec, where, p)
        _check_defect_class(rec, where, p)
        _check_conflicts(rec, where, p)

    _check_sweep(rec, where, p)
    _check_divergence(rec, where, p)

    return p


def _check_surface_added(rec: dict, where: str, p: list[str]) -> None:
    """Enumerate every normative surface the edit creates, and attack each one.

    The counterexample in `conflicts_checked` is attempted against the mechanism
    as it stood BEFORE the edit, and the edit then deletes that mechanism. The
    new surface is never attacked. That is how the fix for C-1 produced F1, and
    the fix for F1 produced the second lens's finding 1: each fix's own new
    surface went unexamined, so the duty-on-a-party-without-state shape was
    reproduced twice in a row.
    """
    surfaces = rec.get("surface_added")
    if not isinstance(surfaces, list) or not surfaces:
        p.append(
            f"{where}: 'surface_added' must be a non-empty list. Every mechanism fix adds or "
            "widens something an implementer must build, compute, encode, compare or refuse. "
            "Name each surface and the bypass attempted against the POST-edit text."
        )
        return

    for i, s in enumerate(surfaces):
        sw = f"{where} surface_added[{i}]"
        if not isinstance(s, dict):
            p.append(f"{sw}: must be a mapping")
            continue
        _text(s, "surface", sw, p)
        kind = s.get("kind")
        if kind not in SURFACE_KINDS:
            p.append(f"{sw}: 'kind' must be one of {sorted(SURFACE_KINDS)}, got {kind!r}")
        _text(s, "bypass_attempted", sw, p)

        if kind == "must":
            # A MUST is a duty on a party. If the party holds nothing that makes
            # the duty satisfiable, the MUST is not a rule - it is a wish, and
            # it will be found unsatisfiable by the next reader. F1 placed a
            # MUST on a boundary that held no mapping; the second lens's finding
            # 1 placed the same MUST on a boundary that held two equal ids.
            #
            # The check is STRUCTURAL, not a list of forbidden words. An earlier
            # version rejected the literals "nothing", "none", "n/a" and "-",
            # and the lens measured that "nothing at all", "no mapping to
            # resolve against" and "two ids the text says are equal" all passed
            # - which are the two historical defects in the RFC's own words. So
            # the party must name the object it holds, and that object must be
            # one the record declares it touches.
            _text(s, "party", sw, p)
            _text(s, "party_holds", sw, p)
            held = s.get("party_holds_object")
            if not str(held or "").strip():
                p.append(
                    f"{sw}: 'party_holds_object' is required. A MUST must name the object its party "
                    "holds, and that object must be one the record declares in 'objects_touched'. "
                    "A party that holds nothing makes the MUST unsatisfiable."
                )
            else:
                objects = rec.get("objects_touched")
                known = {str(o).strip() for o in objects if isinstance(objects, list)} if isinstance(objects, list) else set()
                if str(held).strip() not in known:
                    p.append(
                        f"{sw}: 'party_holds_object' is {held!r}, which is not in 'objects_touched' "
                        f"({sorted(known)}). A party cannot hold an object the record does not touch."
                    )
            if str(s.get("party_holds", "")).strip().lower().startswith(
                ("no ", "nothing", "none", "neither")
            ):
                p.append(
                    f"{sw}: 'party_holds' opens with a negation. Say what the party holds, not what "
                    "it does not."
                )


def _check_defect_class(rec: dict, where: str, p: list[str]) -> None:
    """Sweep for other instances of the defect CLASS, not only of the claim.

    Every field in this validator asks about the object being changed. None asks
    what KIND of defect this was, so fixing an unevaluable noun phrase never
    prompted a look for other unevaluable noun phrases: "the anchor's proven
    prefix" was replaced and "the pruned end" appeared in the same paragraph one
    round later, and "governance's mapping" appeared in the round after that.
    The fix is authored by the same mental model that produced the defect, and
    naming the class is the one thing that model does not do by default.
    """
    _text(rec, "defect_class", where, p)

    class_sweep = rec.get("class_sweep")
    if not isinstance(class_sweep, list) or not class_sweep:
        if not str(rec.get("class_sweep_note", "")).strip():
            p.append(
                f"{where}: 'class_sweep' must be a non-empty list, or state 'class_sweep_note' "
                "explaining why no other instance of the defect class can exist in the document"
            )
        return

    for i, site in enumerate(class_sweep):
        cw = f"{where} class_sweep[{i}]"
        if not isinstance(site, dict):
            p.append(f"{cw}: must be a mapping")
            continue
        _text(site, "site", cw, p)
        _text(site, "method", cw, p)
        _text(site, "finding", cw, p)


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

    # Sweep by OBJECT as well as by claim. A claim is an infinite set of
    # rephrasings; an object is finite and nameable. "ChainId keys the
    # registry's rows" is a fact about an object, asserted at four sites, and
    # two of them survived because they made no claim the claim-shaped sweep was
    # looking for - one record swept floor-enforcement sites, another swept
    # chain-binding sites, and the sites asserting both were split across them.
    objects = rec.get("objects_touched")
    if not isinstance(objects, list) or not objects:
        p.append(
            f"{where}: 'objects_touched' must be a non-empty list of the objects the edit touches. "
            "Each one must be covered by at least one sweep site's 'object'."
        )
        objects = []
    for j, obj in enumerate(objects):
        if not str(obj or "").strip():
            p.append(
                f"{where}: objects_touched[{j}] is blank. A blank object names nothing, and the "
                "coverage rule would pass on it."
            )

    swept_objects: set[str] = set()
    for i, site in enumerate(sweep):
        sw = f"{where} sweep[{i}]"
        if not isinstance(site, dict):
            p.append(f"{sw}: must be a mapping")
            continue
        _text(site, "site", sw, p)
        _text(site, "asserts", sw, p)
        _text(site, "method", sw, p)
        _text(site, "object", sw, p)
        obj = str(site.get("object", "")).strip()
        if obj:
            swept_objects.add(obj)
        status = site.get("status")
        if status not in SWEEP_STATUS:
            p.append(f"{sw}: 'status' must be one of {sorted(SWEEP_STATUS)}, got {status!r}")
        elif status != "changed" and not str(site.get("note", "")).strip():
            p.append(f"{sw}: status {status!r} requires a 'note' saying why the site is unchanged")

    for obj in objects:
        if str(obj).strip() and str(obj).strip() not in swept_objects:
            p.append(
                f"{where}: object {obj!r} is listed in 'objects_touched' but no sweep site names it. "
                "Find every site that mentions the object, whatever claim it makes."
            )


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
        "objects_touched": ["X.y"],
        "sweep": [
            {
                "site": "rfcs/draft/x.md §A",
                "object": "X.y",
                "asserts": "y is H(D || x)",
                "method": "read §A in full",
                "status": "changed",
                "note": "",
            }
        ],
        "defect_class": "unevaluable noun phrase - a rule names an object no construction defines",
        "class_sweep": [
            {
                "site": "rfcs/draft/x.md §B",
                "method": "read §B in full looking for noun phrases a verifier must evaluate",
                "finding": "no other noun phrase names an undefined object",
            }
        ],
        "surface_added": [
            {
                "surface": "a MUST that a verifier recompute y",
                "kind": "must",
                "party": "every conforming verifier",
                "party_holds": "the presented record and the domain constant",
                "party_holds_object": "X.y",
                "bypass_attempted": "tried presenting a record whose y was computed under a different domain; the prefix differs so the recomputation fails",
            },
            {
                "surface": "a new error variant naming the mismatched field",
                "kind": "error_variant",
                "bypass_attempted": "tried returning the variant while continuing to accept the record; the caller reads the Result, so no",
            },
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
        "missing surface_added": lambda r: r.pop("surface_added"),
        "empty surface_added": lambda r: r.__setitem__("surface_added", []),
        "surface with no bypass_attempted": lambda r: r["surface_added"][0].pop("bypass_attempted"),
        "surface kind not in enum": lambda r: r["surface_added"][0].__setitem__("kind", "vibes"),
        "must surface with no party": lambda r: r["surface_added"][0].pop("party"),
        "must surface with no party_holds": lambda r: r["surface_added"][0].pop("party_holds"),
        "must surface whose party holds nothing": lambda r: r["surface_added"][0].__setitem__(
            "party_holds", "nothing"
        ),
        "must surface with no party_holds_object": lambda r: r["surface_added"][0].pop(
            "party_holds_object"
        ),
        "must surface holding an object it does not touch": lambda r: r["surface_added"][0].__setitem__(
            "party_holds_object", "X.unrelated"
        ),
        "must surface whose party holds starts with a negation": lambda r: r["surface_added"][0].__setitem__(
            "party_holds", "no mapping to resolve against"
        ),
        "objects_touched with a blank entry": lambda r: r["objects_touched"].append("  "),
        "missing defect_class": lambda r: r.pop("defect_class"),
        "empty class_sweep, no note": lambda r: r.__setitem__("class_sweep", []),
        "class_sweep site with no method": lambda r: r["class_sweep"][0].pop("method"),
        "class_sweep site with no finding": lambda r: r["class_sweep"][0].pop("finding"),
        "missing objects_touched": lambda r: r.pop("objects_touched"),
        "sweep site with no object": lambda r: r["sweep"][0].pop("object"),
        "object touched but never swept": lambda r: r["objects_touched"].append("X.z"),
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
        # What KIND of defect this was, and where else that kind lives. Without
        # this, fixing an unevaluable noun phrase does not prompt a look for
        # other unevaluable noun phrases.
        "defect_class": "",
        "class_sweep": [],
        # Every normative surface this edit creates or widens, each attacked
        # against the POST-edit text. Every Substantive HIGH in the rounds after
        # this protocol was built sat on a surface the fix added.
        "surface_added": [],
        "sweep_method": "",
        # The objects this edit touches. Each must be covered by a sweep site,
        # whatever claim that site makes.
        "objects_touched": [],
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
