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
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RECORDS = REPO / "docs" / "05-process" / "fix-records"

RESOLVES_TO = {"bytes", "value", "source", "decision", "reference"}

# What each rule establishes, in one proposition each.
#
# The coverage gate used to compare the keys of the canonical record with the
# keys of the fixture table, so it saw a top-level field and nothing else, and
# then a key and nothing else. It is now over RULES: a key that no rule names
# is a shape, not a requirement, and a rule no key names is a claim the
# validator does not make. The proposition is what a reader - the lens - is
# asked to check the rule against, because the author cannot check it: the
# author is the party with the defect, and answering a weaker question than
# the one stated is invisible from inside.
RULES: dict[str, str] = {
    "acceptance": "the record states the property the change must establish",
    "acceptance_test": "the record states how that property was tested",
    "answer": "the divergence answer is one of yes, no or unknown",
    "asserts": "each swept site states what it asserts",
    "authority": "each symbol names where its claim is supported",
    "authority_quote": "each symbol quotes the sentence that supports its claim",
    "bypass_attempted": "each added surface was attacked against the post-edit text",
    "class": "each class sweep entry states the class of what it found",
    "counterexample": "each compatible verdict states the bypass that was attempted",
    "defect_class": "the record names the class of defect it fixes",
    "documents": "the record names every document the change touches",
    "evidence": "the divergence answer is supported by evidence",
    "finding": "each swept site states what was found",
    "id": "each case has an id",
    "kind": "each symbol and the record name which kind they are",
    "method": "each swept site was read, not searched",
    "note": "an unchanged site says why it is unchanged, and in a mechanism record a site that answers that a rule is stated without that rule's qualifiers, or that no rule is stated, says what it does now",
    "object": "the record names the object the change is about",
    "party": "each MUST names the party that holds the duty",
    "party_holds": "each MUST names what its party holds",
    "party_holds_object": "each MUST names the object its party holds",
    "purpose": "each added surface states the proposition it establishes",
    "qualifiers_present": "each swept site answers whether it carries the qualifiers of the rule it states",
    "cases": "the record enumerates the value space of the mechanism",
    "symbols": "each case carries at least one symbol to resolve",
    "surface_added": "the record enumerates every surface the edit adds or widens",
    "sweep": "the record enumerates every site asserting or consuming the claim",
    "conflicts_checked": "the record examines every rule constraining the same object",
    "class_sweep": "the record sweeps the defect class, not only the claim",
    "closure": "the record states the closed set its claim ranges over, how that set was derived, and what the derivation yielded",
    "universe": "the closure names the closed set the claim ranges over",
    "derivation": "the closure names how its members were derived, in a way that can be run again",
    "result": "the closure states what the derivation yielded",
    "members": "the closure enumerates the members of the universe",
    "layers": "each layer the rule binds names either the mechanism every implementation of that kind goes through, or each implementation",
    "layers_note": "a record whose rule binds no layer says why",
    "layer": "each layer names the kind of implementation the rule binds",
    "binds": "each layer says how the rule reaches that kind",
    "shared_mechanism": "a layer that names a shared mechanism names the one every implementation of that kind goes through",
    "implementations": "a layer that names each implementation names them individually, and each one is a member of the closure",
    "falsification": "each refusal the mechanism adds carries a test that was run, a witness that reaches it, and an outcome",
    "case": "each falsification names the case whose branch its witness reaches",
    "check": "each falsification names the check that was performed",
    "witness": "each falsification names the observation that shows the check reaches that branch",
    "outcome": "each falsification states what happened when the check was performed",
    "objects_touched": "the record enumerates the objects the edit touches",
    "divergence": "the record states whether two implementations could differ",
    "out_of_scope": "the record names what this fix deliberately did not do",
    "reason": "each out-of-scope note says why the thing is out of scope",
    "predicates_note": "a case with no predicate symbol says why",
    "symbols_note": "a case with no symbol says why",
    "single_case_justification": "a record with one case says why",
    "class_sweep_note": "a record with no class sweep says why",
    "resolution": "each symbol names how it resolves",
    "resolves_to": "each symbol names what it resolves to",
    "rule": "each case and each conflict names the rule that applies",
    "rule_subject": "each qualifier sweep entry names the rule whose qualifiers it checked",
    "scope": "each case names the qualifiers its rule holds under",
    "site": "each swept site is located",
    "status": "each swept site states whether it changed",
    "surface": "each added surface is named",
    "sweep_method": "the record states how the candidate sites were derived",
    "symbol": "each symbol names the thing it resolves",
    "trigger": "each case names the condition that starts it",
    "verdict": "each conflict states whether the rules are compatible",
}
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
        _check_closure(rec, where, p)
        _check_falsification(rec, where, p)
        _check_surface_added(rec, where, p)
        _check_defect_class(rec, where, p)
        _check_conflicts(rec, where, p)

    _check_sweep(rec, where, p)
    _check_divergence(rec, where, p)
    if kind == "mechanism":
        _check_out_of_scope(rec, where, p)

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
        # What the surface establishes, as a proposition. A record that names
        # a surface without saying what it is for cannot be checked by anyone
        # but its author, and the author is the party with the defect.
        _text(s, "purpose", sw, p)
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
            # Required through `_text` rather than a bare `.get`, so that the
            # source scan in `_enforced_keys` can see the rule. A requirement
            # the coverage gate cannot see ships with no fixture.
            _text(s, "party_holds_object", sw, p)
            held = str(s.get("party_holds_object", "")).strip()
            if held:
                objects = rec.get("objects_touched")
                known = {str(o).strip() for o in objects if isinstance(objects, list)} if isinstance(objects, list) else set()
                if held not in known:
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
        _text(site, "class", cw, p)
        # Drift is a falsehood in a document this round does not edit. A
        # finding in a document the record names among its own is this
        # record's own defect, and filing it as Drift is a way of parking it.
        if str(site.get("class", "")).strip().lower() == "drift":
            path = str(site.get("site", "")).split()[0]
            docs = rec.get("documents")
            docs = docs if isinstance(docs, list) else []
            if path in {str(d).strip() for d in docs}:
                p.append(
                    f"{cw}: the finding is filed as Drift, but its document {path!r} is one this "
                    "record edits. Drift is a falsehood in a document this round does not edit; "
                    "this one is the record's own defect and cannot be parked."
                )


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
        # The qualifiers the rule holds under. A rule stated without its
        # qualifiers is the defect that recurred twice in one round: a
        # regime-unconditional refusal beside a per-regime table.
        _text(case, "scope", cw, p)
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


def _check_closure(rec: dict, where: str, p: list[str]) -> None:
    """The closed set a claim ranges over, how it was derived, and who it binds.

    A claim that says every, all, none or each is a claim about a SET, and the
    evidence for it is an ENUMERATION. When the enumeration is shorter than the
    set, the claim is false in a way nobody can see from inside the record: the
    six Substantive findings of the DCS batch came from three populations that
    were never enumerated - the decoder that reads a struct body, the
    dispatcher that checks a field identifier, and the layer that carries its
    own copy of the rule. So a mechanism record now states the universe it
    ranges over, the derivation that produced the members, what the derivation
    yielded, and the members themselves.

    Two mechanical consequences, both of them the point:

    - Every member must be named by a swept site. A member no sweep reached
      cannot be claimed. The rule runs from the members to the sweep and not
      from the population to the members, so an enumeration shorter than the
      population it claims is not caught here: that is the lens's question,
      and it is written down as a limit.
    - Every layer the rule binds must name either the mechanism every
      implementation of that kind goes through, or each implementation
      individually. A layer that names neither has not been bound.

    The derivation is not checked here. The validator can see that a member is
    named by a sweep; it cannot see whether the derivation, run again, yields
    the same set. That is the lens's work, and the record says so.
    """
    closure = _req(rec, "closure", where, p)
    if closure is None:
        return
    if not isinstance(closure, dict):
        p.append(f"{where}: 'closure' must be a mapping")
        return

    _text(closure, "universe", f"{where}.closure", p)
    _text(closure, "derivation", f"{where}.closure", p)
    _text(closure, "result", f"{where}.closure", p)

    members = _req(closure, "members", f"{where}.closure", p)
    if members is not None and not isinstance(members, list):
        # A members value that is not a list would disable every member rule
        # at once: the type check, the coverage check, and the layer rule's
        # membership check. A shape that turns the rule off is refused, not
        # passed.
        p.append(
            f"{where}.closure: 'members' must be a list of the names of the universe's members, "
            f"not {type(members).__name__}"
        )
    elif isinstance(members, list):
        for member in members:
            if not isinstance(member, str) or not member.strip():
                p.append(f"{where}.closure: every member must be a non-empty string")

    layers = closure.get("layers")
    if layers is None:
        # A rule that binds no implementation of a kind says so, rather than
        # leaving the reader to guess whether the layers were forgotten.
        _text(closure, "layers_note", f"{where}.closure", p)
    elif not isinstance(layers, list) or not layers:
        p.append(f"{where}.closure: 'layers' must be a non-empty list when it is present")
    else:
        for i, layer in enumerate(layers):
            lw = f"{where}.closure.layers[{i}]"
            if not isinstance(layer, dict):
                p.append(f"{lw}: must be a mapping")
                continue
            _text(layer, "layer", lw, p)
            _text(layer, "binds", lw, p)
            shared = layer.get("shared_mechanism")
            each = layer.get("implementations")
            has_shared = isinstance(shared, str) and bool(shared.strip())
            has_each = isinstance(each, list) and bool(each)
            if has_shared and has_each:
                p.append(
                    f"{lw}: names both a shared mechanism and each implementation. Name the one "
                    "that holds, or the other."
                )
            elif not has_shared and not has_each:
                p.append(
                    f"{lw}: names neither a shared mechanism nor each implementation, so the layer "
                    "is not bound"
                )
            elif has_each:
                for impl in each:
                    if not isinstance(impl, str) or not impl.strip():
                        p.append(f"{lw}: every implementation must be a non-empty string")
                    elif isinstance(members, list) and impl not in members:
                        p.append(
                            f"{lw}: implementation {impl!r} is not a member of the closure, so the "
                            "layer names something the universe does not contain"
                        )

    # Every member is named by a swept site.
    sweep = rec.get("sweep")
    if isinstance(members, list) and isinstance(sweep, list):
        sites = [s.get("site", "") for s in sweep if isinstance(s, dict)]
        for member in members:
            if not isinstance(member, str) or not member.strip():
                continue
            if not any(member in site for site in sites if isinstance(site, str)):
                p.append(
                    f"{where}.closure: member {member!r} is not named by any swept site, so the "
                    "claim ranges over something the sweep never reached"
                )


def _check_falsification(rec: dict, where: str, p: list[str]) -> None:
    """Each refusal the mechanism adds carries a test that reaches it.

    A test that passes says the record's own code holds. It does not say the
    check is what makes it hold: the test passes just as well with the check
    deleted, when the test never reached the branch the check guards. That is
    the witness defect that produced three of the six Substantive findings of
    the DCS batch. So each falsification names the CASE whose branch its
    witness reaches, the check that was performed, the observation that shows
    the witness reaches that branch, and the outcome - what happened when the
    check was deleted.

    The outcome is not judged here: the validator can see that a falsification
    is stated, not that it is true. The lens re-runs the deletion.
    """
    entries = _req(rec, "falsification", where, p)
    if entries is None:
        return
    if not isinstance(entries, list) or not entries:
        p.append(f"{where}: 'falsification' must be a non-empty list")
        return

    case_ids: set[str] = set()
    cases = rec.get("cases")
    if isinstance(cases, list):
        for case in cases:
            if isinstance(case, dict) and isinstance(case.get("id"), str):
                case_ids.add(case["id"])

    for i, entry in enumerate(entries):
        ew = f"{where}.falsification[{i}]"
        if not isinstance(entry, dict):
            p.append(f"{ew}: must be a mapping")
            continue
        case = entry.get("case")
        if not isinstance(case, str) or not case.strip():
            p.append(f"{ew}: 'case' is empty")
        elif case not in case_ids:
            p.append(
                f"{ew}: names the case {case!r}, which the record does not declare, so the "
                "witness reaches no branch the record states"
            )
        _text(entry, "check", ew, p)
        _text(entry, "witness", ew, p)
        _text(entry, "outcome", ew, p)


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
        if rec.get("kind") == "mechanism":
            # What rule this site restates, and whether it carries that
            # rule's qualifiers. "n/a" is for a site that states no rule,
            # which is a real answer: most sites assert no rule. A site that
            # states no rule still has to say so, so the rule is stated
            # against the answer and not against the words of the rule.
            _text(site, "rule_subject", sw, p)
            present = str(site.get("qualifiers_present", "")).strip().lower()
            if present not in {"yes", "no", "n/a"}:
                p.append(
                    f"{sw}: 'qualifiers_present' must be 'yes', 'no' or 'n/a', got {present!r}. "
                    "Every swept site is asked whether it carries the qualifiers of the rule it states."
                )
            elif present == "n/a":
                # A site that claims to state no rule has to say so, because
                # `rule_subject` is required on every site: a site that names
                # a rule and then answers "n/a" is the same bypass as
                # answering "no" without a note. The rule is stated against
                # the answer, so it reaches every site that answers "n/a",
                # and the note may simply say that the site states no rule.
                if not str(site.get("note", "")).strip():
                    p.append(
                        f"{sw}: this site claims to state no rule, so it must say so. A site that "
                        "names a rule cannot answer 'n/a' without saying what it does now."
                    )
            elif present == "no":
                # A permission is not a landing rule. Narrowing a rule's scope
                # leaves the sites that state it without the scope asserting
                # more than the rule now permits, and the record must say what
                # each such site does now.
                if not str(site.get("note", "")).strip():
                    p.append(
                        f"{sw}: this site states a rule without that rule's qualifiers, so it must "
                        "say what it does now. A rule's scope being narrowed is not the same as the "
                        "narrowed case being specified."
                    )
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

    # The qualifier question, asked of every swept site. A sweep derived by
    # searching for the withdrawn wording cannot find a site that states the
    # rule's subject without the rule's qualifiers, and that is the site the
    # sweep missed twice: a regime-unconditional refusal, and a table row
    # disagreeing with its sibling about one mechanism.
    #
    # The answer lives on the sweep entry itself. It was a second list first,
    # and the second list was a defect: the two had to agree on the site
    # strings, and the rule that made them agree was only checked in one
    # direction, so an extra entry escaped and a spelling difference made a
    # legal record fail. One list, one site string, one answer.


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


def _check_out_of_scope(rec: dict, where: str, p: list[str]) -> None:
    """What the fix deliberately did not do, and what it did do.

    A record that lists a finding as out of scope while the same record
    sweeps that site as changed is contradictory, and the contradiction is
    invisible to every other check: the site set, the classes and the gates
    all pass. It is also how a Substantive defect was parked - RFC-0985
    §C9.2's regime-unconditional refusal was listed as a Drift on that
    document and not edited, while the record's own sweep marked the site
    changed.

    The site must be named precisely enough that the two cannot be the same
    place. A note that names a section the record also changed, without
    naming which object in it, is refused too: that is how the §C9.2 note
    escaped, and how the §Error Handling paragraph note would have escaped.
    """
    entries = rec.get("out_of_scope")
    if not isinstance(entries, list) or not entries:
        p.append(
            f"{where}: 'out_of_scope' must be a non-empty list. Name what this fix deliberately did "
            "not do, so a reader does not take the silence for completeness."
        )
        return
    changed = [
        str(site.get("site", "")).strip()
        for site in (rec.get("sweep") or [])
        if isinstance(site, dict) and str(site.get("status", "")).strip() == "changed"
    ]
    for i, entry in enumerate(entries):
        ow = f"{where} out_of_scope[{i}]"
        if not isinstance(entry, dict):
            p.append(f"{ow}: must be a mapping")
            continue
        _text(entry, "site", ow, p)
        _text(entry, "reason", ow, p)
        site = str(entry.get("site", "")).strip()
        for other in changed:
            # Either way round: a note that names the changed place more
            # fully is the same place, and the rule is about the place, not
            # about which string is longer.
            if (
                other == site
                or (site and other.startswith(site + " "))
                or (other and site.startswith(other + " "))
            ):
                p.append(
                    f"{ow}: this note names {site!r} as out of scope, but a swept site in the same "
                    "place is marked changed. The record cannot both decline to edit a place and "
                    "edit it."
                )
                break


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


# ---------------------------------------------------------------------------
# Citation verification.
#
# `authority_quote` exists because a line range can be cited without ever being
# read, and a cited range has contradicted the very claim it was cited for. That
# reasoning stopped half-way: requiring a quote is not the same as knowing the
# quote is in the file. On the first record written to this schema, 3 of 7
# quotes did not appear in their cited source, and the author believed all
# seven were verbatim.
#
# This is the one part of the tool that reads the corpus, and it is here on
# purpose: it verifies an assertion ABOUT a citation - that a quoted sentence is
# present in the file the record names - and it does not judge phrasing. The
# distinction matters, because a gate that scored prose would fail the way the
# phrasing guards failed.
# ---------------------------------------------------------------------------

_RFC_TOKEN = re.compile(r"\bRFC-(\d{4})\b")
_PATH_TOKEN = re.compile(r"^([\w./-]+\.(?:rs|md|toml|yaml|yml|json|py))(?::[\d,-]+)?$")

# A quote has to be long enough to identify a sentence. Substring semantics on
# a whole document mean a one-word quote verifies against any file that
# contains that word, which is not evidence that the author read anything.
MIN_QUOTE_WORDS = 4
MIN_QUOTE_CHARS = 20

_SECTION_ANCHOR = re.compile(r"\u00a7\s*([A-Za-z0-9][A-Za-z0-9.\-]*)")
_HEADING = re.compile(r"^(#{1,6})\s+(.*)$")
_LEADING_KEY = re.compile(r"^([A-Za-z0-9][A-Za-z0-9.\-]*)")
_BOLD_LABEL = re.compile(r"^\*\*([A-Za-z0-9][A-Za-z0-9.\-]*)\s*(?:\u2014|--|-|\*\*|\.)")


def _heading_identifier(title: str) -> str:
    """The label a section is cited by: the heading's text before its dash."""
    t = title.strip()
    for sep in (" \u2014 ", " \u2013 ", ": "):
        if sep in t:
            head = t.split(sep, 1)[0].strip()
            if head:
                return head
    return t


def _section_index(text: str) -> dict[str, str]:
    """Map a section identifier to that section's text.

    An identifier is the heading's label ("R4" from "R4 \u2014 the registry
    enforces two declarations", "Phase 2" from "Phase 2: Regimes") or a
    numbered bold item's label ("C10.4"). A heading's leading WORD is indexed
    too, but only when it is unambiguous: "Phase" names two sections in
    RFC-0984, and resolving it to the first one is how a quote from one section
    verified against another.

    The previous resolver keyed a heading by its first word and kept the first
    match, so "\u00a7Phase 2" resolved to Phase 1. A citation to a section that
    does not exist must not verify, and a citation to a section that does must
    verify against that section and not another.
    """
    lines = text.splitlines()
    marks: list[tuple[int, str, str, int]] = []
    for i, line in enumerate(lines):
        m = _HEADING.match(line)
        if m:
            marks.append((i, "h", _heading_identifier(m.group(2)), len(m.group(1))))
            continue
        b = _BOLD_LABEL.match(line.strip())
        if b and any(ch.isdigit() for ch in b.group(1)):
            marks.append((i, "b", b.group(1), 99))

    sections: list[tuple[str, str]] = []
    for n, (i, kind, ident, level) in enumerate(marks):
        end = len(lines)
        for j, kind2, _ident2, level2 in marks[n + 1:]:
            if kind == "h":
                if kind2 == "h" and level2 <= level:
                    end = j
                    break
            elif kind2 in {"b", "h"}:
                end = j
                break
        sections.append((ident, "\n".join(lines[i:end])))

    index: dict[str, str] = {}
    for ident, body in sections:
        index.setdefault(ident, body)

    leading: dict[str, list[str]] = {}
    for ident, _body in sections:
        head = ident.split()[0] if ident.split() else ""
        if head:
            leading.setdefault(head, []).append(ident)
    for head, idents in leading.items():
        if len(idents) == 1 and head not in index:
            index[head] = next(body for ident, body in sections if ident == idents[0])
    return index


_ANCHOR_STOP = {"and", "or", "vs", "the", "now", "stated", "identically"}


def _authority_anchors(authority: str) -> list[str]:
    """The section text each anchor in an authority names, with prose stripped.

    An anchor is what follows a section sign. It carries the section's label
    and often prose as well ("\u00a7C7.1 link construction", "\u00a7Phase 2 item
    6"), so the words are kept in order and the label is resolved against the
    section index by longest match.
    """
    out: list[str] = []
    for m in re.finditer("\u00a7\\s*([^\u00a7;]*)", authority):
        raw = m.group(1).split(",")[0].strip()
        words = raw.split()
        while words and words[-1].lower() in _ANCHOR_STOP:
            words.pop()
        if words:
            out.append(" ".join(words))
    return out


def _resolve_anchor(raw: str, index: dict[str, str]) -> str | None:
    """The text of the section an anchor names, or None.

    The longest identifier that the anchor starts with wins, so "\u00a7Phase 2
    item 6" resolves to "Phase 2" and not to a prefix of it.
    """
    best: str | None = None
    for key in index:
        if raw == key or raw.startswith(key + " "):
            if best is None or len(key) > len(best):
                best = key
    return index[best] if best is not None else None


def _normalise(text: str) -> str:
    """Collapse whitespace and strip markdown decoration, and nothing else.

    The purpose of `authority_quote` is to prove the author read the cited
    source and is quoting a real sentence, rather than citing a line range
    without reading it. Markdown decoration is not part of the sentence, so
    backticks are removed and balanced bold/italic pairs are unwrapped.

    Unbalanced asterisks are left alone, and underscores are never removed:
    both occur inside code (`record_count`, `position_bits`, and a double
    dereference), so stripping them would let a quote match a different symbol
    than the one it names. Nothing else is normalised - the words must still
    match exactly, so a paraphrase still fails.
    """
    s = re.sub(r"\s+", " ", text).strip()
    s = re.sub(r"\*\*(.+?)\*\*", r"\1", s)
    s = re.sub(r"\*(.+?)\*", r"\1", s)
    return s.replace("`", "")


def _quote_present(quote: str, haystack: str) -> bool:
    """Pure matcher. Kept free of I/O so the self-test can exercise it."""
    needle = _normalise(quote)
    if not needle:
        return False
    return needle in _normalise(haystack)


def _extract_authority_target(authority: str) -> tuple[str, str] | None:
    """Pure parser: authority -> (kind, value), or None if it names no target."""
    m = _RFC_TOKEN.search(authority)
    if m:
        return ("rfc", m.group(1))
    m = _PATH_TOKEN.match(authority.strip())
    if m:
        return ("path", m.group(1))
    return None


def _resolve_authority(root: Path, kind: str, value: str) -> Path | None:
    """Resolve to a readable file, or None. Never guesses."""
    if kind == "rfc":
        matches = sorted(root.glob(f"rfcs/**/{value}-*.md"))
        if len(matches) != 1:
            return None
        return matches[0]
    if kind == "path":
        candidate = root / value
        return candidate if candidate.is_file() else None
    return None


def _quote_verdict(sym: dict, root: Path) -> tuple[str, str]:
    """Verdict for one symbol's citation: ("ok" | "absent" | "unreadable" | "skip", detail).

    Split out of the command so the self-test can exercise it against the real
    tree without writing a record to disk.
    """
    authority = str(sym.get("authority", "")).strip()
    quote = sym.get("authority_quote")
    if not quote:
        return ("skip", "")
    needle = _normalise(str(quote))
    words = len(needle.split())
    if words < MIN_QUOTE_WORDS or len(needle) < MIN_QUOTE_CHARS:
        return (
            "unreadable",
            f"authority_quote is {words} word(s) / {len(needle)} char(s); too short to be a sentence "
            "this tool can verify against a document",
        )
    target = _extract_authority_target(authority)
    if target is None:
        return ("unreadable", f"authority {authority!r} names no file this tool can resolve")
    resolved = _resolve_authority(root, *target)
    if resolved is None:
        return (
            "unreadable",
            f"authority {authority!r} resolved to {target[0]} {target[1]!r}, which is not a readable file",
        )
    try:
        haystack = resolved.read_text()
    except OSError as exc:
        return ("unreadable", f"cannot read {resolved} ({exc})")

    anchors = _authority_anchors(authority)
    if not anchors:
        if _quote_present(str(quote), haystack):
            return ("ok", resolved.name)
        return ("absent", f"quote not in {resolved.name} | {str(quote)[:150]}")

    index = _section_index(haystack)
    named: list[tuple[str, str]] = []
    for anchor in anchors:
        span = _resolve_anchor(anchor, index)
        if span is not None:
            named.append((anchor, span))
    if not named:
        return (
            "unreadable",
            f"authority names {', '.join(chr(167) + a for a in anchors)}, and {resolved.name} has no such section",
        )
    for anchor, span in named:
        if _quote_present(str(quote), span):
            return ("ok", f"{resolved.name} {chr(167)}{anchor}")
    return (
        "absent",
        f"quote is in {resolved.name} but not under {', '.join(chr(167) + a for a, _ in named)} | {str(quote)[:150]}",
    )


def _iter_symbols(rec: dict):
    """Yield (case_index, symbol_index, symbol) for every symbol in a record."""
    cases = rec.get("cases")
    if not isinstance(cases, list):
        return
    for i, case in enumerate(cases):
        if not isinstance(case, dict):
            continue
        symbols = case.get("symbols")
        if not isinstance(symbols, list):
            continue
        for j, sym in enumerate(symbols):
            if isinstance(sym, dict):
                yield i, j, sym


def cmd_verify_quotes(paths: list[str]) -> int:
    """Check every authority_quote appears verbatim in the file its authority names.

    Exit 0 all verified, 1 a quote is absent, 2 an authority names no target this
    tool can read - which is reported rather than passed, because a guard that
    cannot read a path reports rather than passes.
    """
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

    verified = 0
    absent: list[str] = []
    unreadable: list[str] = []
    drifted: list[str] = []

    for path in files:
        try:
            rec = load(path)
            state = _classify(*_git_state(path))
        except Unverifiable as exc:
            print(f"unverifiable: {exc}", file=sys.stderr)
            return 2

        for i, j, sym in _iter_symbols(rec):
            where = f"{path.name} cases[{i}] symbols[{j}]"
            verdict, detail = _quote_verdict(sym, REPO)
            if verdict == "ok":
                verified += 1
            elif verdict == "skip":
                continue
            elif verdict == "unreadable":
                (unreadable if state == "pending" else drifted).append(f"{where}: {detail}")
            else:
                line = f"{where}: {detail}"
                (absent if state == "pending" else drifted).append(line)

    for line in absent:
        print(f"ABSENT   {line}")
    for line in unreadable:
        print(f"UNREAD   {line}")
    for line in drifted:
        print(f"DRIFT    {line}")

    if drifted:
        print(
            f"\nnote: {len(drifted)} quote(s) in landed record(s) no longer match their source. "
            "A landed record was verified when it was committed; the RFC it cites has since moved. "
            "That is expected drift, not a defect, and it does not fail the gate - but it does mean "
            "the record's authority can no longer be re-read from the current tree."
        )

    if unreadable:
        print(f"\nunverifiable: {len(unreadable)} pending authority could not be resolved")
        return 2
    if absent:
        print(f"\nFAIL: {len(absent)} of {verified + len(absent)} pending quote(s) absent from their cited source")
        return 1
    print(f"ok: {verified} quote(s) present in their cited source")
    return 0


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
                "scope": "applies to every record that carries no predecessor",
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
                "scope": "applies only when a predecessor is present",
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
        "closure": {
            "universe": "every implementation of X.y in the tree",
            "derivation": "searched the tree for the symbol X.y and read every file the search returned",
            "result": "one implementation, in rfcs/draft/x.md §A",
            "members": ["rfcs/draft/x.md §A"],
            "layers": [
                {
                    "layer": "the implementations of X.y",
                    "binds": "the rule reaches them through the record's own surface",
                    "shared_mechanism": "rfcs/draft/x.md §A",
                }
            ],
        },
        "falsification": [
            {
                "case": "first",
                "check": "deleted the recomputation and ran the tree's test for the case",
                "witness": "the test asserts y and the recomputation is the only thing that produces it",
                "outcome": "the test failed, so the recomputation is what makes the assertion hold",
            }
        ],
        "objects_touched": ["X.y"],
        "sweep": [
            {
                "site": "rfcs/draft/x.md §A",
                "object": "X.y",
                "asserts": "y is H(D || x)",
                "rule_subject": "the rule that y is H(D || x)",
                "qualifiers_present": "yes",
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
                "class": "Substantive",
            }
        ],
        "surface_added": [
            {
                "surface": "a MUST that a verifier recompute y",
                "purpose": "the recomputation is the only way to know that y is the same y",
                "kind": "must",
                "party": "every conforming verifier",
                "party_holds": "the presented record and the domain constant",
                "party_holds_object": "X.y",
                "bypass_attempted": "tried presenting a record whose y was computed under a different domain; the prefix differs so the recomputation fails",
            },
            {
                "surface": "a new error variant naming the mismatched field",
                "purpose": "a caller can tell which field mismatched without re-deriving it",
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
        "out_of_scope": [
            {
                "site": "rfcs/draft/x.md §Z",
                "reason": "this fix states no rule about z, and does not change it",
            }
        ],
    }


# ---------------------------------------------------------------------------
# Regression fixtures.
#
# A rule that can fail on a synthetic shape is not the same as a rule that can
# fail on the defect it was written for. `party_holds` rejected the literals
# "nothing", "none" and "-" and passed its own self-test, and the reviewing lens
# then measured that "no mapping to resolve against" and "two ids the text says
# are equal" - the two historical defects in the RFC's own words - both passed
# it. The check could fail; it could not fail on the shape the defect took.
#
# So every fixture below names the defect it encodes, and the self-test refuses
# to pass unless every field the schema requires has at least one. Adding a
# required field to `_good_record` without a fixture fails the self-test, which
# is the only mechanical way to stop a new rule shipping untested.
# ---------------------------------------------------------------------------

REGRESSION_FIXTURES: dict[str, list[tuple[str, object, str]]] = {
    "kind": [
        ("an unknown record kind", lambda r: r.__setitem__("kind", "prose"), "'kind' must be one of"),
        ("a symbol kind outside the enum", lambda r: r["cases"][0]["symbols"][0].__setitem__("kind", "vibes"), "'kind' must be one of"),
    ],
    "id": [
        ("a case with no id", lambda r: r["cases"][0].__setitem__("id", ""), "'id' is empty"),
        ("two cases share an id", lambda r: r["cases"][1].__setitem__("id", r["cases"][0]["id"]), "duplicate case id"),
    ],
    "resolves_to": [
        ("a symbol resolving to a category the schema does not name", lambda r: r["cases"][0]["symbols"][0].__setitem__("resolves_to", "vibes"), "'resolves_to' must be one of"),
    ],
    "verdict": [
        ("a conflict verdict outside the enum", lambda r: r["conflicts_checked"][0].__setitem__("verdict", "vibes"), "'verdict' must be one of"),
    ],
    "status": [
        ("a sweep status outside the enum", lambda r: r["sweep"][0].__setitem__("status", "vibes"), "'status' must be one of"),
    ],
    "answer": [
        ("a divergence answer outside the enum", lambda r: r["divergence"].__setitem__("answer", "vibes"), "divergence 'answer' must be one of"),
    ],
    "object": [
        ("no object named", lambda r: r.pop("object"), "missing required key 'object'"),
        ("a sweep site with no object", lambda r: r["sweep"][0].pop("object"), "missing required key 'object'"),
    ],
    "acceptance": [
        ("acceptance property dropped", lambda r: r.pop("acceptance"), "missing required key 'acceptance'"),
    ],
    "acceptance_test": [
        ("a property stated and never tested", lambda r: r.pop("acceptance_test"), "missing required key 'acceptance_test'"),
    ],
    "documents": [
        ("no documents named", lambda r: r.__setitem__("documents", []), "'documents' is empty"),
        ("the documents are not a list", lambda r: r.__setitem__("documents", "rfcs/draft/x.md"), "'documents' must be a list"),
    ],
    "purpose": [
        ("an added surface with no proposition stated", lambda r: r["surface_added"][0].pop("purpose"), "missing required key 'purpose'"),
    ],
    "scope": [
        ("a case whose rule states no qualifiers", lambda r: r["cases"][0].pop("scope"), "missing required key 'scope'"),
    ],
    "rule_subject": [
        ("a swept site names no rule to check the qualifiers against", lambda r: r["sweep"][0].pop("rule_subject"), "missing required key 'rule_subject'"),
    ],
    "qualifiers_present": [
        ("a swept site answers neither way", lambda r: r["sweep"][0].__setitem__("qualifiers_present", "maybe"), "'qualifiers_present' must be 'yes', 'no' or 'n/a'"),
        ("a swept site is never asked", lambda r: r["sweep"][0].pop("qualifiers_present"), "'qualifiers_present' must be 'yes', 'no' or 'n/a'"),
    ],
    "cases": [
        ("the value space is empty", lambda r: r.__setitem__("cases", []), "'cases' must be a non-empty list"),
        ("the value space collapsed to one case", lambda r: r.__setitem__("cases", r["cases"][:1]), "the value space is normally"),
        ("a rule with no symbol to resolve", lambda r: r["cases"][0].__setitem__("symbols", []), "'symbols' must be a non-empty list"),
        ("a case is not a mapping", lambda r: r["cases"].__setitem__(0, "first"), "must be a mapping"),
        ("a symbol is not a mapping", lambda r: r["cases"][0]["symbols"].__setitem__(0, "x"), "must be a mapping"),
    ],
    "symbols": [
        ("a case carries no symbol and does not say why", lambda r: r["cases"][0].__setitem__("symbols", []), "'symbols' must be a non-empty list"),
    ],
    "surface_added": [
        ("no surface named at all", lambda r: r.__setitem__("surface_added", []), "'surface_added' must be a non-empty list"),
        ("a surface is not a mapping", lambda r: r["surface_added"].__setitem__(0, "a MUST"), "must be a mapping"),
        ("no surface named", lambda r: r.__setitem__("surface_added", []), "'surface_added' must be a non-empty list"),
    ],
    "sweep": [
        ("no swept site at all", lambda r: r.__setitem__("sweep", []), "'sweep' must be a non-empty list"),
        ("a swept site is not a mapping", lambda r: r["sweep"].__setitem__(0, "a site"), "must be a mapping"),
        ("no sweep at all", lambda r: r.__setitem__("sweep", []), "'sweep' must be a non-empty list"),
    ],
    "conflicts_checked": [
        ("no conflict examined", lambda r: r.__setitem__("conflicts_checked", []), "'conflicts_checked' must be a non-empty list"),
        ("a conflict is not a mapping", lambda r: r["conflicts_checked"].__setitem__(0, "a rule"), "must be a mapping"),
        ("a conflict left unexamined", lambda r: r.__setitem__("conflicts_checked", []), "'conflicts_checked' must be a non-empty list"),
    ],
    "class_sweep": [
        ("no class swept and no reason given", lambda r: r.__setitem__("class_sweep", []), "'class_sweep' must be a non-empty list"),
        ("a class sweep entry is not a mapping", lambda r: r["class_sweep"].__setitem__(0, "a site"), "must be a mapping"),
        ("class sweep never done", lambda r: r.__setitem__("class_sweep", []), "class_sweep"),
    ],
    "objects_touched": [
        ("no object named at all", lambda r: r.__setitem__("objects_touched", []), "'objects_touched' must be a non-empty list"),
        ("an object touched and never swept", lambda r: r["objects_touched"].append("X.z"), "no sweep site names it"),
        ("a blank object entry", lambda r: r["objects_touched"].append(" "), "is blank"),
    ],
    "divergence": [
        ("the divergence question is not answered", lambda r: r.__setitem__("divergence", {}), "divergence 'answer' must be one of"),
        ("the divergence answer is not a mapping", lambda r: r.__setitem__("divergence", "no"), "'divergence' must be a mapping"),
        ("two implementations could diverge", lambda r: r["divergence"].__setitem__("answer", "unknown"), "divergence answer is"),
    ],
    "out_of_scope": [
        ("what the fix did not do is not stated", lambda r: r.pop("out_of_scope"), "'out_of_scope' must be a non-empty list"),
        ("an out-of-scope note is not a mapping", lambda r: r["out_of_scope"].__setitem__(0, "a place"), "must be a mapping"),
        ( "the record declines to edit a place it edited", lambda r: r["out_of_scope"].append({"site": "rfcs/draft/x.md §A", "reason": "not this round"}), "cannot both decline to edit a place and edit it", ),
    ],
    "reason": [
        ("an out-of-scope note says no reason", lambda r: r["out_of_scope"][0].pop("reason"), "missing required key 'reason'"),
    ],
    "predicates_note": [
        ( "a case with no predicate symbol says nothing about it", lambda r: ( r["cases"][1].__setitem__("symbols", [s for s in r["cases"][1]["symbols"] if s["kind"] != "predicate"]), r["cases"][1].pop("predicates_note", None), ), "no symbol of kind 'predicate'", ),
    ],
    "symbols_note": [
        ( "a case with no symbol says nothing about it", lambda r: ( r["cases"][0].__setitem__("symbols", []), r["cases"][0].pop("symbols_note", None), ), "'symbols' must be a non-empty list", ),
    ],
    "single_case_justification": [
        ( "the value space collapsed to one case with no reason", lambda r: r.__setitem__("cases", r["cases"][:1]), "the value space is normally", ),
    ],
    "class_sweep_note": [
        ( "no class swept and no reason given", lambda r: r.__setitem__("class_sweep", []), "or state 'class_sweep_note'", ),
    ],
    "trigger": [
        ("a case with no trigger", lambda r: r["cases"][0].pop("trigger"), "missing required key 'trigger'"),
    ],
    "rule": [
        ("a case with no rule", lambda r: r["cases"][0].pop("rule"), "missing required key 'rule'"),
        ("a conflict with no rule named", lambda r: r["conflicts_checked"][0].pop("rule"), "missing required key 'rule'"),
    ],
    "symbol": [
        ("a symbol with no name", lambda r: r["cases"][0]["symbols"][0].pop("symbol"), "missing required key 'symbol'"),
    ],
    "resolution": [
        ("a symbol naming a category rather than a value", lambda r: r["cases"][0]["symbols"][0].__setitem__("resolution", ""), "'resolution' is empty"),
        ("a symbol whose resolution is whitespace", lambda r: r["cases"][0]["symbols"][0].__setitem__("resolution", " "), "'resolution' is whitespace only"),
    ],
    "authority": [
        ("a symbol with no authority", lambda r: r["cases"][0]["symbols"][0].pop("authority"), "missing required key 'authority'"),
    ],
    "authority_quote": [
        ("a symbol citing a line range instead of a sentence", lambda r: r["cases"][0]["symbols"][0].pop("authority_quote"), "missing required key 'authority_quote'"),
    ],
    "defect_class": [
        ("the defect class not named", lambda r: r.pop("defect_class"), "missing required key 'defect_class'"),
    ],
    "class": [
        ("a class sweep entry states no class", lambda r: r["class_sweep"][0].pop("class"), "missing required key 'class'"),
        ( "a finding parked as Drift in a document this record edits", lambda r: r["class_sweep"][0].__setitem__("class", "Drift"), "cannot be parked", ),
    ],
    "note": [
        ("an unchanged site with no reason", lambda r: r["sweep"][0].update({"status": "unchanged", "note": ""}), "requires a 'note'"),
        (
            "a site that states a rule without its qualifiers says nothing about what it does now",
            lambda r: (
                r["sweep"][0].__setitem__("qualifiers_present", "no"),
                r["sweep"][0].__setitem__("note", ""),
            ),
            "it must say what it does now",
        ),
        (
            "a site that claims to state no rule says nothing about what it does now",
            lambda r: (
                r["sweep"][0].__setitem__("qualifiers_present", "n/a"),
                r["sweep"][0].__setitem__("note", ""),
            ),
            "it must say so",
        ),
    ],
    "site": [
        ("a class sweep site naming nothing", lambda r: r["class_sweep"][0].pop("site"), "missing required key 'site'"),
        ("a sweep site naming nothing", lambda r: r["sweep"][0].pop("site"), "missing required key 'site'"),
    ],
    "method": [
        ("a class sweep site with no method", lambda r: r["class_sweep"][0].pop("method"), "missing required key 'method'"),
        ("a sweep site with no method", lambda r: r["sweep"][0].pop("method"), "missing required key 'method'"),
    ],
    "finding": [
        ("a class sweep site with no finding", lambda r: r["class_sweep"][0].pop("finding"), "missing required key 'finding'"),
    ],
    "surface": [
        ("a surface with no description", lambda r: r["surface_added"][0].pop("surface"), "missing required key 'surface'"),
    ],
    "bypass_attempted": [
        ("a new surface never attacked after the edit", lambda r: r["surface_added"][0].pop("bypass_attempted"), "missing required key 'bypass_attempted'"),
    ],
    "party": [
        ("a MUST with no party", lambda r: r["surface_added"][0].pop("party"), "missing required key 'party'"),
    ],
    "party_holds": [
        ("party holds no mapping - lens 2 finding 1", lambda r: r["surface_added"][0].__setitem__("party_holds", "no mapping to resolve against"), "'party_holds' opens with a negation"),
        ("party holds nothing at all", lambda r: r["surface_added"][0].__setitem__("party_holds", "nothing at all"), "'party_holds' opens with a negation"),
    ],
    "party_holds_object": [
        ("a MUST whose party names no object", lambda r: r["surface_added"][0].pop("party_holds_object"), "missing required key 'party_holds_object'"),
        ("a MUST whose party holds an object the record does not touch", lambda r: r["surface_added"][0].__setitem__("party_holds_object", "X.unrelated"), "which is not in 'objects_touched'"),
    ],
    "sweep_method": [
        ("a sweep derived by searching for the phrasing just written", lambda r: r.pop("sweep_method"), "missing required key 'sweep_method'"),
    ],
    "asserts": [
        ("a sweep site that states no claim", lambda r: r["sweep"][0].pop("asserts"), "missing required key 'asserts'"),
    ],
    "counterexample": [
        ("a compatible verdict recorded without attempting the bypass", lambda r: r["conflicts_checked"][0].pop("counterexample"), "missing required key 'counterexample'"),
    ],
    "evidence": [
        ("divergence asserted with no evidence", lambda r: r["divergence"].__setitem__("evidence", ""), "'evidence' is empty"),
    ],
    "closure": [
        ("a record that states no universe at all", lambda r: r.pop("closure"), "missing required key 'closure'"),
        ("a closure that is not a mapping", lambda r: r.__setitem__("closure", "every implementation"), "'closure' must be a mapping"),
    ],
    "universe": [
        ("a closure that names no universe", lambda r: r["closure"].pop("universe"), "missing required key 'universe'"),
    ],
    "derivation": [
        ("a closure that names no derivation", lambda r: r["closure"].pop("derivation"), "missing required key 'derivation'"),
    ],
    "result": [
        ("a closure that states no result", lambda r: r["closure"].pop("result"), "missing required key 'result'"),
    ],
    "members": [
        ("a closure that enumerates nothing", lambda r: r["closure"].__setitem__("members", []), "'members' is empty"),
        ("a member that is not a name", lambda r: r["closure"]["members"].append(7), "every member must be a non-empty string"),
        ("a member no sweep reached", lambda r: r["closure"]["members"].append("X.z"), "is not named by any swept site"),
        ("a members value that is not a list", lambda r: r["closure"].__setitem__("members", "rfcs/draft/x.md §A"), "'members' must be a list of the names of the universe's members"),
    ],
    "layers": [
        ("a layer that is not a mapping", lambda r: r["closure"]["layers"].__setitem__(0, "the serializers"), "must be a mapping"),
        ("a layers list that is empty", lambda r: r["closure"].__setitem__("layers", []), "'layers' must be a non-empty list when it is present"),
    ],
    "layers_note": [
        ("no layers and no note saying why", lambda r: (r["closure"].pop("layers"), r["closure"].pop("layers_note", None)), "missing required key 'layers_note'"),
    ],
    "layer": [
        ("a layer that names no kind of implementation", lambda r: r["closure"]["layers"][0].pop("layer"), "missing required key 'layer'"),
    ],
    "binds": [
        ("a layer that does not say how the rule reaches that kind", lambda r: r["closure"]["layers"][0].pop("binds"), "missing required key 'binds'"),
    ],
    "shared_mechanism": [
        ("a layer that names both a shared mechanism and each implementation", lambda r: r["closure"]["layers"][0].__setitem__("implementations", ["rfcs/draft/x.md §A"]), "names both a shared mechanism and each implementation"),
    ],
    "implementations": [
        ("a layer that names neither a shared mechanism nor each implementation", lambda r: r["closure"]["layers"][0].pop("shared_mechanism"), "names neither a shared mechanism nor each implementation"),
        ("a layer naming an implementation the universe does not contain", lambda r: (r["closure"]["layers"][0].pop("shared_mechanism"), r["closure"]["layers"][0].__setitem__("implementations", ["X.z"])), "is not a member of the closure"),
        ("a layer naming an implementation with no name", lambda r: (r["closure"]["layers"][0].pop("shared_mechanism"), r["closure"]["layers"][0].__setitem__("implementations", ["  "])), "every implementation must be a non-empty string"),
    ],
    "falsification": [
        ("a record that falsifies nothing", lambda r: r.pop("falsification"), "missing required key 'falsification'"),
        ("a falsification list that is empty", lambda r: r.__setitem__("falsification", []), "'falsification' is empty"),
        ("a falsification that is not a list", lambda r: r.__setitem__("falsification", "one"), "'falsification' must be a non-empty list"),
        ("a falsification that is not a mapping", lambda r: r["falsification"].__setitem__(0, "deleted the check"), "must be a mapping"),
    ],
    "case": [
        ("a falsification naming a case the record does not declare", lambda r: r["falsification"][0].__setitem__("case", "a case nobody wrote"), "which the record does not declare"),
        ("a falsification that names no case", lambda r: r["falsification"][0].pop("case"), "'case' is empty"),
    ],
    "check": [
        ("a falsification that names no check", lambda r: r["falsification"][0].pop("check"), "missing required key 'check'"),
    ],
    "witness": [
        ("a falsification that names no witness", lambda r: r["falsification"][0].pop("witness"), "missing required key 'witness'"),
    ],
    "outcome": [
        ("a falsification that states no outcome", lambda r: r["falsification"][0].pop("outcome"), "missing required key 'outcome'"),
    ],
}

# Passing cases. A rule that can fail is half a gate: the other half is that
# it does not fail on a legal artifact. Each of these is a record the
# validator must accept, and each one sits on a boundary a rule is written
# near - an unchanged site with a reason, a predicate symbol, a second swept
# site, an editorial record that owes only a sweep and a divergence.
PASSING_CASES: list[tuple[str, object]] = [
    (
        "an unchanged site that says why",
        lambda r: r["sweep"][0].update({"status": "unchanged", "note": "the sentence still holds"}),
    ),
    (
        "a symbol that is a predicate",
        lambda r: r["cases"][0]["symbols"][0].__setitem__("kind", "predicate"),
    ),
    (
        "a second swept site, with its object declared",
        lambda r: (
            r["objects_touched"].append("X.z"),
            r["sweep"].append(
                {
                    "site": "rfcs/draft/x.md §Y",
                    "object": "X.z",
                    "asserts": "z is also H(D || x)",
                    "method": "read §Z in full",
                    "status": "changed",
                    "note": "",
                }
            ),
            r["sweep"][1].update(
                {
                    "rule_subject": "the rule that z is also H(D || x)",
                    "qualifiers_present": "yes",
                }
            ),
        ),
    ),
    (
        "a layer that names each implementation instead of a shared mechanism",
        lambda r: (
            r["closure"]["members"].append("rfcs/draft/x.md §Y"),
            r["closure"]["layers"].append(
                {
                    "layer": "the implementations of X.z",
                    "binds": "the rule reaches them one by one",
                    "implementations": ["rfcs/draft/x.md §Y"],
                }
            ),
            r["sweep"].append(
                {
                    "site": "rfcs/draft/x.md §Y",
                    "object": "X.z",
                    "asserts": "z is H(D || x)",
                    "rule_subject": "the rule that z is H(D || x)",
                    "qualifiers_present": "yes",
                    "method": "read §Y in full",
                    "status": "unchanged",
                    "note": "the sentence still holds",
                }
            ),
        ),
    ),
    (
        "a record whose rule binds no layer of implementations",
        lambda r: (
            r["closure"].pop("layers"),
            r["closure"].__setitem__("layers_note", "the rule binds no implementation of a kind"),
        ),
    ),
    (
        "a second falsification, naming a second case",
        lambda r: r["falsification"].append(
            {
                "case": "later",
                "check": "deleted the derivation of prev and ran the tree's test for the case",
                "witness": "the test asserts the link and the derivation is the only thing that produces it",
                "outcome": "the test failed, so the derivation is what makes the assertion hold",
            }
        ),
    ),
]

# An editorial record owes only a sweep and a divergence. The relaxation is a
# rule too, and no fixture exercised it.
PASSING_RECORDS: list[tuple[str, dict]] = [
    (
        "an editorial record with only a sweep and a divergence",
        {
            "kind": "editorial",
            "object": "a wording that reads correctly",
            "acceptance": "the wording says the same thing as before",
            "documents": ["rfcs/draft/x.md"],
            "sweep_method": "read every site the wording appears at",
            "objects_touched": ["the wording"],
            "sweep": [
                {
                    "site": "rfcs/draft/x.md §A",
                    "object": "the wording",
                    "asserts": "the wording states the rule",
                    "method": "read §A in full",
                    "status": "changed",
                    "note": "",
                }
            ],
            "divergence": {"answer": "no", "evidence": "the wording changed and the rule did not"},
        },
    ),
]

# Known good citations, taken from the tree. These are the corpus-level
# false-positive guard: a stricter gate must not reject a citation that is
# sound. The measurement is the point - the protocol asks for the count, not
# for the luck.
KNOWN_GOOD_CITATIONS: list[tuple[str, str]] = [
    ("RFC-0984 §R5", "The floor is over `RetentionStrength`, and only over it."),
    ("RFC-0984 §R5", "both ids are the chain's, so the comparison is equal and never refuses"),
    ("RFC-0984 §Phase 2", "The strength floor is enforced under `DocumentNamed` by the registry"),
    ("RFC-0985 §C10.4", "A scope absent from the mapping resolves to nothing, and the write is refused"),
    (
        "RFC-0985 §C7.6",
        "A chain that moves from `APPEND_ONLY_LEDGER` to `METHOD_SET_ONLY` keeps every record written before the transition",
    ),
    ("RFC-0985 §C9.2", "An unreviewed claim cannot raise a floor."),
]

# Known limits. Each of these is a shape the validator deliberately does NOT
# reject, named so that the boundary stays written down. A rule that claims to
# catch a defect it cannot catch is the failure mode this whole section exists
# to stop, and the second lens measured it directly: an earlier fixture asserted
# that "two ids the text says are equal" was gated, when the record was in fact
# rejected only because the object it named was not in objects_touched.
#
# The self-test fails if any of these becomes rejected. That is deliberate: a
# limit that silently stops being a limit is a claim nobody re-read.
KNOWN_LIMITS: list[tuple[str, object]] = [
    (
        "party_holds wording is not judged - only the object it names is checked, so the F1 phrasing passes when the object is declared",
        lambda r: (
            r["surface_added"][0].__setitem__("party_holds", "two ids the text says are equal"),
            r["surface_added"][0].__setitem__("party_holds_object", "X.y"),
        ),
    ),
    (
        "satisfiability is not decided - a party can name an object it holds and still be unable to act on it",
        lambda r: r["surface_added"][0].__setitem__("party", "a party that holds the object and cannot act on it"),
    ),
    (
        "a note that is present but says nothing is accepted - the rule checks that the outcome is stated, not that it is true",
        lambda r: (
            r["sweep"][0].__setitem__("qualifiers_present", "no"),
            r["sweep"][0].__setitem__("note", "-"),
        ),
    ),
    (
        "a member is covered by a swept site when its text appears in that site's name - the check "
        "does not judge whether the site really covers the member",
        lambda r: r["closure"]["members"].append("§A"),
    ),
    (
        "the derivation is not re-run - a closure whose derivation names no search is accepted, "
        "because only the lens can run it and see whether it yields the same set",
        lambda r: r["closure"].__setitem__("derivation", "-"),
    ),
    (
        "the wording of a layer's shared mechanism is not judged - only that the layer names one, "
        "so a layer that names a mechanism that does not exist passes the check",
        lambda r: r["closure"]["layers"][0].__setitem__("shared_mechanism", "-"),
    ),
    (
        "an enumeration shorter than the population is not caught - the member coverage runs from the "
        "members to the sweep and not from the population to the members, so a record that names one "
        "member of a population it claims in full passes the gate",
        lambda r: (
            r["closure"].__setitem__("universe", "every implementation in the tree"),
            r["closure"].__setitem__("result", "one implementation"),
        ),
    ),
]


def _static_chunks(expr) -> tuple[str, ...]:
    """The literal text of a message expression, in order.

    Only the static parts matter: the dynamic ones carry the record's own
    values, which differ from fixture to fixture.
    """
    import ast as _ast

    if isinstance(expr, _ast.JoinedStr):
        chunks = []
        for value in expr.values:
            if isinstance(value, _ast.Constant) and isinstance(value.value, str):
                text = value.value.strip()
                if len(text) >= 5:
                    chunks.append(text)
        return tuple(chunks)
    if isinstance(expr, _ast.Constant) and isinstance(expr.value, str):
        text = expr.value.strip()
        return (text,) if len(text) >= 5 else ()
    if isinstance(expr, _ast.BinOp) and isinstance(expr.op, _ast.Add):
        return _static_chunks(expr.left) + _static_chunks(expr.right)
    return ()


def _rule_messages() -> list[tuple[str, tuple[str, ...]]]:
    """Every problem the validator can report, identified by its own text.

    The coverage gate was over keys, so two rules under one key shared one
    fixture and a second rule under an existing key shipped with no test at
    all. The unit has to be the rule, and a rule's identity is the message it
    produces. The messages are read out of the validator's own source, so a
    rule added anywhere in it appears here without being registered.
    """
    import ast as _ast

    tree = _ast.parse(Path(__file__).read_text())
    found: list[tuple[str, tuple[str, ...]]] = []
    for node in _ast.walk(tree):
        if not isinstance(node, (_ast.FunctionDef, _ast.AsyncFunctionDef)):
            continue
        if not (node.name.startswith("_check") or node.name in {"_req", "_text", "check_record"}):
            continue
        for sub in _ast.walk(node):
            if not isinstance(sub, _ast.Call):
                continue
            if not isinstance(sub.func, _ast.Attribute) or sub.func.attr != "append":
                continue
            if not sub.args:
                continue
            chunks = _static_chunks(sub.args[0])
            if chunks:
                found.append((node.name, chunks))
    return found


def _fixtures_digest(fixtures) -> str:
    """A short digest of what a group's fixtures claim.

    A fixture carries a label - what it is for - and the rule it expects to
    be rejected by. A digest of those pairs says which fixtures a group
    holds and what each of them claims, without holding them twice.

    The body is not in the digest. Two fixtures can carry the same label and
    the same expected rule and still mutate differently, and the comparison
    does not read bodies: it reads the table the interpreter built, not the
    source that built it.
    """
    import hashlib

    claims = "\n".join(f"{fixture[0]}\t{fixture[2]}" for fixture in fixtures)
    return hashlib.sha256(claims.encode("utf-8")).hexdigest()[:12]


def _fixture_table_differences(table: dict, expected) -> list[str]:
    """How the fixture table as it stands differs from the shape written down.

    The shape is written down in EXPECTED_FIXTURE_GROUPS: the group, how
    many fixtures it holds, and a digest of what each of those fixtures
    claims - its label and the rule it expects to be rejected by. A group
    the source defines twice is a group whose earlier fixtures never run,
    and the table as it stands then holds the shadowing definition's
    fixtures - a difference this comparison sees unless the two definitions
    carry the same labels AND assert the same rules, because the digest
    covers the rule each fixture asserts and not only its name. So does a
    group that was emptied, and a group that was replaced by another one.

    What it does not see is a group the source defines twice where the two
    definitions carry the same labels AND assert the same rules. The table
    as it stands then holds exactly the shape written down, and one body
    never runs without the comparison noticing. A body is not in the
    digest, because the comparison reads the table the interpreter built
    and not the source that built it.
    """
    differences: list[str] = []
    named = {name for name, _, _ in expected}
    for name, count, digest in expected:
        fixtures = table.get(name)
        if fixtures is None:
            differences.append(f"{name}: the group is not in the table")
            continue
        if len(fixtures) != count:
            differences.append(f"{name}: {len(fixtures)} fixture(s) in the table, not {count}")
            continue
        if _fixtures_digest(fixtures) != digest:
            differences.append(f"{name}: the table holds other fixtures than the shape names")
    for name in table:
        if name not in named:
            differences.append(f"{name}: a group the table holds and the shape does not name")
    return differences


# The fixture table's shape, written down: the group, how many fixtures it
# holds, and a digest of what each fixture claims - its label and the rule
# it expects to be rejected by. The self-test compares the table as it
# stands with this list, so a group the source defines twice - whose earlier
# fixtures then never run - is a difference the self-test sees, unless the
# two definitions carry the same labels AND assert the same rules.
#
# It is a list of triples and not a dict on purpose: a dict would let a
# second entry of the same name override the first, and the defect this
# exists to catch would be in the shape as well as in the table.
EXPECTED_FIXTURE_GROUPS: list[tuple[str, int, str]] = [
    ("kind", 2, "1fc4a5a62139"),
    ("id", 2, "7faf0d26c413"),
    ("resolves_to", 1, "5a6941b6d851"),
    ("verdict", 1, "7819dd454142"),
    ("status", 1, "57ad7f6431bc"),
    ("answer", 1, "f0cac7f88d57"),
    ("object", 2, "c50271115444"),
    ("acceptance", 1, "90a10ddc29aa"),
    ("acceptance_test", 1, "a56b774313d9"),
    ("documents", 2, "2580e9aebb56"),
    ("purpose", 1, "24aeb0de5e25"),
    ("scope", 1, "77ff1e2ab3d4"),
    ("rule_subject", 1, "5145eccc90c5"),
    ("qualifiers_present", 2, "feb01c16e699"),
    ("cases", 5, "7669a7f72709"),
    ("symbols", 1, "b4f6cd6ed25f"),
    ("surface_added", 3, "006dcb2f98ce"),
    ("sweep", 3, "59ba8ef57de0"),
    ("conflicts_checked", 3, "871647e65ac1"),
    ("class_sweep", 3, "a94d3f4f4835"),
    ("objects_touched", 3, "ddbc49247bbe"),
    ("divergence", 3, "7cd446acc658"),
    ("out_of_scope", 3, "e2b014651abb"),
    ("reason", 1, "771643ca372c"),
    ("predicates_note", 1, "a98cb29a6303"),
    ("symbols_note", 1, "0c1ec5e220b7"),
    ("single_case_justification", 1, "d1c3f49a3452"),
    ("class_sweep_note", 1, "ef7f194e683d"),
    ("trigger", 1, "07f3dba1203d"),
    ("rule", 2, "b5f8846cd5fb"),
    ("symbol", 1, "4c02ac071324"),
    ("resolution", 2, "f622f98248f9"),
    ("authority", 1, "9bbc90d15146"),
    ("authority_quote", 1, "fe7fb0d082bb"),
    ("defect_class", 1, "e5154d37bdaf"),
    ("class", 2, "14e5b59ab315"),
    ("note", 3, "66247dac2eec"),
    ("site", 2, "5cca047dc4d4"),
    ("method", 2, "e45f8a8e8a2f"),
    ("finding", 1, "0d84f5eafd9f"),
    ("surface", 1, "b1f47739ab0a"),
    ("bypass_attempted", 1, "4edf409d0d9b"),
    ("party", 1, "ce0d8f73fd03"),
    ("party_holds", 2, "604b026f5a49"),
    ("party_holds_object", 2, "8a6e2c45e588"),
    ("sweep_method", 1, "ddf668a00132"),
    ("asserts", 1, "34559a92f821"),
    ("counterexample", 1, "0bc4ce4ec489"),
    ("evidence", 1, "62a5a306efbd"),
    ("closure", 2, "2a614c043ba5"),
    ("universe", 1, "c680a47434aa"),
    ("derivation", 1, "7d5fb9307224"),
    ("result", 1, "71439a40ab8d"),
    ("members", 4, "42c0c7be7003"),
    ("layers", 2, "60bfabfe3f0b"),
    ("layers_note", 1, "ff83ec720122"),
    ("layer", 1, "b6400c391e5c"),
    ("binds", 1, "5eed37e397d6"),
    ("shared_mechanism", 1, "1a4b86144a73"),
    ("implementations", 3, "d5e6f349fafb"),
    ("falsification", 4, "df186cc2e17a"),
    ("case", 2, "5a4a72a56029"),
    ("check", 1, "e89be1099328"),
    ("witness", 1, "9ecffd274780"),
    ("outcome", 1, "0020ff9f9082"),
]


def _enforced_keys() -> set[str]:
    """Every key the validator requires, read from the validator's own source.

    The first coverage gate compared the keys of the canonical record with the
    keys of the fixture table, so it could see a new top-level field and
    nothing else. A requirement added to a sub-object shipped with no fixture at
    all, and the rule this change itself adds (`authority_quote`) was in exactly
    that position. Reading the requirement calls out of the source is what makes
    the gate see a rule rather than a shape.

    The scan reads this file, docstrings included, so an example written as a
    requirement call is a requirement as far as the gate is concerned. That is
    the correct failure direction: a false positive costs one fixture, a false
    negative costs the gate.
    """
    src = Path(__file__).read_text()
    keys = set(re.findall(r'_text\(\s*\w+\s*,\s*"([a-z0-9_]+)"', src))
    keys |= set(re.findall(r'_req\(\s*\w+\s*,\s*"([a-z0-9_]+)"', src))
    # A rule that checks a value against an enum is a requirement too, and it
    # does not go through `_text`. The scan reads the pair that assigns the
    # value and the line that tests it, so a new enum rule cannot ship with no
    # fixture.
    keys |= set(re.findall(r'\w+\s*=\s*\w+\.get\(\s*"([a-z0-9_]+)"\s*\)\s*\n\s*if\s+\w+\s+not\s+in\s+[A-Z_]+', src))
    # Rules the source scan cannot see because they read a value and compare
    # it without assigning it first.
    keys |= set(_EXTRA_ENFORCED_KEYS)
    return keys


# Requirements the source scan cannot see: the case id's presence and the
# record kind's relaxation for editorial records.
_EXTRA_ENFORCED_KEYS = {
    "id",
    "kind",
    "note",
    "qualifiers_present",
    "rule_subject",
    # Rules the source scan cannot see, because they read a value and
    # compare it without assigning it first.
    "cases",
    "symbols",
    "surface_added",
    "sweep",
    "conflicts_checked",
    "class_sweep",
    "objects_touched",
    "divergence",
    "out_of_scope",
    "reason",
    # The alternatives a record may take instead of a symbol, a case or a
    # class sweep. Each is a rule with a proposition of its own.
    "predicates_note",
    "symbols_note",
    "single_case_justification",
    "class_sweep_note",
    # The alternatives a layer may take instead of the other: a layer names
    # either the shared mechanism or each implementation, never both, and the
    # source scan cannot see a rule that reads a value and compares it without
    # assigning it first.
    "layers",
    "shared_mechanism",
    "implementations",
    "case",
}


# Citation fixtures. Not record mutations - the citation rule reads the corpus,
# so its fixtures are matcher and resolver cases against the real tree.
CITATION_FIXTURES: list[tuple[str, bool]] = [
    ("a verbatim quote is present", _quote_present("a b c", "x\n  a  b   c  y")),
    ("markdown backticks do not break a match", _quote_present("ChainFixed", "under `ChainFixed` both")),
    ("balanced bold does not break a match", _quote_present("the highest epoch", "the **highest** epoch")),
    ("a hard-wrapped quote still matches", _quote_present("one two three", "one\ntwo\nthree")),
    ("a paraphrase does not match", not _quote_present("the lowest epoch", "the highest epoch")),
    ("a dropped clause does not match", not _quote_present("a b c d", "a b c")),
    ("an RFC authority parses", _extract_authority_target("RFC-0984 §R5") == ("rfc", "0984")),
    ("a source path parses", _extract_authority_target("crates/a/src/lib.rs:34") == ("path", "crates/a/src/lib.rs")),
    ("an unnameable authority does not parse", _extract_authority_target("vibes") is None),
    ("a real RFC resolves", _resolve_authority(REPO, "rfc", "0984") is not None),
    ("an absent RFC does not resolve", _resolve_authority(REPO, "rfc", "9999") is None),
    (
        "a pending quote citing text that is not there is absent",
        _quote_verdict(
            {"authority": "RFC-0984 §R5", "authority_quote": "a sentence that is not in this document"},
            REPO,
        )[0]
        == "absent",
    ),
    (
        "a pending quote citing real text is ok",
        _quote_verdict(
            {"authority": "RFC-0984 §R5", "authority_quote": "The floor is over `RetentionStrength`, and only over it."},
            REPO,
        )[0]
        == "ok",
    ),
    (
        "an authority naming no file is unreadable, not absent",
        _quote_verdict({"authority": "vibes", "authority_quote": "anything"}, REPO)[0] == "unreadable",
    ),
    (
        "a one-word quote is unreadable, not verified against the whole document",
        _quote_verdict({"authority": "RFC-0984 \u00a7R5", "authority_quote": "the"}, REPO)[0] == "unreadable",
    ),
    (
        "an authority naming a section the document does not have is unreadable, not ok",
        _quote_verdict(
            {
                "authority": "RFC-0984 \u00a7R99",
                "authority_quote": "The floor is over `RetentionStrength`, and only over it.",
            },
            REPO,
        )[0]
        == "unreadable",
    ),
    (
        "a quote that is in the file but not under the section the authority names is absent",
        _quote_verdict(
            {
                "authority": "RFC-0984 \u00a7R4",
                "authority_quote": "Under `ChainFixed` both ids are the chain's",
            },
            REPO,
        )[0]
        == "absent",
    ),
    (
        "a heading anchor resolves to its own section",
        "R4" in _section_index((REPO / "rfcs/draft/networking/0984-the-epoch-retention-policy-seam.md").read_text()),
    ),
    (
        "a numbered bold item resolves to its own section",
        "C10.4" in _section_index((REPO / "rfcs/draft/networking/0985-the-configuration-carrier.md").read_text()),
    ),
    (
        "an anchor naming the second of two same-word sections resolves to the second",
        _quote_verdict(
            {
                "authority": "RFC-0984 \u00a7Phase 2",
                "authority_quote": "The strength floor is enforced under `DocumentNamed` by the registry",
            },
            REPO,
        )[0]
        == "ok",
    ),
    (
        "a quote from the first of two same-word sections does not verify against the second",
        _quote_verdict(
            {
                "authority": "RFC-0984 \u00a7Phase 2",
                "authority_quote": "`EpochRetentionPolicyId` with its band predicates.",
            },
            REPO,
        )[0]
        == "absent",
    ),
]


def cmd_self_test() -> int:
    """A gate that cannot fail is not a gate. Prove every rule can reject."""
    import copy

    differences = _fixture_table_differences(REGRESSION_FIXTURES, EXPECTED_FIXTURE_GROUPS)
    if differences:
        # The table as it stands is not the table the shape names, so the
        # coverage this self-test reports is not the coverage it has.
        print(
            "FAIL: the fixture table is not the shape written down. A group the source defines "
            "twice never runs the earlier definition's fixtures, and a group that was emptied "
            "or replaced is the same lie:"
        )
        for difference in differences:
            print(f"  {difference}")
        return 2

    # The comparison needs a witness of its own. A check that only ever runs
    # against the real table cannot be shown to fail, and the shape it has
    # to see - a table that is not the one written down - is exactly the
    # shape the real table no longer has, because it was fixed. So the
    # comparison is run over copies of the table that differ from the shape
    # in each of the ways it has to notice.
    witness_cases = {
        "a group with its fixtures removed": lambda table: {
            name: (fixtures[:-1] if name == first else fixtures)
            for name, fixtures in table.items()
        },
        "a group with another group's fixtures": lambda table: {
            name: (other if name == first else fixtures)
            for name, fixtures in table.items()
            for other in [table[second]]
        },
        "a group the shape does not name": lambda table: {
            **table,
            "a group the shape does not name": [("one", lambda r: None, "m")],
        },
        "a group the shape names and the table does not hold": lambda table: {
            name: fixtures for name, fixtures in table.items() if name != first
        },
        # A group the source defines twice, where the two definitions carry
        # the SAME labels and assert DIFFERENT rules. The labels alone do
        # not tell the two apart, so the digest has to cover the rule each
        # fixture asserts. This is the shape the shadowed group actually
        # took when the seven duplicate keys were found.
        "a group whose fixtures assert other rules under the same labels": lambda table: {
            name: (
                [(label, mutate, "a rule nobody asserts") for label, mutate, _ in fixtures]
                if name == first
                else fixtures
            )
            for name, fixtures in table.items()
        },
    }
    first = EXPECTED_FIXTURE_GROUPS[0][0]
    second = EXPECTED_FIXTURE_GROUPS[1][0]
    for label, mutate in witness_cases.items():
        if not _fixture_table_differences(mutate(REGRESSION_FIXTURES), EXPECTED_FIXTURE_GROUPS):
            print(
                f"FAIL: the comparison did not see {label}. A check that cannot fail on the "
                "shapes it exists for is not a check."
            )
            return 2
    if _fixture_table_differences(REGRESSION_FIXTURES, EXPECTED_FIXTURE_GROUPS):
        print("FAIL: the comparison reports a difference in the table as it stands")
        return 2

    # The other half of the witness: a shape the comparison is NOT expected
    # to see, checked so that the limit stays a limit. A group the source
    # defines twice where both definitions carry the same labels and assert
    # the same rules leaves the table looking exactly as written down, and
    # the body that never runs is not in the digest. The comparison does not
    # claim to see it, and this check fails if it ever starts to - because a
    # limit that stops being a limit has to be rewritten deliberately rather
    # than drift.
    same_claims = {
        name: (
            [(label, (lambda r: None), expect) for label, _, expect in fixtures]
            if name == first
            else fixtures
        )
        for name, fixtures in REGRESSION_FIXTURES.items()
    }
    if _fixture_table_differences(same_claims, EXPECTED_FIXTURE_GROUPS):
        print(
            "FAIL: the comparison now sees a table whose fixtures carry the same labels and "
            "assert the same rules as the shape. The digest covers more than it did, so the "
            "documented limit has changed - update the record and CLAUDE.md deliberately rather "
            "than letting the boundary drift."
        )
        return 2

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

    # Regression fixtures. The mutations above prove a rule can fail at all;
    # these prove it fails on the shape the real defect took. A rule that only
    # fails on a synthetic shape is not a gate against that defect.
    fixture_count = 0
    wrong_rule = []
    for field, fixtures in REGRESSION_FIXTURES.items():
        for label, mutate, expect in fixtures:
            fixture_count += 1
            rec = copy.deepcopy(base)
            try:
                mutate(rec)
            except (KeyError, IndexError, TypeError) as exc:
                print(f"FAIL: regression fixture {label!r} is malformed ({exc})")
                return 2
            problems = check_record(rec, "self-test")
            if not problems:
                undetected.append(f"regression [{field}]: {label}")
            elif not any(expect in problem for problem in problems):
                # A fixture that asserts "some problem exists" passes whenever
                # any rule fires, including a rule written for a different
                # defect. Every fixture names the rule it expects, so a fixture
                # that stops testing what it claims to test fails here.
                wrong_rule.append(
                    f"regression [{field}]: {label} was rejected, but not by the rule it asserts "
                    f"(expected {expect!r}, got {problems[0]!r})"
                )

    for label, mutate in KNOWN_LIMITS:
        rec = copy.deepcopy(base)
        try:
            mutate(rec)
        except (KeyError, IndexError, TypeError) as exc:
            print(f"FAIL: known limit {label!r} is malformed ({exc})")
            return 2
        problems = check_record(rec, "self-test")
        if problems:
            print(
                f"FAIL: the documented limit {label!r} is now rejected: {problems[0]!r}. "
                "The rule got stronger - update KNOWN_LIMITS deliberately rather than letting the "
                "documented boundary drift."
            )
            return 2

    # Every requirement the validator makes must carry at least one fixture.
    # The keys come from the validator's own source, so a rule added to a
    # sub-object is covered and not only a new top-level field.
    enforced = _enforced_keys()
    if len(enforced) < 15:
        print(
            f"FAIL: the source scan found only {len(enforced)} enforced key(s). The coverage gate "
            "cannot see the rules, so it would pass anything. Fix the scan before trusting it."
        )
        return 2
    uncovered = sorted((enforced | set(base)) - set(REGRESSION_FIXTURES))
    if uncovered:
        print(f"FAIL: these requirements have no regression fixture: {uncovered}")
        return 2

    # The gate is over rules, not keys. A key no rule names is a shape, and a
    # rule no key names is a claim the validator does not make. Both
    # directions are checked, because either one silently narrows what the
    # gate can see.
    unstated = sorted(enforced - set(RULES))
    if unstated:
        print(f"FAIL: these requirements state no proposition: {unstated}")
        return 2
    unclaimed = sorted(set(RULES) - enforced)
    if unclaimed:
        print(f"FAIL: these propositions name no requirement the validator enforces: {unclaimed}")
        return 2

    # The other half of a gate: it must not fail on a legal artifact.
    for label, mutate in PASSING_CASES:
        rec = copy.deepcopy(base)
        try:
            mutate(rec)
        except (KeyError, IndexError, TypeError) as exc:
            print(f"FAIL: passing case {label!r} is malformed ({exc})")
            return 2
        problems = check_record(rec, "self-test")
        if problems:
            print(f"FAIL: the validator rejected a legal record - {label}: {problems[0]!r}")
            return 2
    for label, rec in PASSING_RECORDS:
        problems = check_record(copy.deepcopy(rec), "self-test")
        if problems:
            print(f"FAIL: the validator rejected a legal record - {label}: {problems[0]!r}")
            return 2

    # The corpus-level false-positive measurement: citations that are sound
    # must verify. A stricter gate that rejects sound citations is not
    # stricter, it is wrong.
    for authority, quote in KNOWN_GOOD_CITATIONS:
        verdict, detail = _quote_verdict({"authority": authority, "authority_quote": quote}, REPO)
        if verdict != "ok":
            print(f"FAIL: a sound citation did not verify - {authority}: {detail!r}")
            return 2

    # Coverage over rules, not keys. Every message the validator can produce
    # must be produced by some fixture, so a rule added under a key that
    # already has a fixture cannot ship untested.
    produced: list[str] = []
    for rec in [base]:
        pass
    for label, mutate in list(mutations.items()) + [
        (label, mutate) for field, fixtures in REGRESSION_FIXTURES.items() for label, mutate, _ in fixtures
    ]:
        rec = copy.deepcopy(base)
        try:
            mutate(rec)
        except (KeyError, IndexError, TypeError):
            continue
        produced.extend(check_record(rec, "self-test"))
    uncovered_rules = []
    for where_rule, chunks in _rule_messages():
        if not any(all(chunk in message for chunk in chunks) for message in produced):
            uncovered_rules.append(f"{where_rule}: {chunks[0][:60]}")
    if uncovered_rules:
        print("FAIL: these rules produce a problem no fixture exercises:")
        for rule in uncovered_rules:
            print(f"  {rule}")
        return 2

    citation_failures = [label for label, ok in CITATION_FIXTURES if not ok]
    undetected.extend(f"citation: {label}" for label in citation_failures)

    if undetected or wrong_rule:
        print("FAIL: the validator did NOT reject these violations:")
        for label in undetected:
            print(f"  {label}")
        for label in wrong_rule:
            print(f"  {label}")
        return 2

    print(f"self-test ok: the validator rejected all {len(mutations)} planted violations")
    print(
        f"self-test ok: {fixture_count} regression fixtures rejected by the rule each asserts, "
        f"covering all {len(enforced | set(base))} requirements"
    )
    print(
        f"self-test ok: {len(PASSING_CASES) + len(PASSING_RECORDS)} legal records still accepted, "
        f"and all {len(KNOWN_GOOD_CITATIONS)} sound citations still verify"
    )
    print(f"self-test ok: all {len(KNOWN_LIMITS)} documented limits still hold")
    print(
        f"self-test ok: all {len(_rule_messages())} rules the validator can report are exercised "
        "by a fixture"
    )
    print(f"self-test ok: all {len(CITATION_FIXTURES)} citation fixtures held")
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
        # The closed set the claim ranges over, how it was derived, what the
        # derivation yielded, and the members themselves. Every member must be
        # named by a swept site, and every layer the rule binds must name the
        # mechanism its implementations share, or each implementation.
        "closure": {
            "universe": "",
            "derivation": "",
            "result": "",
            "members": [],
            "layers": [],
            "layers_note": "",
        },
        # Each refusal the mechanism adds carries a test that reaches it: the
        # case whose branch the witness reaches, the check, the observation
        # that shows it reaches that branch, and what happened when the check
        # was deleted.
        "falsification": [],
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
    v = sub.add_parser("verify-quotes", help="check every authority_quote is in its cited source")
    v.add_argument("paths", nargs="*")
    sub.add_parser("self-test", help="prove every rule can reject")
    n = sub.add_parser("new", help="scaffold an incomplete record")
    n.add_argument("id")
    args = ap.parse_args()

    if args.cmd == "check":
        return cmd_check(args.paths)
    if args.cmd == "verify-quotes":
        return cmd_verify_quotes(args.paths)
    if args.cmd == "self-test":
        return cmd_self_test()
    return cmd_new(args.id)


if __name__ == "__main__":
    sys.exit(main())
